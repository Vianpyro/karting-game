//! Lights the race with rays, on graphics cards that trace them. Everything visible gets a twin in
//! the materials of Bevy, which only the cameras of this module see.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::camera::{CameraMainTextureUsages, Exposure, Hdr};
use bevy::light::EnvironmentMapLight;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::solari::prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins};

use crate::direct::Direct;
use crate::dress::dress;
use crate::matter::Matter;
use crate::settings::Settings;
use crate::sunlight::Toy;
use crate::views::View;

/// Far from those of the views.
const LAYER: usize = 40;
const SKY: usize = 8;

mod develop;

pub fn plugin(app: &mut App) {
    app.add_plugins((SolariPlugins, develop::plugin))
        .init_resource::<Twins>()
        .add_systems(Update, (light, equip))
        .add_systems(
            PostUpdate,
            (twin, show)
                .chain()
                .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        );
}

/// A colour and a material.
type Key = ([u32; 3], u32);

#[derive(Default, Resource)]
struct Twins {
    meshes: HashMap<AssetId<Mesh>, Vec<(Key, Handle<Mesh>)>>,
    materials: HashMap<Key, Handle<StandardMaterial>>,
}

/// Has its twins.
#[derive(Component)]
struct Twinned;

#[derive(Component)]
struct Twin(Handle<Mesh>);

fn standard((color, matter): Key) -> StandardMaterial {
    let [red, green, blue] = color.map(f32::from_bits);
    let color = LinearRgba::rgb(red, green, blue);
    if matter == Matter::Bulb as u32 {
        return StandardMaterial {
            base_color: Color::BLACK,
            emissive: color,
            ..default()
        };
    }
    let roughness = match matter {
        m if m == Matter::Ceramic as u32 => 0.16,
        m if m == Matter::Lacquer as u32 => 0.37,
        m if m == Matter::Felt as u32 => 0.95,
        _ => 0.6,
    };
    StandardMaterial {
        base_color: color.into(),
        perceptual_roughness: roughness,
        metallic: if matter == Matter::Metal as u32 {
            1.0
        } else {
            0.0
        },
        ..default()
    }
}

/// A mesh for each colour, since rays know the materials but not the colours of the vertices.
fn split(mesh: &Mesh) -> Vec<(Key, Mesh)> {
    let floats = |attribute| {
        mesh.attribute(attribute)
            .and_then(VertexAttributeValues::as_float3)
            .unwrap_or_default()
    };
    let positions = floats(Mesh::ATTRIBUTE_POSITION);
    let normals = floats(Mesh::ATTRIBUTE_NORMAL);
    let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
    else {
        return Vec::new();
    };
    let Some(VertexAttributeValues::Float32x2(uvs)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else {
        return Vec::new();
    };
    let order: Vec<usize> = match mesh.indices() {
        Some(indices) => indices.iter().collect(),
        None => (0..positions.len()).collect(),
    };
    let mut parts: HashMap<Key, Vec<usize>> = HashMap::new();
    for corners in order.chunks_exact(3) {
        let [red, green, blue, matter] = colors[corners[0]];
        let key = ([red, green, blue].map(f32::to_bits), matter.round() as u32);
        parts.entry(key).or_default().extend(corners);
    }
    let part = |corners: Vec<usize>| {
        let count = corners.len();
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_POSITION,
            corners.iter().map(|at| positions[*at]).collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_NORMAL,
            corners.iter().map(|at| normals[*at]).collect::<Vec<_>>(),
        )
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_UV_0,
            corners.iter().map(|at| uvs[*at]).collect::<Vec<_>>(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0, 0.0, 0.0, 1.0]; count])
        .with_inserted_indices(Indices::U32((0..count as u32).collect()))
    };
    parts
        .into_iter()
        .map(|(key, corners)| (key, part(corners)))
        .collect()
}

