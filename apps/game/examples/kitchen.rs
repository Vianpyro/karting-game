//! Draws the kitchen of `spikes/art` with the materials and the light of the game, from the cameras
//! of its pictures, then measures one of them.
//! First: blender -b --python spikes/art/scene.py -- workshop|night target/kitchen 64 export
//! Usage: kitchen workshop|night FOLDER_OF_THE_MODEL FOLDER_OF_THE_PICTURES WIDTHxHEIGHT

use std::time::{Duration, Instant};

use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::{AssetPlugin, UnapprovedPathMode};
use bevy::camera::RenderTarget;
use bevy::diagnostic::DiagnosticsStore;
use bevy::ecs::system::SystemParam;
use bevy::gltf::{Gltf, GltfMaterial, GltfMesh, GltfNode};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use bevy::render::diagnostic::RenderDiagnosticsPlugin;
use bevy::render::render_resource::TextureFormat;
use bevy::render::storage::ShaderBuffer;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use game::ambience::Ambience;
use game::direct::{self, Direct};
use game::dress::{BULB, dress};
use game::engine;
use game::headlights::Reach;
use game::matter::{Grains, Matter};
use game::settings::Look;
use game::sunlight::{self, Shadows, Toy};
use game::views::lens;

const SETTLING: Duration = Duration::from_secs(2);
/// Frames for each picture, long enough for the shaders the first time.
const PATIENCE: u32 = 60;
const MEASURED: u32 = 1500;

#[derive(Resource)]
struct Kitchen {
    look: Look,
    model: Handle<Gltf>,
    pictures: String,
    target: Handle<Image>,
}

#[derive(Default, Resource)]
struct Shots {
    from: Vec<(String, Transform)>,
    frame: u32,
    times: Vec<f64>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [name, models, pictures, size] = &args[..] else {
        eprintln!("usage: kitchen workshop|night MODELS PICTURES WIDTHxHEIGHT");
        std::process::exit(2);
    };
    let look = match name.as_str() {
        "night" => Look::Night,
        _ => Look::Workshop,
    };
    let side = |text: &str| text.parse().unwrap_or(720);
    let (width, height) = size.split_once('x').unwrap_or(("1280", "720"));
    let folder = std::path::absolute(models).unwrap_or_else(|_| models.into());

    let mut app = App::new();
    app.add_plugins(
        engine::plugins()
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(AssetPlugin {
                file_path: folder.display().to_string(),
                unapproved_path_mode: UnapprovedPathMode::Allow,
                ..default()
            })
            .disable::<WinitPlugin>(),
    )
    .add_plugins((
        ScheduleRunnerPlugin::run_loop(Duration::ZERO),
        RenderDiagnosticsPlugin,
        sunlight::plugin,
        direct::plugin,
    ))
    .init_resource::<Grains>()
    .init_resource::<Shots>()
    .insert_resource(ClearColor(dress(look).distance))
    .add_systems(Update, (build, shoot.run_if(resource_exists::<Shadows>)));
    let target = app
        .world_mut()
        .resource_mut::<Assets<Image>>()
        .add(Image::new_target_texture(
            side(width),
            side(height),
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
    let model = app
        .world()
        .resource::<AssetServer>()
        .load(format!("{name}.glb"));
    app.insert_resource(Kitchen {
        look,
        model,
        pictures: pictures.clone(),
        target,
    });
    app.run();
}

fn matter(name: &str) -> Matter {
    match name {
        "wood" => Matter::Wood,
        "felt" => Matter::Felt,
        "lacquer" => Matter::Lacquer,
        "ceramic" => Matter::Ceramic,
        "sugar" => Matter::Sugar,
        "card" => Matter::Card,
        "bread" => Matter::Bread,
        "peel" => Matter::Peel,
        "metal" => Matter::Metal,
        "rubber" => Matter::Rubber,
        "plaster" => Matter::Plaster,
        "bulb" => Matter::Bulb,
        _ => Matter::Plastic,
    }
}

/// The colour carries the material, and metres become textures.
fn dressed(mut mesh: Mesh, matter: Matter) -> Mesh {
    let count = mesh.count_vertices();
    let mut colors = match mesh.remove_attribute(Mesh::ATTRIBUTE_COLOR) {
        Some(VertexAttributeValues::Float32x4(colors)) => colors,
        other => {
            warn!("the colours are missing: {}", other.is_some());
            vec![[0.5; 4]; count]
        }
    };
    if matter == Matter::Bulb {
        // The file cannot hold a colour that shines.
        colors.fill(BULB.to_linear().to_f32_array());
    }
    colors
        .iter_mut()
        .for_each(|color| color[3] = f32::from(matter as u8));
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    if let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0) {
        uvs.iter_mut()
            .for_each(|uv| *uv = uv.map(|metres| metres / matter.metres()));
    }
    mesh.remove_attribute(Mesh::ATTRIBUTE_TANGENT);
    mesh
}

/// What the file holds.
#[derive(SystemParam)]
struct Parts<'w> {
    gltfs: Res<'w, Assets<Gltf>>,
    shapes: Res<'w, Assets<GltfMesh>>,
    nodes: Res<'w, Assets<GltfNode>>,
    names: Res<'w, Assets<GltfMaterial>>,
}

