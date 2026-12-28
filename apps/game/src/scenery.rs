//! The track and its karts, built from plain shapes until the models replace them.

use std::collections::VecDeque;
use std::f32::consts::PI;
use std::iter;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use sim::{Boost, Motion};
use sound::Space;
use track::{Spot, Track, VERGE, Way};

use crate::ambience::{Ambience, Lamp, Surroundings};
use crate::chart::{Chart, Map};
use crate::dress::{BULB, Coat, Dress, HEADLIGHT, dress};
use crate::headlights::{Dimmer, reach};
use crate::matter::{Grains, Matter};
use crate::on_screen::{OnScreen, Seen};
use crate::paint::PLAYERS;
use crate::settings::{Look, Settings};
use crate::sunlight::{Casts, Shadows, Toy};
use shapes::{Block, FLOOR, Kind, SLAB, blocks, solids};
use showroom::Showpiece;

pub(crate) mod showroom;

const KERB: f32 = 0.5;
/// How wide the lines painted on the road are.
const LINE: f32 = 0.3;
/// Between two corners of a large surface, for the light worked out at each.
const PATCH: f32 = 2.0;
/// Between two samples of a road.
const SPACING: f32 = 0.5;
/// Squares across the start line.
const CHEQUERS: usize = 8;

/// What reaches the karts, at each sample of each road.
#[derive(Resource)]
pub(crate) struct Places {
    lap: Vec<Ambience>,
    forks: Vec<Vec<(Vec3, Ambience)>>,
}

impl Places {
    fn new(track: &Track, around: &Surroundings) -> Self {
        // As high as a driver, where the ground hides nothing.
        let at = |s: &track::Sample| around.at(s.position + s.up(), s.up());
        Self {
            lap: track.samples().iter().map(at).collect(),
            forks: track
                .forks()
                .map(|fork| fork.iter().map(|s| (s.position, at(s))).collect())
                .collect(),
        }
    }

    fn of(&self, spot: Spot, length: f32, position: Vec3) -> Ambience {
        let known = match spot.way {
            Way::Lap => {
                let share = spot.distance.rem_euclid(length) / length;
                let at = (share * self.lap.len() as f32) as usize;
                self.lap
                    .get(at.min(self.lap.len().saturating_sub(1)))
                    .copied()
            }
            Way::Fork(fork) => self.forks.get(usize::from(fork)).and_then(|samples| {
                let away = |at: Vec3| at.distance_squared(position);
                let closest = samples
                    .iter()
                    .min_by(|a, b| away(a.0).total_cmp(&away(b.0)));
                closest.map(|(_, ambience)| *ambience)
            }),
        };
        known.unwrap_or(Ambience::OPEN)
    }
}

#[derive(Component)]
pub(crate) struct Model(usize);

/// Shown while the kart is boosted.
#[derive(Component)]
pub(crate) struct Flame(usize);

/// Shown during a drift, in the colour of its charge.
#[derive(Component)]
pub(crate) struct Spark(usize);

#[derive(Resource)]
pub(crate) struct SparkPaints {
    none: Handle<StandardMaterial>,
    small: Handle<StandardMaterial>,
    large: Handle<StandardMaterial>,
}

/// Where everything that is built goes.
#[derive(SystemParam)]
pub(crate) struct Stock<'w> {
    pub(crate) grains: ResMut<'w, Grains>,
    pub(crate) meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    toys: ResMut<'w, Assets<Toy>>,
    images: ResMut<'w, Assets<Image>>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
}

/// Everything a race is drawn from that can be worked out beside the game.
pub(crate) struct Plan {
    distance: Color,
    casts: Casts,
    ground: Mesh,
    bulbs: Option<Mesh>,
    pad: Mesh,
    pads: Vec<Transform>,
    /// One for each place of the grid.
    karts: Vec<Mesh>,
    showpiece: Showpiece,
    places: Places,
    chart: Chart,
    map: Image,
}