/// Makes the twins of what is seen for the first time.
fn twin(
    mut commands: Commands,
    mut twins: ResMut<Twins>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    toys: Res<Assets<Toy>>,
    seen: Query<(Entity, &Mesh3d, &MeshMaterial3d<Toy>, &InheritedVisibility), Without<Twinned>>,
) {
    let twins = &mut *twins;
    for (entity, mesh, toy, visible) in &seen {
        if !visible.get() || toys.get(toy).is_none_or(Toy::is_only_depth) {
            continue;
        }
        let id = mesh.id();
        if !twins.meshes.contains_key(&id) {
            let Some(parts) = meshes.get(id).map(split) else {
                continue;
            };
            info!("a twin of {} parts", parts.len());
            let parts = parts
                .into_iter()
                .map(|(key, part)| (key, meshes.add(part)))
                .collect();
            twins.meshes.insert(id, parts);
        }
        commands.entity(entity).insert(Twinned);
        for (key, part) in &twins.meshes[&id] {
            let paint = twins
                .materials
                .entry(*key)
                .or_insert_with(|| materials.add(standard(*key)));
            commands.spawn((
                ChildOf(entity),
                Twin(part.clone()),
                Mesh3d(part.clone()),
                MeshMaterial3d(paint.clone()),
                RenderLayers::layer(LAYER),
            ));
        }
    }
}

/// Rays meet what is hidden too, unless it leaves their world.
fn show(
    mut commands: Commands,
    changed: Query<(Entity, &Twin, &InheritedVisibility), Changed<InheritedVisibility>>,
) {
    for (entity, twin, visible) in &changed {
        let mut entity = commands.entity(entity);
        if visible.get() {
            entity.insert(RaytracingMesh3d(twin.0.clone()));
        } else {
            entity.remove::<RaytracingMesh3d>();
        }
    }
}

#[derive(Component)]
struct Sun;

fn light(mut commands: Commands, settings: Res<Settings>, suns: Query<Entity, With<Sun>>) {
    if !settings.is_changed() {
        return;
    }
    suns.iter().for_each(|sun| commands.entity(sun).despawn());
    let light = dress(settings.look()).light;
    let strength = light.sun.max_element();
    commands.spawn((
        Sun,
        DirectionalLight {
            color: Color::linear_rgb(
                light.sun.x / strength,
                light.sun.y / strength,
                light.sun.z / strength,
            ),
            // The game leaves out the pi of the diffuse light.
            illuminance: strength * std::f32::consts::PI,
            shadow_maps_enabled: false,
            ..default()
        },
        RenderLayers::layer(LAYER),
        Transform::default().looking_to(-light.from, Vec3::Y),
    ));
}

/// The light of the sky and of the ground, all around.
fn sky(settings: &Settings) -> Image {
    let light = dress(settings.look()).light;
    let mut data = Vec::new();
    for face in 0..6 {
        for y in 0..SKY {
            for x in 0..SKY {
                let [u, v] = [x, y].map(|at| (at as f32 + 0.5) / SKY as f32 * 2.0 - 1.0);
                let way = match face {
                    0 => Vec3::new(1.0, -v, -u),
                    1 => Vec3::new(-1.0, -v, u),
                    2 => Vec3::new(u, 1.0, v),
                    3 => Vec3::new(u, -1.0, -v),
                    4 => Vec3::new(u, -v, 1.0),
                    _ => Vec3::new(-u, -v, -1.0),
                };
                let color = light.ground.lerp(light.sky, way.normalize().y * 0.5 + 0.5);
                for part in color.extend(1.0).to_array() {
                    data.extend(half(part).to_le_bytes());
                }
            }
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: SKY as u32,
            height: SKY as u32,
            depth_or_array_layers: 6,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::Cube),
        ..default()
    });
    image
}

/// For numbers from 0.0001 to 60 000.
fn half(value: f32) -> u16 {
    let bits = value.to_bits();
    let exponent = ((bits >> 23) as i32 - 112).clamp(0, 30) as u32;
    if exponent == 0 {
        return 0;
    }
    ((exponent << 10) | ((bits >> 13) & 0x3ff)) as u16
}

fn equip(
    mut commands: Commands,
    settings: Res<Settings>,
    mut images: ResMut<Assets<Image>>,
    cameras: Query<Entity, Added<View>>,
) {
    for camera in &cameras {
        let sky = images.add(sky(&settings));
        commands.entity(camera).remove::<Direct>().insert((
            Hdr,
            Msaa::Off,
            CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
            SolariLighting::default(),
            develop::Developed,
            RenderLayers::layer(LAYER),
            // Light goes through as it is.
            Exposure {
                ev100: -(1.2_f32.log2()),
            },
            EnvironmentMapLight {
                diffuse_map: sky.clone(),
                specular_map: sky,
                intensity: 1.0,
                ..default()
            },
        ));
    }
}
