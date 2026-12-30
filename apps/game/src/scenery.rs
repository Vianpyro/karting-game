//! The track, built from plain shapes until the models replace them, and the karts on it.

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::iter;
use std::sync::Arc;

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use sim::{Driver, Entrant, Motion, Race, SPIN, TICKS_PER_SECOND, Tick, Vehicle};
use sound::{Solid, Space};
use track::{GRID_PLACES, Spot, Strip, Track, VERGE, Way};

use crate::ambience::{Ambience, Lamp, Surroundings};
use crate::chart::{Chart, Map};
use crate::clearance::Clearance;
use crate::dress::{BULB, Coat, Dress, dress};
use crate::headlights::{Dimmer, reach};
use crate::matter::{Grains, Matter};
use crate::on_screen::{OnScreen, Seen};
use crate::particles::{self, Particles};
use crate::settings::{Look, Rays, Settings};
use crate::sunlight::{self, Casts, KART_MIDDLE, Placed, Shadows, WHOLE};
use crate::tiles::tiles;
use crate::views::Chase;
use effects::Thrown;
use shapes::{FLOOR, SLAB, solids};
use showroom::Showpiece;
use speed::{Clock, Faces, Leaves};
use toys::{Toy, kart_of};
use wheels::{Built, Rolls};

mod decor;
pub(crate) mod effects;
mod interior;
pub(crate) mod items;
pub(crate) mod showroom;
pub(crate) mod speed;
mod toys;
pub(crate) mod turntable;
pub(crate) mod wheels;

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

/// Every place of the grid has each vehicle ready, in its colours.
// shortcut: a megabyte each on the graphics card, build only those that race past ten vehicles.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(crate) struct Model {
    place: usize,
    vehicle: Vehicle,
}

/// Every place has each driver ready too, who sits in any vehicle.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(crate) struct Rider {
    place: usize,
    driver: Driver,
}

impl Rider {
    fn all() -> impl Iterator<Item = Self> {
        let drivers = |place| {
            let all = Driver::ALL.iter().copied();
            all.map(move |driver| Self { place, driver })
        };
        (0..GRID_PLACES).flat_map(drivers)
    }

    fn shape(self, look: Look) -> Mesh {
        let entrant = Entrant {
            driver: self.driver,
            ..Entrant::of_place(self.place)
        };
        Toy::of(self.place, entrant, look).driver()
    }

    /// In the race, with what they drive there.
    fn vehicle_in(self, race: &Race) -> Option<Vehicle> {
        let entrant = race.entrants().entrants().get(self.place)?;
        (entrant.driver == self.driver).then_some(entrant.vehicle)
    }
}

/// The shapes that cast a shadow, in the order of [`silhouette`]. Colours change nothing to them.
fn silhouettes(look: Look) -> Vec<Mesh> {
    let vehicles = Vehicle::ALL.iter().copied();
    let entrants = vehicles.flat_map(|vehicle| {
        let drivers = Driver::ALL.iter().copied();
        drivers.map(move |driver| Entrant { vehicle, driver })
    });
    entrants
        .map(|entrant| Toy::of(0, entrant, look).whole())
        .collect()
}

/// Which of the shapes of [`Shadows`] is the one of this entrant.
pub(crate) fn silhouette(entrant: Entrant) -> usize {
    entrant.vehicle as usize * Driver::ALL.len() + entrant.driver as usize
}

impl Model {
    fn all() -> impl Iterator<Item = Self> {
        let vehicles = |place| {
            let all = Vehicle::ALL.iter();
            all.map(move |vehicle| Self {
                place,
                vehicle: *vehicle,
            })
        };
        (0..GRID_PLACES).flat_map(vehicles)
    }

    /// Those of a race, in the order of its places.
    fn of(race: &Race) -> impl Iterator<Item = Self> {
        let entrants = race.entrants().entrants().iter().enumerate();
        entrants.map(|(place, entrant)| Self {
            place,
            vehicle: entrant.vehicle,
        })
    }