impl Plan {
    pub(crate) async fn new(track: Track, look: Look) -> Self {
        let track = &track;
        let dress = dress(look);
        let (bulbs, ceiling) = match look {
            Look::Night => (bulbs(track), ceiling(track)),
            Look::Workshop | Look::Flat => default(),
        };
        let lamps = bulbs.iter().map(|at| Lamp {
            at: *at,
            power: BULB_POWER,
        });
        let around = Surroundings::new(Space::new(solids(track)), lamps.chain(ceiling));
        let around = Arc::new(around);

        // The blocks come first because they hide the road.
        let mut casters = join(
            blocks(track)
                .map(|block| solid(&block, &dress))
                .chain([road(track, &dress)]),
        );
        let mut ground = floor(track, &dress);
        if look != Look::Flat {
            around.soak(&mut casters).await;
            around.soak(&mut ground).await;
        }
        let pads = track.boost_pads().iter().filter_map(|at| {
            // Any pad is close to one sample.
            let road = track.samples().iter().min_by(|a, b| {
                let gap = |s: &track::Sample| s.position.distance_squared(*at);
                gap(a).total_cmp(&gap(b))
            })?;
            Some(Transform::from_translation(*at).looking_to(road.forward, road.up()))
        });
        let chart = Chart::of(track);
        Self {
            chart,
            map: chart.draw(track),
            distance: dress.distance,
            casts: Casts::new(
                look,
                dress.light,
                [casters, kart(PLAYERS[0], 0, look, Nose::Closed)],
            ),
            ground,
            bulbs: (!bulbs.is_empty()).then(|| string(&bulbs)),
            pad: coated(Cuboid::new(2.4, 0.06, 2.8).into(), dress.boost),
            pads: pads.collect(),
            karts: PLAYERS
                .iter()
                .enumerate()
                .map(|(number, paint)| kart(*paint, number, look, Nose::Closed))
                .collect(),
            showpiece: Showpiece::new(look),
            places: Places::new(track, &around),
        }
    }

    /// Puts everything in the world, hidden, below the entity it returns. The shapes are still to
    /// be delivered to the graphics card.
    pub(crate) fn raise(self, commands: &mut Commands, stock: &mut Stock) -> (Entity, Shapes) {
        let Stock {
            grains,
            meshes,
            materials,
            toys,
            images,
            buffers,
        } = stock;
        commands.insert_resource(ClearColor(self.distance));
        commands.insert_resource(self.places);
        commands.insert_resource(Map {
            chart: self.chart,
            picture: images.add(self.map),
        });
        let mut shapes = Shapes::default();
        let mut keep = |mesh| {
            let handle = meshes.reserve_handle();
            shapes.0.push_back((handle.clone(), mesh));
            handle
        };
        let shadows = Shadows::new(self.casts, grains.get(), &mut keep, images, buffers);
        let toy = MeshMaterial3d(toys.add(shadows.toy()));
        let set = commands
            .spawn((Transform::default(), Visibility::Hidden))
            .id();
        let within = ChildOf(set);
        commands.spawn((within.clone(), shadows.scenery(toys)));
        commands.insert_resource(shadows);
        for mesh in iter::once(self.ground).chain(self.bulbs) {
            commands.spawn((within.clone(), Mesh3d(keep(mesh)), toy.clone()));
        }
        let pad = Mesh3d(keep(self.pad));
        for at in self.pads {
            commands.spawn((within.clone(), pad.clone(), toy.clone(), at));
        }

        let mut glow = |color| {
            materials.add(StandardMaterial {
                base_color: color,
                unlit: true,
                ..default()
            })
        };
        let sparks = SparkPaints {
            none: glow(Color::srgb(0.95, 0.95, 0.95)),
            small: glow(Color::srgb(0.2, 0.85, 1.0)),
            large: glow(Color::srgb(1.0, 0.45, 0.1)),
        };
        let flame_paint = glow(Color::srgb(1.0, 0.6, 0.1));
        let flame = keep(Cone::new(0.17, 0.9).into());
        let spark = keep(Sphere::new(0.13).into());
        for (index, shape) in self.karts.into_iter().enumerate() {
            commands
                .spawn((
                    within.clone(),
                    Model(index),
                    Visibility::default(),
                    Mesh3d(keep(shape)),
                    toy.clone(),
                ))
                .with_children(|kart| {
                    for x in [-0.3, 0.3] {
                        kart.spawn((
                            Flame(index),
                            Mesh3d(flame.clone()),
                            MeshMaterial3d(flame_paint.clone()),
                            Transform::from_xyz(x, 0.4, 1.35)
                                .with_rotation(Quat::from_rotation_x(PI / 2.0)),
                        ));
                    }
                    for x in [-0.72, 0.72] {
                        kart.spawn((
                            Spark(index),
                            Mesh3d(spark.clone()),
                            MeshMaterial3d(sparks.none.clone()),
                            Transform::from_xyz(x, 0.14, 1.12),
                        ));
                    }
                });
        }
        commands.insert_resource(sparks);
        let glow = materials.add(showroom::glow());
        self.showpiece.raise(commands, set, &toy, glow, keep);
        (set, shapes)
    }
}

