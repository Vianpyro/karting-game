//! The grey track and its karts, built from plain shapes until the models replace them.

use std::f32::consts::PI;

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use sim::{Boost, KartId, Motion};
use track::{Track, VERGE};

use crate::Screen;
use crate::paint::PLAYERS;
use crate::race::Driving;
use crate::sunlight::{Shadows, Toy};

const FLOOR: f32 = -7.0;
const KERB: f32 = 0.5;
const LANES: usize = 8;
const SLAB: f32 = 0.6;

#[derive(Component)]
pub(crate) struct Model(KartId);

/// Shown while the kart is boosted.
#[derive(Component)]
pub(crate) struct Flame(KartId);

/// Shown during a drift, in the colour of its charge.
#[derive(Component)]
pub(crate) struct Spark(KartId);

#[derive(Resource)]
pub(crate) struct SparkPaints {
    none: Handle<StandardMaterial>,
    small: Handle<StandardMaterial>,
    large: Handle<StandardMaterial>,
}

pub(crate) fn build(
    mut commands: Commands,
    driving: Res<Driving>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut toys: ResMut<Assets<Toy>>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let track = driving.race().track();
    commands.insert_resource(ClearColor(Color::srgb(0.78, 0.86, 0.92)));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.85, 0.9, 1.0),
        brightness: 380.0,
        ..default()
    });
    let sun = Transform::from_xyz(-14.0, 40.0, 18.0).looking_at(Vec3::ZERO, Vec3::Y);
    commands.spawn((
        DespawnOnExit(Screen::Race),
        DirectionalLight {
            illuminance: 5200.0,
            color: Color::srgb(1.0, 0.95, 0.86),
            ..default()
        },
        sun,
    ));

    // The blocks come first because they hide the road.
    let casters = join(blocks(track).chain([road(track)]));
    let shadows = Shadows::new(
        &sun,
        [casters, kart(PLAYERS[0])],
        driving.race().karts().count(),
        &mut meshes,
        &mut images,
        &mut buffers,
    );
    let toy = toys.add(shadows.toy());
    for mesh in [shadows.scenery(), meshes.add(floor(track))] {
        commands.spawn((
            DespawnOnExit(Screen::Race),
            Mesh3d(mesh),
            MeshMaterial3d(toy.clone()),
        ));
    }
    commands.insert_resource(shadows);

    let pad = meshes.add(Cuboid::new(2.4, 0.06, 2.8));
    let glow = |color: Color| StandardMaterial {
        base_color: color,
        unlit: true,
        ..default()
    };
    let pad_paint = materials.add(glow(Color::srgb(1.0, 0.75, 0.2)));
    for at in track.boost_pads() {
        // Any pad is close to one sample.
        let nearest = track.samples().iter().min_by(|a, b| {
            let gap = |s: &track::Sample| s.position.distance_squared(*at);
            gap(a).total_cmp(&gap(b))
        });
        let Some(road) = nearest else { continue };
        commands.spawn((
            DespawnOnExit(Screen::Race),
            Mesh3d(pad.clone()),
            MeshMaterial3d(pad_paint.clone()),
            Transform::from_translation(*at).looking_to(road.forward, road.up()),
        ));
    }

    let sparks = SparkPaints {
        none: materials.add(glow(Color::srgb(0.95, 0.95, 0.95))),
        small: materials.add(glow(Color::srgb(0.2, 0.85, 1.0))),
        large: materials.add(glow(Color::srgb(1.0, 0.45, 0.1))),
    };
    let flame_paint = materials.add(glow(Color::srgb(1.0, 0.6, 0.1)));
    let flame = meshes.add(Cone::new(0.17, 0.9));
    let spark = meshes.add(Sphere::new(0.13));

    for (id, _) in driving.race().karts() {
        commands
            .spawn((
                DespawnOnExit(Screen::Race),
                Model(id),
                Mesh3d(meshes.add(kart(PLAYERS[id.index()]))),
                MeshMaterial3d(toy.clone()),
                Transform::default(),
            ))
            .with_children(|kart| {
                for x in [-0.3, 0.3] {
                    kart.spawn((
                        Flame(id),
                        Mesh3d(flame.clone()),
                        MeshMaterial3d(flame_paint.clone()),
                        Transform::from_xyz(x, 0.4, 1.35)
                            .with_rotation(Quat::from_rotation_x(PI / 2.0)),
                        Visibility::Hidden,
                    ));
                }
                for x in [-0.72, 0.72] {
                    kart.spawn((
                        Spark(id),
                        Mesh3d(spark.clone()),
                        MeshMaterial3d(sparks.none.clone()),
                        Transform::from_xyz(x, 0.14, 1.12),
                        Visibility::Hidden,
                    ));
                }
            });
    }
    commands.insert_resource(sparks);
}

