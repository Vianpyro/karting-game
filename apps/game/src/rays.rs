//! Lights the race with rays, on graphics cards that trace them. Everything visible gets a twin in
//! the materials of Bevy, which only the cameras of this module see.

use std::collections::HashMap;

use bevy::asset::RenderAssetUsages;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::{RenderLayers, VisibilitySystems};
use bevy::camera::{CameraMainTextureUsages, Exposure, Hdr};
use bevy::light::EnvironmentMapLight;
use bevy::material::OpaqueRendererMethod;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::pbr::DefaultOpaqueRendererMethod;
use bevy::prelude::*;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureUsages, TextureViewDescriptor,
    TextureViewDimension,
};
use bevy::render::renderer::RenderDevice;
use bevy::solari::prelude::{RaytracingMesh3d, SolariLighting, SolariPlugins};

use crate::direct::Direct;
use crate::dress::{BULB, HEADLIGHT, dress};
use crate::matter::Matter;
use sim::Boost;

use crate::scenery::effects::Effects;
use crate::scenery::flames::Flame;
use crate::scenery::{Daylight, Lantern};
use crate::settings::{Detail, Rays, Settings};
use crate::sunlight::Toy;
use crate::views::{View, layer_of};

/// Far from those of the views.
pub(crate) const LAYER: usize = 40;
const SKY: usize = 8;

mod develop;
mod grains;

use develop::{Glow, Glows};

/// Only loads the rays for a player who has chosen them, so that they change nothing for the others.
/// Comes after the settings.
pub struct RaysPlugin;

impl Plugin for RaysPlugin {
    fn build(&self, app: &mut App) {
        let settings = app.world().get_resource::<Settings>();
        if settings.is_some_and(|it| it.detail == Detail::Traced) {
            app.add_plugins(load);
        }
    }

    /// The graphics card is known, and the first race is not prepared yet.
    fn finish(&self, app: &mut App) {
        let world = app.world_mut();
        if !world.get_resource::<RenderDevice>().is_some_and(traces) {
            return;
        }
        let rays = if world.contains_resource::<Twins>() {
            Rays::Ready
        } else {
            Rays::FromNextStart
        };
        if let Some(mut settings) = world.get_resource_mut::<Settings>() {
            settings.find_rays(rays);
        }
    }
}

/// Never tried on a Mac.
fn traces(device: &RenderDevice) -> bool {
    let needed = SolariPlugins::required_wgpu_features();
    cfg!(not(target_os = "macos")) && device.features().contains(needed)
}

fn load(app: &mut App) {
    app.add_plugins((SolariPlugins, develop::plugin, grains::plugin))
        // The plugins of the rays change it for every camera, and the usual one would draw no flame.
        .insert_resource(DefaultOpaqueRendererMethod::forward())
        .init_resource::<Twins>()
        .add_systems(
            Update,
            (
                equip.before(light),
                (light, grains::start).run_if(are_on),
                undo.run_if(condition_changed_to(false, are_on)),
                forget,
            ),
        )
        .add_systems(
            PostUpdate,
            (
                (renew, twin, flare, hang)
                    .chain()
                    .before(TransformSystems::Propagate)
                    .before(VisibilitySystems::VisibilityPropagate),
                show.after(VisibilitySystems::VisibilityPropagate),
                gather
                    .after(TransformSystems::Propagate)
                    .after(VisibilitySystems::VisibilityPropagate),
            )
                .run_if(are_on),
        );
}

fn are_on(lit: Query<(), With<SolariLighting>>) -> bool {
    !lit.is_empty()
}

/// A colour and a material.
type Key = ([u32; 3], u32);

#[derive(Default, Resource)]
struct Twins {
    meshes: HashMap<AssetId<Mesh>, Vec<(Key, Handle<Mesh>)>>,
    materials: HashMap<Key, Handle<StandardMaterial>>,
    /// Those of each material, once they are made.
    grains: HashMap<u32, [Handle<Image>; 3]>,
}