/// The shapes of a set on their way to the graphics card.
#[derive(Default)]
pub(crate) struct Shapes(VecDeque<(Handle<Mesh>, Mesh)>);

impl Shapes {
    /// Bevy sends together all those of a frame, which would make it a long one.
    pub(crate) fn deliver_some(&mut self, meshes: &mut Assets<Mesh>) {
        /// In vertices. A larger shape goes alone.
        const SHARE: usize = 50_000;
        let mut sent = 0;
        while sent < SHARE
            && let Some((handle, mut mesh)) = self.0.pop_front()
        {
            sent += mesh.count_vertices();
            // Moved there, not copied.
            mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
            if let Err(e) = meshes.insert(&handle, mesh) {
                error!("a shape is missing: {e}");
            }
        }
    }

    pub(crate) fn are_delivered(&self) -> bool {
        self.0.is_empty()
    }
}

fn shown_if(yes: bool) -> Visibility {
    if yes {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

/// Every place of the grid has a kart, and those that do not race are hidden.
pub(crate) fn seat_karts(on_screen: OnScreen, mut models: Query<(&Model, &mut Visibility)>) {
    let Some(seen) = on_screen.seen() else { return };
    let karts = seen.race().grid().get();
    // Another one, whose nose opens, is in the place of the first kart.
    let first = usize::from(matches!(seen, Seen::Showroom(_)));
    for (model, mut shown) in &mut models {
        shown.set_if_neq(shown_if((first..karts).contains(&model.0)));
    }
}

pub(crate) fn move_karts(
    on_screen: OnScreen,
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
    let Some(seen) = on_screen.seen() else { return };
    let race = seen.race();
    for (id, kart, body) in seen.between(fixed.overstep_fraction()) {
        let up = race.track().at(kart.progress().distance).up();
        for (_, mut at) in models.iter_mut().filter(|(model, _)| model.0 == id.index()) {
            *at = Transform::from_translation(body.position)
                .looking_to(body.facing().reject_from(up), up);
        }
        for (_, mut flame) in flames.iter_mut().filter(|(flame, _)| flame.0 == id.index()) {
            flame.set_if_neq(shown_if(kart.is_boosted(race.tick())));
        }
        for (_, mut spark, mut paint) in sparks
            .iter_mut()
            .filter(|(spark, ..)| spark.0 == id.index())
        {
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
    (on_screen, places): (OnScreen, Res<Places>),
    (settings, dimmer): (Res<Settings>, Res<Dimmer>),
    models: Query<(&Model, &Transform)>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let race = seen.race();
    let length = race.track().length();
    let karts = race.karts().filter_map(|(id, kart)| {
        let (_, at) = models.iter().find(|(model, _)| model.0 == id.index())?;
        Some((
            at,
            places.of(kart.progress().spot(), length, at.translation),
        ))
    });
    shadows.place(karts, reach(&settings, &dimmer), &mut buffers);
}

const RUBBER: Color = Color::srgb(0.15, 0.14, 0.17);
const BRASS: Color = Color::srgb(0.95, 0.71, 0.2);
const GLOW: Color = Color::srgb(1.0, 0.86, 0.5);

#[derive(Clone, Copy)]
enum Nose {
    Closed,
    /// Without its bonnet, and with light at the bottom.
    Open,
}

impl Nose {
    fn parts(self, paint: Color) -> Vec<Mesh> {
        let part =
            |size: Vec3, coat, at| coated(Cuboid::from_size(size).into(), coat).translated_by(at);
        let lacquer = (paint, Matter::Lacquer);
        match self {
            Self::Closed => vec![part(vec3(0.7, 0.2, 0.5), lacquer, vec3(0.0, 0.32, -1.1))],
            Self::Open => vec![
                part(vec3(0.7, 0.06, 0.5), lacquer, vec3(0.0, 0.25, -1.1)),
                part(
                    vec3(0.6, 0.02, 0.42),
                    (GLOW, Matter::Bulb),
                    vec3(0.0, 0.29, -1.09),
                ),
                part(vec3(0.05, 0.17, 0.5), lacquer, vec3(-0.325, 0.285, -1.1)),
                part(vec3(0.05, 0.17, 0.5), lacquer, vec3(0.325, 0.285, -1.1)),
                part(vec3(0.7, 0.17, 0.05), lacquer, vec3(0.0, 0.285, -1.325)),
            ],
        }
    }
}

/// Seen from its origin on the ground, facing -z.
fn kart(paint: Color, number: usize, look: Look, nose: Nose) -> Mesh {
    const SKIN: Color = Color::srgb(0.93, 0.75, 0.56);
    let part = |shape: Mesh, coat, x, y, z| coated(shape, coat).translated_by(Vec3::new(x, y, z));
    let lacquer = (paint, Matter::Lacquer);
    let wheel = Mesh::from(Cylinder::new(0.3, 0.26)).rotated_by(Quat::from_rotation_z(PI / 2.0));
    let hub = Mesh::from(Cylinder::new(0.14, 0.3)).rotated_by(Quat::from_rotation_z(PI / 2.0));
    let wheels = [(-0.68, -0.7), (0.68, -0.7), (-0.68, 0.72), (0.68, 0.72)]
        .into_iter()
        .flat_map(|(x, z)| {
            [
                part(wheel.clone(), (RUBBER, Matter::Rubber), x, 0.3, z),
                part(hub.clone(), (BRASS, Matter::Metal), x, 0.3, z),
            ]
        });
    let lamp = match look {
        Look::Night => (HEADLIGHT, Matter::Bulb),
        Look::Workshop | Look::Flat => (Color::srgb(1.0, 0.95, 0.84), Matter::Ceramic),
    };
    let lamps = [-0.24, 0.24].map(|x| {
        let glass = Cylinder::new(0.09, 0.06);
        let glass = Mesh::from(glass).rotated_by(Quat::from_rotation_x(PI / 2.0));
        part(glass, lamp, x, 0.36, -1.36)
    });
    let whole = join(
        [
            part(Cuboid::new(1.0, 0.28, 1.9).into(), lacquer, 0.0, 0.34, 0.0),
            part(
                Cuboid::new(0.7, 0.6, 0.18).into(),
                (RUBBER, Matter::Plastic),
                0.0,
                0.7,
                0.55,
            ),
            part(Capsule3d::new(0.26, 0.35).into(), lacquer, 0.0, 0.8, 0.25),
            part(
                Sphere::new(0.32).into(),
                (SKIN, Matter::Wood),
                0.0,
                1.42,
                0.22,
            ),
        ]
        .into_iter()
        .chain(nose.parts(paint))
        .chain(wheels)
        .chain(lamps),
    );
    carried(whole, number, 0.0)
}

/// Lights a shape as a part of a kart, with its origin at this height. It is darker near the ground.
fn carried(shape: Mesh, number: usize, height: f32) -> Mesh {
    // The number tells the shader where to read the rest.
    let lights: Vec<_> = crate::sunlight::positions(&shape)
        .iter()
        .map(|[_, y, _]| {
            let up = ((height + y) / 0.7).min(1.0);
            [0.55 + 0.45 * up, -1.0 - number as f32]
        })
        .collect();
    shape.with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, lights)
}

/// A block, cut in patches small enough for the light worked out at their corners.
fn solid(block: &Block, dress: &Dress) -> Mesh {
    let solid = &block.solid;
    let coat = match block.kind {
        Kind::Toy(n) => dress.toys[n % dress.toys.len()],
        Kind::Tunnel => dress.tunnel,
        Kind::Wall => dress.wall,
    };
    let mut quads = Quads::default();
    for axis in 0..3 {
        for side in [-1.0, 1.0] {
            let normal = Vec3::AXES[axis] * side;
            let (right, up) = (
                Vec3::AXES[(axis + 1) % 3] * side,
                Vec3::AXES[(axis + 2) % 3],
            );
            // The fibres of a material go up.
            let (right, up) = if right.y == 0.0 {
                (right, up)
            } else {
                (up, right)
            };
            let half = Vec2::new(right.abs().dot(solid.half), up.abs().dot(solid.half));
            let steps = (2.0 * half / PATCH).ceil().max(Vec2::ONE);
            let point = |x: f32, y: f32| {
                let across = Vec2::new(x, y) / steps * 2.0 * half - half;
                let at = normal * solid.half + right * across.x + up * across.y;
                (solid.centre + solid.turn * at, across)
            };
            for x in 0..steps.x as usize {
                for y in 0..steps.y as usize {
                    let (x, y) = (x as f32, y as f32);
                    let mut corners = [(x, y), (x + 1.0, y), (x + 1.0, y + 1.0), (x, y + 1.0)]
                        .map(|(x, y)| point(x, y));
                    if right.cross(up).dot(normal) < 0.0 {
                        corners.reverse();
                    }
                    let normals = [solid.turn * normal; 4];
                    quads.add(corners.map(|c| c.0), normals, corners.map(|c| c.1), coat);
                }
            }
        }
    }
    quads.mesh()
}

/// The colour of a vertex as [`Toy`] reads it.
fn vertex_color((color, matter): Coat) -> [f32; 4] {
    color
        .to_linear()
        .with_alpha(f32::from(matter as u8))
        .to_f32_array()
}

/// Gives a shape its colour and its material, which each triangle meets from its own side.
fn coated(shape: Mesh, coat: Coat) -> Mesh {
    let mut mesh = shape.with_duplicated_vertices();
    let count = mesh.count_vertices();
    mesh.insert_indices(Indices::U32((0..count as u32).collect()));
    let positions = crate::sunlight::positions(&mesh).to_vec();
    let uvs: Vec<_> = positions
        .chunks(3)
        .flat_map(|corners| {
            let corners = corners
                .iter()
                .map(|at| Vec3::from_array(*at))
                .collect::<Vec<_>>();
            let face = match corners[..] {
                [a, b, c] => (b - a).cross(c - a).abs(),
                _ => Vec3::Y,
            };
            corners.into_iter().map(move |at| {
                let on = match face.max_position() {
                    0 => at.zy(),
                    1 => at.xz(),
                    _ => at.xy(),
                };
                (on / coat.1.metres()).to_array()
            })
        })
        .collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![vertex_color(coat); count]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, vec![[1.0_f32, 0.0]; count]);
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

/// Flat quads, each with its own colour and material.
#[derive(Default)]
struct Quads {
    positions: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    colors: Vec<[f32; 4]>,
}

impl Quads {
    /// Corners go around the quad. `on` tells where they are on the surface, in metres.
    fn add(&mut self, corners: [Vec3; 4], normals: [Vec3; 4], on: [Vec2; 4], coat: Coat) {
        self.positions.extend(corners);
        self.normals.extend(normals);
        self.uvs.extend(on.map(|at| at / coat.1.metres()));
        self.colors.extend([vertex_color(coat); 4]);
    }

    fn mesh(self) -> Mesh {
        let quads = self.positions.len() as u32 / 4;
        let indices = (0..quads).flat_map(|q| [0, 1, 2, 0, 2, 3].map(|corner| q * 4 + corner));
        let open = vec![[1.0_f32, 0.0]; self.positions.len()];
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_indices(Indices::U32(indices.collect()))
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uvs)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, open)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
    }
}

/// What each bulb of the string gives.
const BULB_POWER: f32 = 1.6;

/// Bulbs on both sides of every road, just outside.
fn bulbs(track: &Track) -> Vec<Vec3> {
    /// Samples between two bulbs.
    const GAP: usize = 9;
    let on_a_road = |at: Vec3| {
        let roads = track.forks().chain([track.samples()]);
        roads.flatten().any(|s| {
            let from = at - s.position;
            from.dot(s.forward).abs() < 0.5
                && from.dot(s.right).abs() < s.half_width + VERGE - 0.1
                && from.dot(s.up()).abs() < 2.0
        })
    };
    let sides = track.forks().chain([track.samples()]).flat_map(|road| {
        road.iter().step_by(GAP).enumerate().flat_map(|(n, s)| {
            let up = 0.45 + 0.12 * (n as f32 * 1.7).sin();
            [-1.0, 1.0].map(|side| s.across(side * (s.half_width + VERGE - 0.05)) + s.up() * up)
        })
    });
    sides.filter(|at| !on_a_road(*at)).collect()
}

/// Lamps of the house, high above some parts of the lap.
fn ceiling(track: &Track) -> Vec<Lamp> {
    const GAP: f32 = 75.0;
    const HEIGHT: f32 = 11.0;
    let count = (track.length() / GAP) as usize;
    let over = |n: usize| {
        let road = track.at((n as f32 + 0.5) * GAP);
        Lamp {
            at: road.position + Vec3::Y * HEIGHT,
            power: 60.0,
        }
    };
    (0..count).map(over).collect()
}

/// One mesh for every bulb, as small as they are seen.
fn string(bulbs: &[Vec3]) -> Mesh {
    let bulb = Sphere::new(0.15).mesh().uv(8, 6);
    let bulb = coated(bulb, (BULB, Matter::Bulb));
    join(bulbs.iter().map(|at| bulb.clone().translated_by(*at)))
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

fn road(track: &Track, dress: &Dress) -> Mesh {
    let mut quads = Quads::default();
    let lap = track.samples();
    let on_fork = |at| track.forks().any(|fork| is_on_tarmac(fork, at));
    let on_lap = |at| is_on_tarmac(lap, at);
    for (i, ends) in lap.iter().zip(lap.iter().cycle().skip(1)).enumerate() {
        pave((&mut quads, dress), i, ends, LAP, on_fork, i < 4);
    }
    for fork in track.forks() {
        for (i, ends) in fork.iter().zip(&fork[1..]).enumerate() {
            pave((&mut quads, dress), i, ends, FORK, on_lap, false);
        }
    }
    quads.mesh()
}

/// Draws a road from one sample to the next.
fn pave(
    (quads, dress): (&mut Quads, &Dress),
    i: usize,
    (from, to): (&track::Sample, &track::Sample),
    depths: Depths,
    is_covered: impl Fn(Vec3) -> bool,
    is_start_line: bool,
) {
    let band = |every: usize| i / every % 2 == 0;
    let sunk = |at| if is_covered(at) { SUNK } else { 0.0 };
    let level = |_| 0.0;
    let along = |s: &track::Sample| {
        if std::ptr::eq(s, from) {
            i as f32
        } else {
            i as f32 + 1.0
        }
    };
    let mut strip =
        |start: [f32; 2], end: [f32; 2], drop: [f32; 2], coat, lower: &dyn Fn(Vec3) -> f32| {
            let corner = |s: &track::Sample, [share, extra]: [f32; 2], drop: f32| {
                let across = share * s.half_width + extra;
                let at = s.across(across);
                let on = Vec2::new(across + drop, along(s) * SPACING);
                (at - s.up() * (drop + lower(at)), on)
            };
            let corners = [
                corner(from, start, drop[0]),
                corner(from, end, drop[1]),
                corner(to, end, drop[1]),
                corner(to, start, drop[0]),
            ];
            quads.add(
                corners.map(|c| c.0),
                [from.up(), from.up(), to.up(), to.up()],
                corners.map(|c| c.1),
                coat,
            );
        };

    let verge = dress.verge[usize::from(band(12))];
    let kerb = dress.kerbs[usize::from(band(4))];
    for side in [-1.0, 1.0] {
        let (outer, edge, inner) = ([side, side * VERGE], [side, 0.0], [side, -side * KERB]);
        // The light of the bulbs fades across the verge.
        let middle = [side, side * VERGE / 2.0];
        strip(outer, outer, [depths.edge, SLAB], dress.side, &sunk);
        // From left to right, or the light would come from below.
        if side < 0.0 {
            strip(outer, middle, [depths.edge; 2], verge, &sunk);
            strip(middle, edge, [depths.edge; 2], verge, &sunk);
            strip(edge, inner, [depths.edge, depths.tarmac], kerb, &sunk);
        } else {
            strip(inner, edge, [depths.tarmac, depths.edge], kerb, &sunk);
            strip(edge, middle, [depths.edge; 2], verge, &sunk);
            strip(middle, outer, [depths.edge; 2], verge, &sunk);
        }
    }
    let mut lane = |start, end, coat| strip(start, end, [depths.tarmac; 2], coat, &level);
    if is_start_line {
        for n in 0..CHEQUERS {
            let at = |edge: usize| {
                let share = 2.0 * edge as f32 / CHEQUERS as f32 - 1.0;
                [share, -share * KERB]
            };
            let coat = if (i / 2 + n) % 2 == 0 {
                dress.line
            } else {
                dress.road
            };
            lane(at(n), at(n + 1), coat);
        }
        return;
    }
    let dash = if i % 12 < 6 { dress.line } else { dress.road };
    let half = LINE / 2.0;
    let edges = [
        [-1.0, KERB],
        [-1.0, KERB + 0.2],
        [-1.0, KERB + 0.2 + LINE],
        [-0.45, 0.0],
        [0.0, -half],
        [0.0, half],
        [0.45, 0.0],
        [1.0, -KERB - 0.2 - LINE],
        [1.0, -KERB - 0.2],
        [1.0, -KERB],
    ];
    let coats = [
        dress.road, dress.line, dress.road, dress.road, dash, dress.road, dress.road, dress.line,
        dress.road,
    ];
    for (ends, coat) in edges.windows(2).zip(coats) {
        lane(ends[0], ends[1], coat);
    }
}

/// Planks as wide as a few karts, laid across the house.
fn floor(track: &Track, dress: &Dress) -> Mesh {
    const WIDE: f32 = 3.0;
    const LONG: f32 = 4.0;
    /// Pieces of a plank before the next one.
    const PIECES: i32 = 6;
    const MARGIN: f32 = 130.0;
    let corner = |pick: fn(f32, f32) -> f32, start: f32, margin: f32| {
        let fold = |axis: fn(&track::Sample) -> f32| {
            track.samples().iter().map(axis).fold(start, pick) + margin
        };
        IVec2::new(
            (fold(|s| s.position.x) / WIDE) as i32,
            (fold(|s| s.position.z) / LONG) as i32,
        )
    };
    let low = corner(f32::min, f32::INFINITY, -MARGIN);
    let high = corner(f32::max, f32::NEG_INFINITY, MARGIN);
    let mut quads = Quads::default();
    for x in low.x..high.x {
        for z in low.y..high.y {
            // The planks of two rows do not end side by side.
            let plank = (z + x * 4).div_euclid(PIECES);
            let coat = dress.planks[(x * 7 + plank * 5 + x * plank).rem_euclid(4) as usize];
            let corners = [(0, 0), (0, 1), (1, 1), (1, 0)]
                .map(|(dx, dz)| Vec2::new((x + dx) as f32 * WIDE, (z + dz) as f32 * LONG));
            // Each plank is cut from another part of the wood.
            let aside = Vec2::new((x * 13 + plank * 29) as f32 * 0.37, plank as f32 * 1.3);
            quads.add(
                corners.map(|at| Vec3::new(at.x, FLOOR, at.y)),
                [Vec3::Y; 4],
                corners.map(|at| at + aside),
                coat,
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
        let kart = kart(PLAYERS[0], 0, Look::Night, Nose::Closed);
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
        let dress = dress(Look::Workshop);
        let mesh = road(&track, &dress);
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
        let tarmac = [dress.road, dress.line].map(vertex_color);
        let edges: Vec<_> = positions(&mesh)
            .iter()
            .zip(colors)
            .filter(|(_, color)| !tarmac.contains(color))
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
        let dress = dress(Look::Workshop);
        let parts: Vec<_> = blocks(&track)
            .map(|block| solid(&block, &dress))
            .chain([road(&track, &dress)])
            .collect();
        let expected: usize = parts.iter().map(vertices).sum();
        let whole = join(parts);
        assert_eq!(positions(&whole).len(), expected);
        assert_eq!(
            whole.attribute(Mesh::ATTRIBUTE_COLOR).map(|c| c.len()),
            Some(expected)
        );
    }
}