pub(crate) fn move_karts(
    driving: Res<Driving>,
    fixed: Res<Time<Fixed>>,
    paints: Res<SparkPaints>,
    mut models: Query<(&Model, &mut Transform)>,
    mut flames: Query<(&Flame, &mut Visibility), Without<Spark>>,
    mut sparks: Query<(
        &Spark,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let race = driving.race();
    for (id, kart, body) in driving.between(fixed.overstep_fraction()) {
        let up = race.track().at(kart.progress().distance).up();
        for (_, mut at) in models.iter_mut().filter(|(model, _)| model.0 == id) {
            *at = Transform::from_translation(body.position)
                .looking_to(body.facing().reject_from(up), up);
        }
        let shown = |yes| {
            if yes {
                Visibility::Inherited
            } else {
                Visibility::Hidden
            }
        };
        for (_, mut flame) in flames.iter_mut().filter(|(flame, _)| flame.0 == id) {
            flame.set_if_neq(shown(kart.is_boosted(race.tick())));
        }
        for (_, mut spark, mut paint) in sparks.iter_mut().filter(|(spark, ..)| spark.0 == id) {
            let Motion::Drifting { charge, .. } = kart.motion() else {
                spark.set_if_neq(Visibility::Hidden);
                continue;
            };
            spark.set_if_neq(Visibility::Inherited);
            paint.set_if_neq(MeshMaterial3d(match charge.boost(race.tuning()) {
                None => paints.none.clone(),
                Some(Boost::Small) => paints.small.clone(),
                Some(Boost::Large) => paints.large.clone(),
            }));
        }
    }
}

/// Tells the shadows where [`move_karts`] put the karts.
pub(crate) fn move_shadows(
    shadows: Res<Shadows>,
    karts: Query<&Transform, With<Model>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    shadows.place(karts.iter(), &mut buffers);
}

/// Seen from its origin on the ground, facing -z.
fn kart(paint: Color) -> Mesh {
    let rubber = Color::srgb(0.12, 0.12, 0.14);
    let skin = Color::srgb(0.95, 0.78, 0.6);
    let part = |shape: Mesh, color, roughness, x, y, z| {
        painted(shape, color, roughness).translated_by(Vec3::new(x, y, z))
    };
    let wheel = Mesh::from(Cylinder::new(0.3, 0.26)).rotated_by(Quat::from_rotation_z(PI / 2.0));
    let wheels = [(-0.68, -0.7), (0.68, -0.7), (-0.68, 0.72), (0.68, 0.72)]
        .map(|(x, z)| part(wheel.clone(), rubber, 0.5, x, 0.3, z));
    join(
        [
            part(
                Cuboid::new(1.0, 0.28, 1.9).into(),
                paint,
                0.4,
                0.0,
                0.34,
                0.0,
            ),
            part(
                Cuboid::new(0.7, 0.2, 0.5).into(),
                paint,
                0.4,
                0.0,
                0.32,
                -1.1,
            ),
            part(
                Cuboid::new(0.7, 0.6, 0.18).into(),
                rubber,
                0.5,
                0.0,
                0.7,
                0.55,
            ),
            part(
                Capsule3d::new(0.26, 0.35).into(),
                paint,
                0.4,
                0.0,
                0.8,
                0.25,
            ),
            part(Sphere::new(0.32).into(), skin, 0.5, 0.0, 1.42, 0.22),
        ]
        .into_iter()
        .chain(wheels),
    )
}

/// Large toys on the floor, which give the eye something to measure speed against.
fn blocks(track: &Track) -> impl Iterator<Item = Mesh> {
    const GAP: f32 = 24.0;
    const PAINTS: [Color; 4] = [
        Color::srgb(0.8, 0.55, 0.45),
        Color::srgb(0.5, 0.65, 0.75),
        Color::srgb(0.85, 0.75, 0.5),
        Color::srgb(0.55, 0.7, 0.55),
    ];
    (0..(track.length() / GAP) as usize).filter_map(|i| {
        let road = track.at(i as f32 * GAP);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let half = 2.0 + (i * 7 % 5) as f32 * 0.6;
        let height = 9.0 + (i * 5 % 7) as f32 * 1.6;
        let at = road.across(side * (road.half_width + VERGE + 4.0 + half));
        let room = track
            .samples()
            .iter()
            .chain(track.forks().flatten())
            .all(|s| s.position.xz().distance(at.xz()) > s.half_width + VERGE + half * 1.5);
        room.then(|| {
            let block = Cuboid::new(2.0 * half, height, 2.0 * half);
            painted(block.into(), PAINTS[i % PAINTS.len()], 0.5).transformed_by(
                Transform::from_xyz(at.x, FLOOR + height / 2.0, at.z)
                    .with_rotation(Quat::from_rotation_y(i as f32)),
            )
        })
    })
}

/// The colour of a vertex as [`Toy`] reads it.
fn vertex_color(color: Color, roughness: f32) -> [f32; 4] {
    color.to_linear().with_alpha(roughness).to_f32_array()
}

fn painted(mut mesh: Mesh, color: Color, roughness: f32) -> Mesh {
    let colors = vec![vertex_color(color, roughness); mesh.count_vertices()];
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    // The quads have none, and joined meshes must agree.
    mesh.remove_attribute(Mesh::ATTRIBUTE_UV_0);
    mesh
}

fn join(parts: impl IntoIterator<Item = Mesh>) -> Mesh {
    let joined = parts.into_iter().reduce(|mut whole, part| {
        if let Err(error) = whole.merge(&part) {
            error!("a part of the scenery is missing: {error}");
        }
        whole
    });
    joined.unwrap_or_else(|| Quads::default().mesh())
}

/// Flat quads, each with its own colour.
#[derive(Default)]
struct Quads {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    colors: Vec<[f32; 4]>,
}

impl Quads {
    /// Corners go around the quad.
    fn add(&mut self, corners: [Vec3; 4], normals: [Vec3; 4], color: Color) {
        self.positions.extend(corners);
        self.normals.extend(normals);
        self.colors.extend([vertex_color(color, 0.9); 4]);
    }

    fn mesh(self) -> Mesh {
        let quads = self.positions.len() as u32 / 4;
        let indices = (0..quads).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|corner| q * 4 + corner));
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_indices(Indices::U32(indices.collect()))
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
    }
}