    fn toy(self, look: Look) -> Toy {
        let entrant = Entrant {
            vehicle: self.vehicle,
            ..Entrant::of_place(self.place)
        };
        Toy::of(self.place, entrant, look)
    }

    fn is_in(self, race: &Race) -> bool {
        Self::of(race).any(|model| model == self)
    }
}

/// Shown while the kart is boosted.
#[derive(Component)]
pub(crate) struct Flame(usize);

/// What karts are drawn with.
#[derive(Resource)]
pub(crate) struct KartPaints {
    solid: MeshMaterial3d<sunlight::Toy>,
    /// While others pass through the kart, or a camera is close to it.
    sieve: MeshMaterial3d<sunlight::Toy>,
}

/// Where everything that is built goes.
#[derive(SystemParam)]
pub(crate) struct Stock<'w> {
    pub(crate) grains: ResMut<'w, Grains>,
    pub(crate) meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    toys: ResMut<'w, Assets<sunlight::Toy>>,
    particles: ResMut<'w, Assets<Particles>>,
    images: ResMut<'w, Assets<Image>>,
    buffers: ResMut<'w, Assets<ShaderBuffer>>,
}

/// Of a boost pad, which goes deep enough into a road that bends under it.
const PAD: Cuboid = Cuboid {
    half_size: Vec3::new(1.2, 0.12, 1.4),
};
/// How much of it is above the road.
const PAD_TOP: f32 = 0.045;

fn lie(pad: &track::Sample) -> Transform {
    let middle = pad.position + pad.up() * (PAD_TOP - PAD.half_size.y);
    Transform::from_translation(middle).looking_to(pad.forward, pad.up())
}

/// What the set hides until a race, for its rehearsal.
pub(crate) struct Sample {
    /// Seen through.
    kart: (Mesh3d, MeshMaterial3d<sunlight::Toy>),
    square: Handle<Mesh>,
    smoke: Handle<Particles>,
}

impl Sample {
    /// In front of a camera.
    pub(crate) fn show(self, commands: &mut Commands, camera: Entity) {
        let in_sight = Transform::from_xyz(0.0, 0.0, -10.0);
        let puff = particles::drawn(self.square, self.smoke);
        commands.spawn((ChildOf(camera), self.kart, in_sight));
        commands.spawn((ChildOf(camera), puff, in_sight));
    }
}

/// A lamp of the house, too high to be seen.
#[derive(Component)]
pub(crate) struct Lantern {
    pub(crate) power: f32,
    pub(crate) radius: f32,
}

impl Lantern {
    /// Each around its globe, if the room has one there.
    fn all(track: &Track, lamps: &[Lamp]) -> Vec<(Vec3, Self)> {
        /// Of those that hang above any other track.
        const RADIUS: f32 = 0.6;
        let globes = track.interior().map_or(&[][..], |room| &room.lights);
        lamps
            .iter()
            .enumerate()
            .map(|(n, lamp)| {
                let radius = globes.get(n).map_or(RADIUS, |globe| globe.radius + 0.1);
                let power = lamp.power;
                (lamp.at, Self { power, radius })
            })
            .collect()
    }
}

/// The sky behind a window, so low that the sun passes above.
#[derive(Component)]
pub(crate) struct Daylight {
    /// Across, then up.
    pub(crate) half: Vec2,
}