impl Twins {
    fn put_on(&self, matter: u32, material: &mut StandardMaterial) {
        let Some([tones, normals, roughness]) = self.grains.get(&matter) else {
            return;
        };
        material.base_color = Color::from(material.base_color.to_linear() * 2.0).with_alpha(1.0);
        material.base_color_texture = Some(tones.clone());
        material.normal_map_texture = Some(normals.clone());
        material.metallic_roughness_texture = Some(roughness.clone());
        (material.perceptual_roughness, material.metallic) = (1.0, 1.0);
    }
}

/// Drawn with the materials of Bevy in place of its parent.
#[derive(Component)]
struct Twin;

/// Has the twins of this mesh.
#[derive(Component)]
struct Twinned(AssetId<Mesh>);

/// What the rays meet, unless it is hidden.
#[derive(Component)]
struct Traced(Handle<Mesh>);

/// How much more a lamp lights than its colour tells, to give as much as those of the game.
fn power(color: LinearRgba) -> f32 {
    match Color::from(color) {
        BULB => 30.0,
        HEADLIGHT => 40.0,
        _ => 1.0,
    }
}

fn standard((color, matter): Key) -> StandardMaterial {
    let [red, green, blue] = color.map(f32::from_bits);
    let color = LinearRgba::rgb(red, green, blue);
    if matter == Matter::Bulb as u32 {
        return StandardMaterial {
            base_color: Color::BLACK,
            emissive: color * power(color),
            opaque_render_method: OpaqueRendererMethod::Deferred,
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
        opaque_render_method: OpaqueRendererMethod::Deferred,
        // The road is seen from below too.
        double_sided: true,
        cull_mode: None,
        metallic: if matter == Matter::Metal as u32 {
            1.0
        } else {
            0.0
        },
        ..default()
    }
}

/// Where the texture goes across a triangle, and on which side of it is up.
fn tangent([a, b, c]: [Vec3; 3], [u, v, w]: [Vec2; 3]) -> Vec4 {
    let (along, aside) = (b - a, c - a);
    let (first, second) = (v - u, w - u);
    let area = first.perp_dot(second);
    let across = (along * second.y - aside * first.y) * area.signum();
    // Its bitangent is the other way on a texture seen in a mirror.
    across.extend(if area < 0.0 { -1.0 } else { 1.0 })
}

/// The same paint, more or less in the shade.
fn is_paint_of(one: Vec3, other: Vec3) -> bool {
    let tint = |color: Vec3| color / color.max_element().max(1e-5);
    tint(one).abs_diff_eq(tint(other), 0.03)
}

/// The colour of each triangle. The toys come with their creases already dark, which rays do better,
/// so that each of their pieces gets back the colour of its brightest point.
fn paints(corners: &[[usize; 3]], positions: &[[f32; 3]], colors: &[[f32; 4]]) -> Vec<Vec3> {
    /// Under this, two pieces have their own paint.
    const ALIKE: f32 = 0.85;
    let color = |vertex: usize| Vec4::from(colors[vertex]).truncate();
    let is_shaded = corners
        .iter()
        .any(|[a, b, c]| color(*a) != color(*b) || color(*a) != color(*c));
    if !is_shaded {
        return corners.iter().map(|[a, ..]| color(*a)).collect();
    }
    fn root(above: &mut [usize], mut at: usize) -> usize {
        while above[at] != at {
            above[at] = above[above[at]];
            at = above[at];
        }
        at
    }
    let mut above: Vec<usize> = (0..positions.len()).collect();
    let mut places: HashMap<[u32; 3], Vec<usize>> = HashMap::new();
    for vertex in corners.as_flattened() {
        let same = places
            .entry(positions[*vertex].map(f32::to_bits))
            .or_default();
        let twin = same.iter().find(|other| {
            colors[**other][3] == colors[*vertex][3] && is_paint_of(color(**other), color(*vertex))
        });
        if let Some(twin) = twin {
            let (one, other) = (root(&mut above, *twin), root(&mut above, *vertex));
            above[one] = other;
        } else {
            same.push(*vertex);
        }
    }
    for [a, b, c] in corners {
        for other in [b, c] {
            let (one, other) = (root(&mut above, *a), root(&mut above, *other));
            above[one] = other;
        }
    }
    let mut pieces: HashMap<usize, Vec3> = HashMap::new();
    for vertex in corners.as_flattened() {
        let brightest = pieces.entry(root(&mut above, *vertex)).or_default();
        if color(*vertex).element_sum() > brightest.element_sum() {
            *brightest = color(*vertex);
        }
    }
    let mut order: Vec<_> = pieces.iter_mut().map(|(_, paint)| paint).collect();
    order.sort_by(|a, b| b.element_sum().total_cmp(&a.element_sum()));
    let mut known: Vec<Vec3> = Vec::new();
    for paint in order {
        let alike = known
            .iter()
            .find(|it| is_paint_of(**it, *paint) && paint.max_element() > ALIKE * it.max_element());
        match alike {
            Some(alike) => *paint = *alike,
            None => known.push(*paint),
        }
    }
    corners
        .iter()
        .map(|[a, ..]| pieces[&root(&mut above, *a)])
        .collect()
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
    let triangles = order.as_chunks::<3>().0;
    for (corners, paint) in triangles.iter().zip(paints(triangles, positions, colors)) {
        let matter = colors[corners[0]][3];
        let key = (paint.to_array().map(f32::to_bits), matter.round() as u32);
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
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_TANGENT,
            corners
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|corners| {
                    let [a, b, c] = [0, 1, 2].map(|n| Vec3::from(positions[corners[n]]));
                    let [u, v, w] = [0, 1, 2].map(|n| Vec2::from(uvs[corners[n]]));
                    let way = tangent([a, b, c], [u, v, w]);
                    [0, 1, 2].map(|n| {
                        let normal = Vec3::from(normals[corners[n]]);
                        let flat = way
                            .truncate()
                            .reject_from(normal)
                            .normalize_or(normal.any_orthonormal_vector());
                        flat.extend(way.w).to_array()
                    })
                })
                .collect::<Vec<_>>(),
        )
        .with_inserted_indices(Indices::U32((0..count as u32).collect()))
    };
    parts
        .into_iter()
        .map(|(key, corners)| (key, part(corners)))
        .collect()
}