fn grey(level: f32) -> Color {
    Color::srgb(level, level, level * 1.04)
}

/// How far below its true place each surface is drawn. Where roads meet, they are at the same height,
/// and the lap must cover the forks.
#[derive(Clone, Copy)]
struct Depths {
    tarmac: f32,
    edge: f32,
}

const LAP: Depths = Depths {
    tarmac: 0.0,
    edge: 0.08,
};
const FORK: Depths = Depths {
    tarmac: 0.04,
    edge: 0.12,
};

/// How much lower the edge of a road is drawn under the tarmac of another one. Banked roads that meet
/// differ by a few centimetres.
const SUNK: f32 = 0.3;

/// Whether a point is on the tarmac of a road, and not on a bridge above it or below.
fn is_on_tarmac(road: &[track::Sample], at: Vec3) -> bool {
    road.iter().any(|s| {
        let from = at - s.position;
        from.dot(s.forward).abs() < 0.5
            && from.dot(s.right).abs() < s.half_width - KERB
            && from.dot(s.up()).abs() < 1.0
    })
}

fn road(track: &Track) -> Mesh {
    let mut quads = Quads::default();
    let lap = track.samples();
    let on_fork = |at| track.forks().any(|fork| is_on_tarmac(fork, at));
    let on_lap = |at| is_on_tarmac(lap, at);
    for (i, ends) in lap.iter().zip(lap.iter().cycle().skip(1)).enumerate() {
        pave(&mut quads, i, ends, LAP, on_fork, i < 4);
    }
    for fork in track.forks() {
        for (i, ends) in fork.iter().zip(&fork[1..]).enumerate() {
            pave(&mut quads, i, ends, FORK, on_lap, false);
        }
    }
    quads.mesh()
}

