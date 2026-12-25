//! The grey track and its karts, built from plain shapes until the models replace them.

use std::f32::consts::PI;

use bevy::asset::RenderAssetUsages;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use sim::{Boost, KartId, Motion};
use track::{Track, VERGE};

use crate::Screen;
use crate::paint::PLAYERS;
use crate::race::Driving;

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
) {
    let track = driving.race().track();
    commands.insert_resource(ClearColor(Color::srgb(0.78, 0.86, 0.92)));
    commands.insert_resource(GlobalAmbientLight {
        color: Color::srgb(0.85, 0.9, 1.0),
        brightness: 380.0,
        ..default()
    });
    commands.spawn((
        DespawnOnExit(Screen::Race),
        DirectionalLight {
            illuminance: 5200.0,
            color: Color::srgb(1.0, 0.95, 0.86),
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 2,
            maximum_distance: 90.0,
            first_cascade_far_bound: 18.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(-14.0, 40.0, 18.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));

    let painted = materials.add(StandardMaterial {
        perceptual_roughness: 0.9,
        double_sided: true,
        cull_mode: None,
        ..default()
    });
    commands.spawn((
        DespawnOnExit(Screen::Race),
        Mesh3d(meshes.add(road(track))),
        MeshMaterial3d(painted.clone()),
    ));
    commands.spawn((
        DespawnOnExit(Screen::Race),
        Mesh3d(meshes.add(floor(track))),
        MeshMaterial3d(painted),
    ));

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
    build_blocks(&mut commands, track, &mut meshes, &mut materials);

    let sparks = SparkPaints {
        none: materials.add(glow(Color::srgb(0.95, 0.95, 0.95))),
        small: materials.add(glow(Color::srgb(0.2, 0.85, 1.0))),
        large: materials.add(glow(Color::srgb(1.0, 0.45, 0.1))),
    };
    let flame_paint = materials.add(glow(Color::srgb(1.0, 0.6, 0.1)));
    let rubber = materials.add(Color::srgb(0.12, 0.12, 0.14));
    let skin = materials.add(Color::srgb(0.95, 0.78, 0.6));
    let frame = meshes.add(Cuboid::new(1.0, 0.28, 1.9));
    let nose = meshes.add(Cuboid::new(0.7, 0.2, 0.5));
    let seat = meshes.add(Cuboid::new(0.7, 0.6, 0.18));
    let torso = meshes.add(Capsule3d::new(0.26, 0.35));
    let head = meshes.add(Sphere::new(0.32));
    let wheel = meshes.add(Cylinder::new(0.3, 0.26));
    let flame = meshes.add(Cone::new(0.17, 0.9));
    let spark = meshes.add(Sphere::new(0.13));

    for (id, _) in driving.race().karts() {
        let paint = materials.add(StandardMaterial {
            base_color: PLAYERS[id.index()],
            perceptual_roughness: 0.4,
            ..default()
        });
        commands
            .spawn((
                DespawnOnExit(Screen::Race),
                Model(id),
                Transform::default(),
                Visibility::default(),
            ))
            .with_children(|kart| {
                let mut part = |mesh: &Handle<Mesh>, paint: &Handle<StandardMaterial>, at| {
                    kart.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(paint.clone()), at));
                };
                part(&frame, &paint, Transform::from_xyz(0.0, 0.34, 0.0));
                part(&nose, &paint, Transform::from_xyz(0.0, 0.32, -1.1));
                part(&seat, &rubber, Transform::from_xyz(0.0, 0.7, 0.55));
                part(&torso, &paint, Transform::from_xyz(0.0, 0.8, 0.25));
                part(&head, &skin, Transform::from_xyz(0.0, 1.42, 0.22));
                let axle = Quat::from_rotation_z(PI / 2.0);
                for (x, z) in [(-0.68, -0.7), (0.68, -0.7), (-0.68, 0.72), (0.68, 0.72)] {
                    let at = Transform::from_xyz(x, 0.3, z).with_rotation(axle);
                    part(&wheel, &rubber, at);
                }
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

/// Large toys on the floor, which give the eye something to measure speed against.
fn build_blocks(
    commands: &mut Commands,
    track: &Track,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    const GAP: f32 = 24.0;
    let paints = [
        (0.8, 0.55, 0.45),
        (0.5, 0.65, 0.75),
        (0.85, 0.75, 0.5),
        (0.55, 0.7, 0.55),
    ]
    .map(|(r, g, b)| materials.add(Color::srgb(r, g, b)));
    for i in 0..(track.length() / GAP) as usize {
        let road = track.at(i as f32 * GAP);
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let half = 2.0 + (i * 7 % 5) as f32 * 0.6;
        let height = 9.0 + (i * 5 % 7) as f32 * 1.6;
        let at = road.across(side * (road.half_width + VERGE + 4.0 + half));
        let room = track
            .samples()
            .iter()
            .all(|s| s.position.xz().distance(at.xz()) > s.half_width + VERGE + half * 1.5);
        if room {
            commands.spawn((
                DespawnOnExit(Screen::Race),
                Mesh3d(meshes.add(Cuboid::new(2.0 * half, height, 2.0 * half))),
                MeshMaterial3d(paints[i % paints.len()].clone()),
                Transform::from_xyz(at.x, FLOOR + height / 2.0, at.z)
                    .with_rotation(Quat::from_rotation_y(i as f32)),
            ));
        }
    }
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
        self.colors.extend([color.to_linear().to_f32_array(); 4]);
    }

    fn mesh(self) -> Mesh {
        let quads = self.positions.len() as u32 / 4;
        let indices = (0..quads).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|corner| q * 4 + corner));
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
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

fn road(track: &Track) -> Mesh {
    let samples = track.samples();
    let mut quads = Quads::default();
    for (i, from) in samples.iter().enumerate() {
        let to = samples[(i + 1) % samples.len()];
        let band = |every: usize| i / every % 2 == 0;
        let mut strip = |start: [f32; 2], end: [f32; 2], drop: [f32; 2], color| {
            let point = |s: &track::Sample, [share, extra]: [f32; 2], drop: f32| {
                s.across(share * s.half_width + extra) - s.up() * drop
            };
            quads.add(
                [
                    point(from, start, drop[0]),
                    point(from, end, drop[1]),
                    point(&to, end, drop[1]),
                    point(&to, start, drop[0]),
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
            strip(outer, outer, [0.0, SLAB], grey(0.35));
            // From left to right, or the light would come from below.
            if side < 0.0 {
                strip(outer, edge, [0.0; 2], grass);
                strip(edge, inner, [0.0; 2], kerb);
            } else {
                strip(inner, edge, [0.0; 2], kerb);
                strip(edge, outer, [0.0; 2], grass);
            }
        }
        for lane in 0..LANES {
            let at = |edge: usize| {
                let share = 2.0 * edge as f32 / LANES as f32 - 1.0;
                [share, -share * KERB]
            };
            let color = match (i, lane) {
                (0..4, _) => grey(if (i / 2 + lane) % 2 == 0 { 0.95 } else { 0.12 }),
                _ if band(10) => grey(0.5),
                _ => grey(0.47),
            };
            strip(at(lane), at(lane + 1), [0.0; 2], color);
        }
    }
    quads.mesh()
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