/// A digit that turns becomes another shape.
fn renew(
    mut commands: Commands,
    turned: Query<(Entity, &Mesh3d, &Twinned, &Children), Changed<Mesh3d>>,
    twins: Query<(), With<Twin>>,
) {
    for (entity, mesh, twinned, children) in &turned {
        if mesh.id() == twinned.0 {
            continue;
        }
        commands.entity(entity).remove::<Twinned>();
        for child in children.iter().filter(|child| twins.contains(*child)) {
            commands.entity(child).despawn();
        }
    }
}

fn key(color: Color, matter: Matter) -> Key {
    let color = color.to_linear().to_vec3().to_array();
    (color.map(f32::to_bits), matter as u32)
}

/// Makes the twins of what is seen for the first time.
fn twin(
    mut commands: Commands,
    mut twins: ResMut<Twins>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    toys: Res<Assets<Toy>>,
    settings: Res<Settings>,
    seen: Query<(Entity, &Mesh3d, &MeshMaterial3d<Toy>, &InheritedVisibility), Without<Twinned>>,
) {
    let twins = &mut *twins;
    let dress = dress(settings.look());
    // The light of the sky goes through it.
    let glass = key(dress.glass.0, dress.glass.1);
    for (entity, mesh, toy, visible) in &seen {
        if !visible.get() || toys.get(toy).is_none_or(Toy::is_only_depth) {
            continue;
        }
        let id = mesh.id();
        let parts = match twins.meshes.get(&id) {
            Some(parts) => parts.clone(),
            None => {
                let Some(parts) = meshes.get(id).map(split) else {
                    continue;
                };
                let parts: Vec<_> = parts
                    .into_iter()
                    .map(|(key, part)| (key, meshes.add(part)))
                    .collect();
                twins.meshes.insert(id, parts.clone());
                parts
            }
        };
        commands.entity(entity).insert(Twinned(id));
        for (paint_key, part) in &parts {
            let paint = match twins.materials.get(paint_key) {
                Some(paint) => paint.clone(),
                None => {
                    let mut paint = standard(*paint_key);
                    twins.put_on(paint_key.1, &mut paint);
                    let paint = materials.add(paint);
                    twins.materials.insert(*paint_key, paint.clone());
                    paint
                }
            };
            let mut twin = commands.spawn((
                ChildOf(entity),
                Twin,
                Mesh3d(part.clone()),
                MeshMaterial3d(paint),
                RenderLayers::layer(LAYER),
            ));
            if *paint_key != glass {
                twin.insert(Traced(part.clone()));
            }
        }
    }
}