/// Outside each window of the room, turned to it.
fn daylight(track: &Track) -> Vec<(Transform, Daylight)> {
    /// From the wall, in metres.
    const AWAY: f32 = 40.0;
    let Some(room) = track.interior() else {
        return Vec::new();
    };
    room.openings
        .iter()
        .filter(|it| it.kind == track::OpeningKind::Window)
        .map(|window| {
            let inwards = window.wall.inwards();
            let across = room.place(window.wall);
            let at = match window.wall {
                track::RoomSide::North | track::RoomSide::South => Vec2::new(window.at, across),
                track::RoomSide::East | track::RoomSide::West => Vec2::new(across, window.at),
            };
            let at = at - inwards * AWAY;
            let half = Vec2::new(window.width / 2.0 + AWAY, (window.from + AWAY) / 2.0);
            let middle = Vec3::new(at.x, shapes::FLOOR + half.y, at.y);
            let to_room = Vec3::new(inwards.x, 0.0, inwards.y);
            let turned = Transform::from_translation(middle).looking_to(-to_room, Vec3::Y);
            (turned, Daylight { half })
        })
        .collect()
}

/// Everything a race is drawn from that can be worked out beside the game.
pub(crate) struct Plan {
    distance: Color,
    casts: Casts,
    ground: Vec<Mesh>,
    bulbs: Option<Mesh>,
    pad: Mesh,
    pads: Vec<Transform>,
    lanterns: Vec<(Vec3, Lantern)>,
    daylight: Vec<(Transform, Daylight)>,
    karts: Vec<(Model, Built)>,
    leaves: Leaves<Mesh>,
    riders: Vec<(Rider, Mesh)>,
    thrown: Thrown,
    items: items::Shapes,
    billows: Image,
    showpiece: Showpiece,
    places: Places,
    clearance: Clearance,
    chart: Chart,
    map: Image,
}

impl Plan {
    pub(crate) async fn new(track: Track, look: Look) -> Self {
        let track = &track;
        let dress = dress(look);
        let (bulbs, ceiling) = match look {
            Look::Night => (bulbs(track), lamps(track)),
            Look::Workshop | Look::Flat => default(),
        };
        let lamps = bulbs.iter().map(|at| Lamp {
            at: *at,
            power: BULB_POWER,
        });
        let lamps = lamps.chain(ceiling.iter().copied());
        let around = Surroundings::new(Space::new(solids(track)), lamps);
        let around = Arc::new(around);

        // The blocks come first because they hide the road.
        let mut casters = join(decor::standing(track, &dress).chain([road(track, &dress)]));
        let room = track.interior().map(|room| interior::walls(room, &dress));
        let room = room.into_iter().chain(decor::fixed(track, &dress));
        let mut ground = join(
            [floor(track, &dress), decor::paint(track, &dress)]
                .into_iter()
                .chain(room),
        );
        if look != Look::Flat {
            around.soak(&mut casters).await;
            around.soak(&mut ground).await;
        }
        let pads = track.boost_pads().iter().map(lie);
        let chart = Chart::of(track);
        Self {
            chart,
            map: chart.draw(track),
            distance: dress.distance,
            casts: Casts::new(look, dress.light, casters, silhouettes(look)),
            ground: tiles(&ground),
            bulbs: (!bulbs.is_empty()).then(|| string(&bulbs)),
            pad: coated(PAD.into(), dress.boost),
            pads: pads.collect(),
            lanterns: Lantern::all(track, &ceiling),
            daylight: daylight(track),
            karts: Model::all()
                .map(|model| (model, Built::new(model.toy(look))))
                .collect(),
            leaves: std::array::from_fn(|place| {
                Toy::of(place, Entrant::of_place(place), look).leaves()
            }),
            riders: Rider::all()
                .map(|rider| (rider, rider.shape(look)))
                .collect(),
            thrown: Thrown::new(&dress),
            items: items::Shapes::new(track, &dress),
            billows: particles::billows(),
            showpiece: Showpiece::new(look),
            places: Places::new(track, &around),
            clearance: Clearance::new(track),
        }
    }