/// Draws a road from one sample to the next.
fn pave(
    quads: &mut Quads,
    i: usize,
    (from, to): (&track::Sample, &track::Sample),
    depths: Depths,
    is_covered: impl Fn(Vec3) -> bool,
    is_start_line: bool,
) {
    let band = |every: usize| i / every % 2 == 0;
    let sunk = |at| if is_covered(at) { SUNK } else { 0.0 };
    let level = |_| 0.0;
    let mut strip =
        |start: [f32; 2], end: [f32; 2], drop: [f32; 2], color, lower: &dyn Fn(Vec3) -> f32| {
            let point = |s: &track::Sample, [share, extra]: [f32; 2], drop: f32| {
                let at = s.across(share * s.half_width + extra);
                at - s.up() * (drop + lower(at))
            };
            quads.add(
                [
                    point(from, start, drop[0]),
                    point(from, end, drop[1]),
                    point(to, end, drop[1]),
                    point(to, start, drop[0]),
                ],
                [from.up(), from.up(), to.up(), to.up()],
                color,
            );
        };

    let grass = if band(12) {
        Color::srgb(0.52, 0.62, 0.5)
    } else {
        Color::srgb(0.48, 0.58, 0.46)
    };
    let kerb = if band(4) {
        Color::srgb(0.92, 0.9, 0.86)
    } else {
        Color::srgb(0.85, 0.5, 0.4)
    };
    for side in [-1.0, 1.0] {
        let (outer, edge, inner) = ([side, side * VERGE], [side, 0.0], [side, -side * KERB]);
        strip(outer, outer, [depths.edge, SLAB], grey(0.35), &sunk);
        // From left to right, or the light would come from below.
        if side < 0.0 {
            strip(outer, edge, [depths.edge; 2], grass, &sunk);
            strip(edge, inner, [depths.edge, depths.tarmac], kerb, &sunk);
        } else {
            strip(inner, edge, [depths.tarmac, depths.edge], kerb, &sunk);
            strip(edge, outer, [depths.edge; 2], grass, &sunk);
        }
    }
    for lane in 0..LANES {
        let at = |edge: usize| {
            let share = 2.0 * edge as f32 / LANES as f32 - 1.0;
            [share, -share * KERB]
        };
        let color = match i {
            _ if is_start_line => grey(if (i / 2 + lane) % 2 == 0 { 0.95 } else { 0.12 }),
            _ if band(10) => grey(0.5),
            _ => grey(0.47),
        };
        strip(at(lane), at(lane + 1), [depths.tarmac; 2], color, &level);
    }
}

fn floor(track: &Track) -> Mesh {
    const TILE: f32 = 12.0;
    const MARGIN: f32 = 130.0;
    let corner = |pick: fn(f32, f32) -> f32, start: f32, margin: f32| {
        let fold = |axis: fn(&track::Sample) -> f32| {
            track.samples().iter().map(axis).fold(start, pick) + margin
        };
        IVec2::new(
            (fold(|s| s.position.x) / TILE) as i32,
            (fold(|s| s.position.z) / TILE) as i32,
        )
    };
    let low = corner(f32::min, f32::INFINITY, -MARGIN);
    let high = corner(f32::max, f32::NEG_INFINITY, MARGIN);
    let mut quads = Quads::default();
    for x in low.x..high.x {
        for z in low.y..high.y {
            let at =
                |dx: i32, dz: i32| Vec3::new((x + dx) as f32 * TILE, FLOOR, (z + dz) as f32 * TILE);
            let color = if (x + z) % 2 == 0 {
                Color::srgb(0.72, 0.66, 0.6)
            } else {
                Color::srgb(0.66, 0.6, 0.55)
            };
            quads.add(
                [at(0, 0), at(0, 1), at(1, 1), at(1, 0)],
                [Vec3::Y; 4],
                color,
            );
        }
    }
    quads.mesh()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    use crate::sunlight::{KART_REACH, positions};

    #[test]
    fn a_whole_kart_fits_in_its_shadow_map() {
        let kart = kart(PLAYERS[0]);
        let furthest = positions(&kart)
            .iter()
            .map(|at| Vec3::from_array(*at).length())
            .fold(0.0, f32::max);
        // Room for the filter around the shadow.
        assert!((1.0..KART_REACH * 0.96).contains(&furthest), "{furthest}");
    }

    #[test]
    fn no_edge_crosses_the_tarmac_of_another_road() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let fork = track.forks().next().unwrap();
        let mesh = road(&track);
        let above = |at: Vec3| {
            fork.iter()
                .filter(|s| {
                    let from = at - s.position;
                    from.dot(s.forward).abs() < 0.3
                        && from.dot(s.right).abs() < s.half_width - 2.0 * KERB
                })
                .map(|s| (at - s.position).dot(s.up()))
                .find(|height| height.abs() < 1.0)
        };
        let Some(VertexAttributeValues::Float32x4(colors)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("no colours");
        };
        let is_grey = |[r, g, ..]: [f32; 4]| (r - g).abs() < 0.001;
        let edges: Vec<_> = positions(&mesh)
            .iter()
            .zip(colors)
            .filter(|(_, color)| !is_grey(**color))
            .filter_map(|(at, _)| above(Vec3::from_array(*at)))
            .collect();
        assert!(!edges.is_empty());
        assert!(
            edges.iter().all(|height| *height < -FORK.tarmac - 0.1),
            "{edges:?}"
        );
    }

    #[test]
    fn joined_shapes_keep_every_vertex() {
        let vertices = |mesh: &Mesh| mesh.count_vertices();
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let parts: Vec<_> = blocks(&track).chain([road(&track)]).collect();
        let expected: usize = parts.iter().map(vertices).sum();
        let whole = join(parts);
        assert_eq!(positions(&whole).len(), expected);
        assert_eq!(
            whole.attribute(Mesh::ATTRIBUTE_COLOR).map(|c| c.len()),
            Some(expected)
        );
    }
}