/// What shines with a material of Bevy. No ray meets it, since what moves fast leaves a trail in
/// the filter.
#[derive(Component)]
struct Flare;

type New = (
    Without<Twin>,
    Or<(Changed<MeshMaterial3d<StandardMaterial>>, Without<Flare>)>,
    Without<Traced>,
);

/// How much more flames and embers light than their colour tells.
const POWER: f32 = 6.0;

/// It gives light too.
fn flare(
    mut commands: Commands,
    mut materials: ResMut<Assets<StandardMaterial>>,
    painted: Query<(Entity, &MeshMaterial3d<StandardMaterial>, Has<Flare>), New>,
) {
    for (entity, material, is_ready) in &painted {
        if materials
            .get(material)
            .is_some_and(|it| it.emissive == LinearRgba::BLACK)
            && let Some(mut material) = materials.get_mut(material)
        {
            material.emissive = material.base_color.to_linear() * POWER;
            material.opaque_render_method = OpaqueRendererMethod::Deferred;
        }
        if !is_ready {
            commands
                .entity(entity)
                .insert((Flare, RenderLayers::from_layers(&[0, LAYER])));
        }
    }
}

/// Tells the filter where the flames are, and the wheels that make sparks.
fn gather(
    mut glows: ResMut<Glows>,
    materials: Res<Assets<StandardMaterial>>,
    effects: Res<Effects>,
    eyes: Query<&GlobalTransform, With<SolariLighting>>,
    flares: Query<
        (
            &GlobalTransform,
            &Aabb,
            &MeshMaterial3d<StandardMaterial>,
            &InheritedVisibility,
        ),
        With<Flare>,
    >,
    flames: Query<(&GlobalTransform, &InheritedVisibility), With<Flame>>,
) {
    let Ok(eye) = eyes.single() else { return };
    let mut seen: Vec<_> = flares
        .iter()
        .filter(|(.., visible)| visible.get())
        .filter_map(|(at, bounds, material, _)| {
            Some(Glow {
                position: at.transform_point(bounds.center.into()),
                radius: bounds.half_extents.element_product().cbrt(),
                color: materials.get(material)?.emissive.to_vec3(),
            })
        })
        .chain(
            flames
                .iter()
                .filter(|(_, visible)| visible.get())
                .map(|(at, _)| Glow {
                    position: at.transform_point(0.4 * Vec3::Y),
                    radius: 0.2,
                    color: Color::srgb(1.0, 0.6, 0.1).to_linear().to_vec3() * POWER,
                }),
        )
        .chain(effects.embers().flat_map(|ember| {
            let color = match ember.heat {
                None => Color::srgb(0.95, 0.95, 0.95),
                Some(Boost::Small) => Color::srgb(0.2, 0.85, 1.0),
                Some(Boost::Large) => Color::srgb(1.0, 0.45, 0.1),
            };
            ember.at.map(|position| Glow {
                position,
                radius: 0.13,
                color: color.to_linear().to_vec3() * POWER,
            })
        }))
        .collect();
    let away = |glow: &Glow| glow.position.distance_squared(eye.translation());
    seen.sort_by(|a, b| away(a).total_cmp(&away(b)));
    *glows = Glows::nearest(seen);
}

