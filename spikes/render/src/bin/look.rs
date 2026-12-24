//! Renders the generated models in Bevy for V-0006. Usage: look MODELS_DIR OUTPUT_DIR

use std::f32::consts::PI;

use bevy::app::ScheduleRunnerPlugin;
use bevy::asset::AssetPlugin;
use bevy::camera::RenderTarget;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::gltf::GltfMaterialName;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;

#[derive(Resource)]
struct Shots(Vec<(&'static str, Handle<Image>)>);

#[derive(Resource)]
struct OutputDir(String);

#[derive(Component)]
struct Repainted;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.8, 0.9, 0.95)))
        .insert_resource(OutputDir(args[1].clone()))
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: args[0].clone(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: None,
                    exit_condition: ExitCondition::DontExit,
                    ..default()
                })
                .disable::<WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(
            std::time::Duration::from_millis(16),
        ))
        .add_systems(Startup, setup)
        .add_systems(Update, (repaint, shoot))
        .run();
}

// Blender (x, y, z) becomes (x, z, -y).
fn kart(x: f32, y: f32, heading: f32) -> Transform {
    Transform::from_xyz(x, 0.06, -y).with_rotation(Quat::from_rotation_y(-heading))
}

fn setup(
    mut commands: Commands,
    assets: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    commands.spawn(WorldAssetRoot(
        assets.load(GltfAssetLabel::Scene(0).from_asset("kitchen.glb")),
    ));

    let disc = meshes.add(Circle::new(1.25));
    let shadow = materials.add(StandardMaterial {
        base_color: Color::srgba(0.05, 0.03, 0.12, 0.4),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let karts = [
        ("kart_a.glb", kart(0.6, -9.0, 0.0)),
        ("kart_b.glb", kart(-1.9, -2.5, 0.08)),
        ("kart_c.glb", kart(2.2, 3.6, 0.35)),
    ];
    for (file, at) in karts {
        commands
            .spawn((
                WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(file))),
                at,
            ))
            .with_child((
                Mesh3d(disc.clone()),
                MeshMaterial3d(shadow.clone()),
                Transform::from_xyz(0.0, 0.03, 0.0)
                    .with_rotation(Quat::from_rotation_x(-PI / 2.0))
                    .with_scale(Vec3::new(0.85, 1.15, 1.0)),
            ));
    }

    commands.spawn((
        DirectionalLight {
            illuminance: 7500.0,
            color: Color::srgb(1.0, 0.93, 0.82),
            ..default()
        },
        Transform::from_xyz(-14.0, 26.0, 18.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.85, 0.9, 1.0),
        brightness: 500.0,
        ..default()
    });

    let hero = karts[0].1;
    let chase = Transform::from_translation(hero.translation + hero.back() * 5.2 + Vec3::Y * 2.7)
        .looking_at(
            hero.translation + hero.forward() * 4.0 + Vec3::Y * 0.6,
            Vec3::Y,
        );
    let shots = [
        ("chase", UVec2::new(960, 720), chase),
        (
            "kart_front",
            UVec2::new(960, 720),
            Transform::from_translation(hero.translation + Vec3::new(2.6, 1.7, -3.4))
                .looking_at(hero.translation + Vec3::Y * 0.8, Vec3::Y),
        ),
        (
            "kart_back",
            UVec2::new(960, 720),
            Transform::from_translation(hero.translation + Vec3::new(-2.2, 1.8, 3.6))
                .looking_at(hero.translation + Vec3::Y * 0.8, Vec3::Y),
        ),
        (
            "overview",
            UVec2::new(1600, 1000),
            Transform::from_xyz(-13.0, 17.0, 27.0).looking_at(Vec3::new(3.0, 0.0, -8.0), Vec3::Y),
        ),
    ];
    let mut handles = Vec::new();
    for (order, (name, size, at)) in shots.into_iter().enumerate() {
        let image = images.add(Image::new_target_texture(
            size.x,
            size.y,
            TextureFormat::Rgba8UnormSrgb,
            None,
        ));
        commands.spawn((
            Camera3d::default(),
            Msaa::Sample4,
            Tonemapping::None,
            Camera {
                order: order as isize,
                ..default()
            },
            Projection::from(PerspectiveProjection {
                fov: 1.0,
                ..default()
            }),
            RenderTarget::Image(image.clone().into()),
            at,
        ));
        handles.push((name, image));
    }
    commands.insert_resource(Shots(handles));
}

fn repaint(
    mut commands: Commands,
    parts: Query<(Entity, &GltfMaterialName), Without<Repainted>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (entity, name) in &parts {
        let material = match name.0.as_str() {
            "scenery" => StandardMaterial {
                unlit: true,
                ..default()
            },
            "toy" => StandardMaterial {
                perceptual_roughness: 0.35,
                reflectance: 0.4,
                ..default()
            },
            other => panic!("unknown material {other}"),
        };
        commands
            .entity(entity)
            .insert((MeshMaterial3d(materials.add(material)), Repainted));
    }
}

fn shoot(
    mut commands: Commands,
    mut frame: Local<u32>,
    painted: Query<(), With<Repainted>>,
    shots: Res<Shots>,
    dir: Res<OutputDir>,
    mut exit: MessageWriter<AppExit>,
) {
    // One scenery mesh and three karts of six parts.
    if painted.iter().count() < 19 {
        return;
    }
    *frame += 1;
    match *frame {
        90 => {
            for (name, image) in &shots.0 {
                commands
                    .spawn(Screenshot::image(image.clone()))
                    .observe(save_to_disk(format!("{}/{name}.png", dir.0)));
            }
        }
        240 => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
}