    /// Puts everything in the world, hidden, below the entity it returns. The shapes are still to
    /// be delivered to the graphics card.
    pub(crate) fn raise(
        mut self,
        commands: &mut Commands,
        stock: &mut Stock,
    ) -> (Entity, Shapes, Sample) {
        let Stock {
            grains,
            meshes,
            materials,
            toys,
            particles,
            images,
            buffers,
        } = stock;
        commands.insert_resource(ClearColor(self.distance));
        commands.insert_resource(self.places);
        commands.insert_resource(self.clearance);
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
        let sieve = MeshMaterial3d(toys.add(shadows.sieve()));
        for tile in shadows.scenery(toys) {
            commands.spawn((within.clone(), tile));
        }
        let smoke = particles.add(shadows.particles(images.add(self.billows)));
        commands.insert_resource(shadows);
        for mesh in self.ground.into_iter().chain(self.bulbs) {
            commands.spawn((within.clone(), Mesh3d(keep(mesh)), toy.clone()));
        }
        let pad = Mesh3d(keep(self.pad));
        for at in self.pads {
            commands.spawn((within.clone(), pad.clone(), toy.clone(), at));
        }

        for (at, sky) in self.daylight {
            commands.spawn((within.clone(), sky, at, Visibility::default()));
        }
        for (at, lantern) in self.lanterns {
            let at = Transform::from_translation(at);
            commands.spawn((within.clone(), lantern, at, Visibility::default()));
        }

        let flame_paint = materials.add(StandardMaterial {
            base_color: Color::srgb(1.0, 0.6, 0.1),
            unlit: true,
            ..default()
        });
        let flame = keep(
            Cone::new(0.17, 0.9)
                .mesh()
                .build()
                .translated_by(0.4 * Vec3::Y),
        );
        // Until a race is on screen, the usual ones are enough to make every pipeline.
        let mut sample = Mesh3d::default();
        let faces = Faces::new(self.leaves, &mut keep);
        for (model, kart) in self.karts {
            let Built {
                shape,
                rolling,
                speed,
                flames,
            } = kart;
            let shape = Mesh3d(keep(shape));
            sample = shape.clone();
            commands
                .spawn((
                    within.clone(),
                    model,
                    Rolls::default(),
                    shown_if(model.vehicle == Entrant::of_place(model.place).vehicle),
                    shape,
                    toy.clone(),
                ))
                .with_children(|kart| {
                    for (rolls, at, shape) in rolling {
                        let at = Transform::from_translation(at);
                        kart.spawn((rolls, at, Mesh3d(keep(shape)), toy.clone()));
                    }
                    kart.spawn((Clock::of(model), speed, Visibility::default()))
                        .with_children(|clock| {
                            for leaf in faces.leaves(model.place) {
                                clock.spawn((leaf, toy.clone()));
                            }
                        });
                    for at in flames {
                        kart.spawn((
                            Flame(model.place),
                            Mesh3d(flame.clone()),
                            MeshMaterial3d(flame_paint.clone()),
                            *at,
                        ));
                    }
                });
        }
        for piece in self.thrown.pieces(&mut keep) {
            commands.spawn((within.clone(), piece, toy.clone()));
        }
        for present in self.items.presents(&mut keep) {
            commands.spawn((within.clone(), present, toy.clone()));
        }
        for brick in self.items.bricks(&mut keep) {
            commands.spawn((within.clone(), brick, toy.clone()));
        }
        let square = keep(particles::square());
        for bubble in items::bubbles(&square, &smoke) {
            commands.spawn((within.clone(), bubble));
        }
        for wisp in effects::wisps(square.clone(), smoke.clone()) {
            commands.spawn((within.clone(), wisp));
        }
        for (rider, shape) in self.riders {
            commands.spawn((
                within.clone(),
                rider,
                shown_if(rider.driver == Entrant::of_place(rider.place).driver),
                Mesh3d(keep(shape)),
                toy.clone(),
            ));
        }
        commands.insert_resource(faces);
        let sample = Sample {
            kart: (sample, sieve.clone()),
            square,
            smoke,
        };
        commands.insert_resource(KartPaints {
            solid: toy.clone(),
            sieve,
        });
        let glow = materials.add(showroom::glow());
        self.showpiece.raise(commands, set, &toy, glow, keep);
        (set, shapes, sample)
    }
}