/// The lamps of the house, that only rays meet.
fn hang(
    mut commands: Commands,
    settings: Res<Settings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    lanterns: Query<(Entity, &Lantern), Without<Traced>>,
    skies: Query<(Entity, &Daylight), Without<Traced>>,
) {
    let dress = dress(settings.look());
    let shine = |color: Vec3| StandardMaterial {
        base_color: Color::BLACK,
        emissive: LinearRgba::rgb(color.x, color.y, color.z),
        opaque_render_method: OpaqueRendererMethod::Deferred,
        ..default()
    };
    for (entity, sky) in &skies {
        let board = meshes.add(ready(
            Rectangle::new(2.0 * sky.half.x, 2.0 * sky.half.y).into(),
        ));
        let light = materials.add(shine(dress.glass.0.to_linear().to_vec3() * SKYLIGHT));
        commands
            .entity(entity)
            .insert((Traced(board), MeshMaterial3d(light)));
    }
    /// How much brighter the sky is than its window looks.
    const SKYLIGHT: f32 = 48.0;
    for (entity, lantern) in &lanterns {
        let color = dress.light.lamps * lantern.power / lantern.radius.powi(2);
        let ball = Sphere::new(lantern.radius)
            .mesh()
            .ico(1)
            .unwrap_or_else(|_| Sphere::new(lantern.radius).into());
        let ball = meshes.add(ready(ball));
        let light = materials.add(shine(color));
        commands
            .entity(entity)
            .insert((Traced(ball), MeshMaterial3d(light)));
    }
}

/// With all that the rays read.
fn ready(mut mesh: Mesh) -> Mesh {
    let count = mesh.count_vertices();
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0, 0.0, 0.0, 1.0]; count]);
    let order: Vec<u32> = match mesh.indices() {
        Some(indices) => indices.iter().map(|at| at as u32).collect(),
        None => (0..count as u32).collect(),
    };
    mesh.insert_indices(Indices::U32(order));
    mesh
}

/// Lets go of the twins of what is gone.
fn forget(mut gone: MessageReader<AssetEvent<Mesh>>, mut twins: ResMut<Twins>) {
    for event in gone.read() {
        if let AssetEvent::Removed { id } = event {
            twins.meshes.remove(id);
        }
    }
}

/// Flames, lamps and the sky.
type Lights = (Or<(With<Traced>, With<Flare>)>, Without<Twin>);

/// Nothing stays for the rays once the race is over.
fn undo(
    mut commands: Commands,
    mut twins: ResMut<Twins>,
    suns: Query<Entity, With<Sun>>,
    added: Query<Entity, With<Twin>>,
    twinned: Query<Entity, With<Twinned>>,
    lights: Query<Entity, Lights>,
) {
    for entity in suns.iter().chain(&added) {
        commands.entity(entity).despawn();
    }
    for entity in &twinned {
        commands.entity(entity).remove::<Twinned>();
    }
    for entity in &lights {
        commands
            .entity(entity)
            .remove::<(Traced, Flare, RaytracingMesh3d, RenderLayers)>();
    }
    twins.meshes.clear();
}

type Shown = Or<(Added<Traced>, Changed<InheritedVisibility>)>;

/// Rays meet what is hidden too, unless it leaves their world.
fn show(mut commands: Commands, changed: Query<(Entity, &Traced, &InheritedVisibility), Shown>) {
    for (entity, traced, visible) in &changed {
        let mut entity = commands.entity(entity);
        if visible.get() {
            entity.insert(RaytracingMesh3d(traced.0.clone()));
        } else {
            entity.remove::<RaytracingMesh3d>();
        }
    }
}