#[derive(SystemParam)]
struct Stock<'w> {
    grains: ResMut<'w, Grains>,
    meshes: ResMut<'w, Assets<Mesh>>,
    toys: ResMut<'w, Assets<Toy>>,
    images: ResMut<'w, Assets<Image>>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
}

fn build(
    mut commands: Commands,
    kitchen: Res<Kitchen>,
    done: Option<Res<Shadows>>,
    parts: Parts,
    stock: Stock,
    mut shots: ResMut<Shots>,
) {
    let Parts {
        gltfs,
        shapes,
        nodes,
        names,
    } = parts;
    let Stock {
        mut grains,
        mut meshes,
        mut toys,
        mut images,
        mut buffers,
    } = stock;
    let (None, Some(gltf)) = (done, gltfs.get(&kitchen.model)) else {
        return;
    };
    if names.len() < gltf.materials.len() {
        return;
    }
    let mut whole: Option<Mesh> = None;
    for primitive in gltf
        .meshes
        .iter()
        .filter_map(|m| shapes.get(m))
        .flat_map(|m| &m.primitives)
    {
        let name = gltf
            .named_materials
            .iter()
            .find(|(_, m)| Some(*m) == primitive.material.as_ref());
        let Some(mesh) = meshes.get(&primitive.mesh) else {
            return;
        };
        let mesh = dressed(mesh.clone(), matter(name.map_or("", |(name, _)| name)));
        match &mut whole {
            Some(whole) => whole
                .merge(&mesh)
                .unwrap_or_else(|e| error!("a part is missing: {e}")),
            None => whole = Some(mesh),
        }
    }
    let Some(scene) = whole else { return };
    println!("{} triangles", scene.indices().map_or(0, |i| i.len() / 3));
    let karts: Vec<_> = (1..=10)
        .filter_map(|n| gltf.named_nodes.get(format!("kart{n}").as_str()))
        .filter_map(|node| nodes.get(node))
        .map(|node| node.transform)
        .collect();
    // The karts already cast their shadows with the rest.
    let nothing = Cuboid::from_length(0.001).into();
    let light = dress(kitchen.look).light;
    let shadows = Shadows::new(
        (kitchen.look, &light, grains.get(&mut images)),
        [scene, nothing],
        karts.len(),
        &mut meshes,
        &mut images,
        &mut buffers,
    );
    let places = karts.iter().map(|kart| (kart, Ambience::OPEN));
    shadows.place(places, Reach::Everything, &mut buffers);
    commands.spawn((
        Mesh3d(shadows.scenery()),
        MeshMaterial3d(toys.add(shadows.toy())),
    ));
    commands.insert_resource(shadows);

    let behind = |kart: &Transform| {
        let from = kart.translation - 5.4 * kart.forward() + Vec3::Y * 2.5;
        Transform::from_translation(from).looking_at(
            kart.translation + 4.0 * kart.forward() + Vec3::Y * 0.6,
            Vec3::Y,
        )
    };
    shots.from = karts
        .iter()
        .enumerate()
        .map(|(n, k)| (format!("v{}", n + 1), behind(k)))
        .collect();
    if let Some(kart) = karts.get(6) {
        let at = kart.translation;
        let hero = Transform::from_translation(at + Vec3::new(3.0, 1.83, -4.1));
        shots.from.push((
            "hero".into(),
            hero.looking_at(at + Vec3::new(0.0, 0.65, 0.1), Vec3::Y),
        ));
        shots.from.push(("turn".into(), behind(kart)));
    }
    commands.spawn((
        lens(),
        Direct,
        RenderTarget::Image(kitchen.target.clone().into()),
    ));
}

/// Takes each picture in turn, then stays on the last one to measure it.
fn shoot(
    mut commands: Commands,
    kitchen: Res<Kitchen>,
    mut shots: ResMut<Shots>,
    mut camera: Query<&mut Transform, With<Camera3d>>,
    store: Res<DiagnosticsStore>,
    mut exit: MessageWriter<AppExit>,
    mut start: Local<Option<Instant>>,
) {
    // The first frames are empty, until the graphics card has its programs.
    if start.get_or_insert_with(Instant::now).elapsed() < SETTLING {
        return;
    }
    let (turn, frame) = (shots.frame / PATIENCE, shots.frame % PATIENCE);
    shots.frame += 1;
    if let Some((name, from)) = shots.from.get(turn as usize) {
        if let Ok(mut camera) = camera.single_mut() {
            *camera = *from;
        }
        if frame == PATIENCE - 5 {
            let path = format!("{}/{name}.png", kitchen.pictures);
            commands
                .spawn(Screenshot::image(kitchen.target.clone()))
                .observe(save_to_disk(path));
        }
        return;
    }
    let of_card = store.iter().filter(|d| {
        let path = d.path().as_str();
        path.starts_with("render/") && path.ends_with("/elapsed_gpu")
    });
    let total: f64 = of_card
        .filter_map(|d| d.measurement())
        .map(|m| m.value)
        .sum();
    shots.times.push(total);
    if shots.times.len() as u32 == MEASURED {
        shots.times.sort_by(f64::total_cmp);
        let at = |share: f64| shots.times[(f64::from(MEASURED) * share) as usize];
        println!(
            "graphics card, ms: median {:.2}, p99 {:.2}",
            at(0.5),
            at(0.99)
        );
        exit.write(AppExit::Success);
    }
}