/// The shapes of a set on their way to the graphics card.
#[derive(Default)]
pub(crate) struct Shapes(VecDeque<(Handle<Mesh>, Mesh)>);

impl Shapes {
    /// Bevy sends together all those of a frame, which would make it a long one.
    pub(crate) fn deliver_some(&mut self, meshes: &mut Assets<Mesh>, rays: Rays) {
        /// In vertices. A larger shape goes alone.
        const SHARE: usize = 50_000;
        let kept = match rays {
            // The twins that rays meet are made from the shape.
            Rays::Ready => RenderAssetUsages::default(),
            // Moved there, not copied.
            Rays::Unable | Rays::FromNextStart => RenderAssetUsages::RENDER_WORLD,
        };
        let mut sent = 0;
        while sent < SHARE
            && let Some((handle, mut mesh)) = self.0.pop_front()
        {
            sent += mesh.count_vertices();
            mesh.asset_usage = kept;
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

/// Those that do not race are hidden.
pub(crate) fn seat_karts(
    on_screen: OnScreen,
    mut models: Query<(&Model, &mut Visibility)>,
    mut riders: Query<(&Rider, &mut Visibility), Without<Model>>,
) {
    let Some(seen) = on_screen.seen() else { return };
    // Another one, whose nose opens, is in the place of the first kart.
    let first = usize::from(matches!(seen, Seen::Showroom(_)));
    for (model, mut shown) in &mut models {
        let is_seen = model.place >= first && model.is_in(seen.race());
        shown.set_if_neq(shown_if(is_seen));
    }
    for (rider, mut shown) in &mut riders {
        let is_seen = rider.place >= first && rider.vehicle_in(seen.race()).is_some();
        shown.set_if_neq(shown_if(is_seen));
    }
}

type Fire = (Without<Model>, Without<Rider>);

/// How long a flame is, for a kart in this place on the grid.
fn flicker(clock: f32, place: usize) -> f32 {
    let at = clock * 41.0 + place as f32 * 1.7;
    1.0 + 0.22 * at.sin() + 0.12 * (at * 2.3).sin()
}

pub(crate) fn move_karts(
    on_screen: OnScreen,
    fixed: Res<Time<Fixed>>,
    mut models: Query<(&Model, &mut Transform, &mut Rolls)>,
    mut riders: Query<(&Rider, &mut Transform), Without<Model>>,
    mut flames: Query<(&Flame, &mut Visibility, &mut Transform), Fire>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let race = seen.race();
    for (id, kart, body) in seen.between(fixed.overstep_fraction()) {
        let turned = body.orientation * spin(kart.motion(), race.tick(), fixed.overstep_fraction());
        let placed = Transform::from_translation(body.position).with_rotation(turned);
        let road = race.track().at(kart.progress().spot());
        for (_, mut at, mut rolls) in models
            .iter_mut()
            .filter(|(model, ..)| model.place == id.index() && model.is_in(race))
        {
            *at = placed;
            rolls.stand(kart.wheel_angle(), road.position, road.up());
        }
        for (rider, mut at) in riders.iter_mut().filter(|(r, _)| r.place == id.index()) {
            if let Some(vehicle) = rider.vehicle_in(race) {
                *at = placed * Transform::from_translation(kart_of(vehicle).seat);
            }
        }
        for (_, mut flame, mut at) in flames
            .iter_mut()
            .filter(|(flame, ..)| flame.0 == id.index())
        {
            flame.set_if_neq(shown_if(kart.is_boosted(race.tick())));
            at.scale.y = flicker(race.clock(), id.index());
        }
    }
}

/// How far a kart that was hit has turned round. The race and the cameras do not turn with it.
fn spin(motion: Motion, tick: Tick, overstep: f32) -> Quat {
    let Motion::SpunOut { until } = motion else {
        return Quat::IDENTITY;
    };
    let late = (1.0 - overstep) / TICKS_PER_SECOND as f32;
    let left = ((until.seconds_since(tick) + late) / SPIN).clamp(0.0, 1.0);
    Quat::from_rotation_y(2.0 * TAU * left * left)
}

/// A kart that waits on the road is seen through, and so is one that hides the road from a camera
/// just behind it.
pub(crate) fn paint_karts(
    on_screen: OnScreen,
    paints: Res<KartPaints>,
    cameras: Query<(&Chase, &Transform)>,
    models: Query<(Entity, &Model, &Transform)>,
    riders: Query<(Entity, &Rider)>,
    parts: Query<&Children>,
    mut painted: Query<&mut MeshMaterial3d<sunlight::Toy>>,
) {
    let Some(seen) = on_screen.seen() else { return };
    let race = seen.race();
    for (id, kart) in race.karts() {
        let place = id.index();
        let models = models
            .iter()
            .filter(|(_, m, _)| m.place == place && m.is_in(race));
        let is_close = models.clone().any(|(.., at)| {
            let middle = at.transform_point(KART_MIDDLE);
            cameras
                .iter()
                .any(|(chase, eye)| chase.is_behind() && eye.translation.distance(middle) < WHOLE)
        });
        let paint = if is_close || cover(kart.motion()) < 1.0 {
            &paints.sieve
        } else {
            &paints.solid
        };
        let riders = riders.iter().filter(|(_, r)| r.place == place);
        for kart in models.map(|(e, ..)| e).chain(riders.map(|(e, _)| e)) {
            for part in iter::once(kart).chain(parts.iter_descendants(kart)) {
                if let Ok(mut material) = painted.get_mut(part) {
                    material.set_if_neq(paint.clone());
                }
            }
        }
    }
}

/// How much of a kart is seen from afar.
fn cover(motion: Motion) -> f32 {
    match motion {
        Motion::Respawning { .. } => 0.5,
        _ => 1.0,
    }
}

/// How much a kart that nothing can tip glows, softly enough for everyone's eyes.
fn glow(protection_left: Option<f32>) -> f32 {
    /// In a second.
    const PULSES: f32 = 2.0;
    protection_left.map_or(0.0, |left| 0.5 - 0.5 * (TAU * PULSES * left).cos())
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
        let mut models = models.iter();
        let (_, at) = models.find(|(model, _)| model.place == id.index() && model.is_in(race))?;
        Some(Placed {
            at,
            ambience: places.of(kart.progress().spot(), length, at.translation),
            glow: glow(kart.protection_left(race.tick())),
            cover: cover(kart.motion()),
        })
    });
    shadows.place(karts, reach(&settings, &dimmer), &mut buffers);
}

const RUBBER: Color = Color::srgb(0.15, 0.14, 0.17);
const GLOW: Color = Color::srgb(1.0, 0.86, 0.5);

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

/// Cut in patches small enough for the light worked out at their corners.
fn cuboid(solid: &Solid, coat: Coat, patch: f32) -> Mesh {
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
            let steps = (2.0 * half / patch).ceil().max(Vec2::ONE);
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

/// The colour of a vertex as [`sunlight::Toy`] reads it.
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
    let sides = track.strips().flat_map(|road| {
        road.samples
            .iter()
            .step_by(GAP)
            .enumerate()
            .flat_map(|(n, s)| {
                let up = 0.45 + 0.12 * (n as f32 * 1.7).sin();
                [-1.0, 1.0].map(|side| s.across(side * (s.half_width + VERGE - 0.05)) + s.up() * up)
            })
    });
    sides.filter(|at| !on_a_road(*at)).collect()
}

/// Those of the room, or else some high above the lap.
fn lamps(track: &Track) -> Vec<Lamp> {
    if let Some(room) = track.interior() {
        let lamp = |light: &track::Light| Lamp {
            at: light.position(),
            power: light.power,
        };
        return room.lights.iter().map(lamp).collect();
    }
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
    let lines = [track.start(), track.finish()]
        .map(|line| (line / track.length() * lap.len() as f32).round() as usize);
    let is_line = |i| lines.iter().any(|line| (*line..line + 4).contains(&i));
    if let Some([last, first]) = track.closing() {
        let ends = (&last, &first);
        pave(
            (&mut quads, dress),
            lap.len() - 1,
            ends,
            LAP,
            on_fork,
            false,
        );
    }
    for Strip {
        way,
        first,
        samples,
    } in track.strips()
    {
        for (i, ends) in (first..).zip(samples.iter().zip(&samples[1..])) {
            match way {
                Way::Lap => pave((&mut quads, dress), i, ends, LAP, on_fork, is_line(i)),
                Way::Fork(_) => pave((&mut quads, dress), i, ends, FORK, on_lap, false),
            }
        }
    }
    for (end, away) in brinks(track) {
        let [left, right] = [-1.0, 1.0].map(|side| {
            let side = if away.dot(end.forward) > 0.0 {
                -side
            } else {
                side
            };
            end.across(side * (end.half_width + VERGE))
        });
        let down = end.up() * SLAB;
        let across = Vec2::X * left.distance(right);
        quads.add(
            [left - down, right - down, right, left],
            [away; 4],
            [Vec2::ZERO, across, across + Vec2::Y * SLAB, Vec2::Y * SLAB],
            dress.side,
        );
    }
    quads.mesh()
}

/// Where a road stops, before and after each jump and at the ends of a stage, and which way is off it.
fn brinks(track: &Track) -> impl Iterator<Item = (track::Sample, Vec3)> {
    let is_joined = |strip: &Strip, sample: usize| match strip.way {
        // The ends of a fork are on the lap.
        Way::Fork(i) => {
            let length = track.forks().nth(i.into()).map_or(0, <[_]>::len);
            sample == 0 || sample + 1 == length
        }
        Way::Lap => {
            track.closing().is_some() && (sample == 0 || sample + 1 == track.samples().len())
        }
    };
    track.strips().flat_map(move |strip| {
        let last = strip.samples.len() - 1;
        [(0, -1.0), (last, 1.0)]
            .into_iter()
            .filter(move |(i, _)| !is_joined(&strip, strip.first + i))
            .map(move |(i, way)| (strip.samples[i], strip.samples[i].forward * way))
    })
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
    let (low, high) = if let Some(room) = track.interior() {
        let plank = Vec2::new(WIDE, LONG);
        let [from, to] = [room.from, room.to].map(|corner| Vec2::from(corner) / plank);
        (from.floor().as_ivec2(), to.ceil().as_ivec2())
    } else {
        (
            corner(f32::min, f32::INFINITY, -MARGIN),
            corner(f32::max, f32::NEG_INFINITY, MARGIN),
        )
    };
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
pub(crate) mod tests {
    use super::*;
    use bevy::mesh::VertexAttributeValues;

    use crate::sunlight::{KART_REACH, positions};

    /// Every quad looks where its normals say, or the light would come from behind it.
    pub(crate) fn check_faces(mesh: &Mesh) {
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("no normals")
        };
        let at = positions(mesh);
        assert!(!at.is_empty());
        for (corners, normals) in at.chunks(4).zip(normals.chunks(4)) {
            let [a, b, c, d] = [0, 1, 2, 3].map(|i| Vec3::from_array(corners[i]));
            let faces = (b - a).cross(c - a) + (c - a).cross(d - a);
            let normal = Vec3::from_array(normals[0]);
            assert!(faces.dot(normal) >= -1e-3, "{a} {normal}");
        }
    }

    #[test]
    fn each_pad_is_seen_whole_on_its_road() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let ways = || iter::once(track::Way::Lap).chain(track.openings().map(|(way, _)| way));
        for pad in track.boost_pads() {
            let spots = ways().flat_map(|way| {
                (0..track.length() as u32).map(move |distance| track::Spot {
                    distance: distance as f32,
                    way,
                })
            });
            let gap = |spot: &track::Spot| track.at(*spot).position.distance(pad.position);
            let near = spots.min_by(|a, b| gap(a).total_cmp(&gap(b))).unwrap();
            for (x, z) in [-1.0, 0.0, 1.0]
                .into_iter()
                .flat_map(|x| [-1.0, 0.0, 1.0].map(|z| (x, z)))
            {
                let top = lie(pad).transform_point(PAD.half_size * Vec3::new(x, 1.0, z));
                let height = track.place(top, near).height;
                assert!((0.005..0.1).contains(&height), "{near:?} {x} {z}: {height}");
            }
        }
    }