#[derive(Component)]
struct Sun;

fn light(mut commands: Commands, settings: Res<Settings>, suns: Query<Entity, With<Sun>>) {
    if !settings.is_changed() && !suns.is_empty() {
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

/// Decides at the start of a race, on a graphics card that traces rays. Bevy only lights a view that
/// has the screen for itself, and cannot go back to the usual light with the same camera.
fn equip(
    mut commands: Commands,
    settings: Res<Settings>,
    mut images: ResMut<Assets<Image>>,
    views: Query<(Entity, &View)>,
    new: Query<(), Added<View>>,
) {
    if new.is_empty() || (settings.detail, settings.rays()) != (Detail::Traced, Rays::Ready) {
        return;
    }
    let Ok((camera, view)) = views.single() else {
        return;
    };
    let sky = images.add(sky(&settings));
    commands.entity(camera).remove::<Direct>().insert((
        Hdr,
        Msaa::Off,
        CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        SolariLighting {
            // Neighbours that share their lamps leave clouds the filter cannot smooth.
            restir: false,
            ..default()
        },
        develop::Developed,
        RenderLayers::from_layers(&[LAYER, layer_of(view.rank)]),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_crease_does_not_darken_a_whole_triangle() {
        let positions = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
        ];
        let [light, dark, blue] = [
            [0.8, 0.4, 0.2, 0.0],
            [0.4, 0.2, 0.1, 0.0],
            [0.1, 0.2, 0.9, 0.0],
        ];
        let corners = [[0, 1, 2], [1, 3, 2], [4, 5, 6]];
        let all = [positions.as_slice(), &positions[..3]].concat();
        let shaded = [dark, light, light, dark, blue, blue, blue];
        let [wood, sky] = [light, blue].map(|it| Vec4::from(it).truncate());
        assert_eq!(paints(&corners, &all, &shaded), [wood, wood, sky]);

        // Two bands of one hue that touch keep their own.
        let bands = [light, light, light, dark, dark, dark];
        let touching = [0, 1, 2, 1, 3, 2].map(|n| positions[n]);
        let faded = Vec4::from(dark).truncate();
        assert_eq!(
            paints(&[[0, 1, 2], [3, 4, 5]], &touching, &bands),
            [wood, faded]
        );
    }

    #[test]
    fn half_floats_keep_the_light() {
        for (value, bits) in [
            (0.0, 0),
            (1.0, 0x3c00),
            (0.5, 0x3800),
            (0.75, 0x3a00),
            (2.0, 0x4000),
        ] {
            assert_eq!(half(value), bits, "{value}");
        }
    }

    #[test]
    fn a_tangent_follows_the_texture_even_in_a_mirror() {
        let corners = [Vec3::ZERO, Vec3::X, Vec3::Y];
        let across = tangent(corners, [Vec2::ZERO, Vec2::X, Vec2::Y]);
        assert_eq!(across, Vec4::new(1.0, 0.0, 0.0, 1.0));
        let mirrored = tangent(corners, [Vec2::ZERO, Vec2::NEG_X, Vec2::Y]);
        assert_eq!(mirrored, Vec4::new(-1.0, 0.0, 0.0, -1.0));
    }

    #[test]
    fn a_shape_is_cut_by_colour_and_nothing_is_lost() {
        let colors = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 8.0]];
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0, 1.0, 2.0]; 9])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 9])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 9])
        .with_inserted_attribute(
            Mesh::ATTRIBUTE_COLOR,
            (0..9)
                .map(|n| colors[usize::from(n >= 6)])
                .collect::<Vec<_>>(),
        );
        let mut parts: Vec<_> = split(&mesh)
            .into_iter()
            .map(|((_, matter), part)| (matter, part.count_vertices()))
            .collect();
        parts.sort_unstable();
        assert_eq!(parts, [(Matter::Wood as u32, 6), (Matter::Metal as u32, 3)]);
    }
}