    #[test]
    fn a_road_ends_with_a_face_that_looks_away_from_it() {
        let stairs = Track::parse(include_str!("../../../tracks/stairs.toml")).unwrap();
        // Two for each of the three jumps, and one at each end.
        assert_eq!(brinks(&stairs).count(), 8);
        for (end, away) in brinks(&stairs) {
            let distance = stairs
                .place(end.position, near(&stairs, end.position))
                .distance;
            let beyond = distance + away.dot(end.forward);
            assert!(!stairs.has_ground(beyond.into()), "{distance}");
        }
        let house = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        assert_eq!(brinks(&house).count(), 0);
    }

    fn near(track: &Track, at: Vec3) -> f32 {
        let away = |i: &usize| track.samples()[*i].position.distance(at);
        let samples = 0..track.samples().len();
        let closest = samples.min_by(|a, b| away(a).total_cmp(&away(b))).unwrap();
        closest as f32 / track.samples().len() as f32 * track.length()
    }

    #[test]
    fn each_quad_of_the_road_faces_its_normal() {
        let track = Track::parse(include_str!("../../../tracks/stairs.toml")).unwrap();
        let mesh = road(&track, &crate::dress::dress(Look::Night));
        let at = positions(&mesh);
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("no normals")
        };
        for (corners, normals) in at.chunks(4).zip(normals.chunks(4)) {
            let [a, b, c] = [0, 1, 2].map(|i| Vec3::from_array(corners[i]));
            let faces = (b - a).cross(c - a);
            let normal = Vec3::from_array(normals[0]);
            assert!(faces.dot(normal) >= -1e-3, "{a} {normal}");
        }
    }

    #[test]
    fn only_a_protected_kart_glows_and_it_starts_and_ends_dark() {
        assert_eq!(glow(None), 0.0);
        let protection = sim::Tuning::default().protection;
        for left in [protection, protection - 0.5, 0.0] {
            assert!(glow(Some(left)) < 1e-3, "{left}");
        }
        assert!(glow(Some(protection - 0.25)) > 0.99);
    }

    #[test]
    fn a_whole_kart_fits_in_its_shadow_map() {
        for (n, shape) in silhouettes(Look::Night).iter().enumerate() {
            let furthest = positions(shape)
                .iter()
                .map(|at| Vec3::from_array(*at).distance(KART_MIDDLE))
                .fold(0.0, f32::max);
            // Room for the filter around the shadow.
            assert!(
                (1.0..KART_REACH * 0.96).contains(&furthest),
                "{n}: {furthest}"
            );
        }
    }

    #[test]
    fn each_entrant_casts_its_own_shadow() {
        let shapes = silhouettes(Look::Night);
        assert_eq!(shapes.len(), Vehicle::ALL.len() * Driver::ALL.len());
        for place in 0..GRID_PLACES {
            let entrant = Entrant::of_place(place);
            let own = Toy::of(0, entrant, Look::Night).whole();
            let cast = &shapes[silhouette(entrant)];
            assert!(positions(cast) == positions(&own), "{entrant:?}");
        }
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
        let parts: Vec<_> = decor::standing(&track, &dress)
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
