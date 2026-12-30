//! Shows the sounds of the race to players who do not hear them. Rays leave each kart that makes a
//! noise, and a dot stays for a moment where each one lands.

mod edge;
mod paint;

use std::collections::VecDeque;
use std::f32::consts::TAU;

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use sim::{Event, Kart, KartEvent, KartId, Motion, Race, Tick};
use sound::Space;
use track::GRID_PLACES;

use crate::Screen;
use crate::race::{Advance, Driving, Happened};
use crate::settings::{SeenSounds, Settings};
use crate::sound::{HEIGHT, TOUCH};
use crate::views::View;
#[cfg(test)]
pub(crate) use paint::Sheet;

/// How long a dot stays, in ticks.
const LIFE: u32 = 60;
/// How long a shock is shown, in ticks.
const SHOCK: u32 = 36;
/// The lowest and the highest way of a ray. The road and the walls are around the horizon.
const LOWEST: f32 = -0.6;
const HIGHEST: f32 = 0.35;

pub fn plugin(app: &mut App) {
    app.init_resource::<Settings>()
        .add_message::<Happened>()
        .add_plugins((paint::plugin, edge::plugin))
        .add_systems(
            FixedUpdate,
            listen.after(Advance).run_if(resource_exists::<Driving>),
        )
        .add_systems(OnExit(Screen::Race), |mut commands: Commands| {
            commands.remove_resource::<Cloud>();
        });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Noise {
    Engine,
    Drift,
    Boost,
    /// Two karts that meet, or one that lands.
    Shock,
}

/// How loud a noise is, in what is seen of it.
struct Loudness {
    /// Leaving in each tick.
    rays: u32,
    /// How far they go, in metres.
    reach: f32,
    /// From the middle of a dot to its edge, in metres.
    size: f32,
    /// How far from the player it is still shown, in metres.
    heard: f32,
}

impl Noise {
    const fn loudness(self) -> Loudness {
        let (rays, reach, size, heard) = match self {
            Self::Engine => (1, 12.0, 0.12, 25.0),
            Self::Drift => (3, 18.0, 0.18, 45.0),
            Self::Boost => (5, 24.0, 0.24, 60.0),
            Self::Shock => (MOST_RAYS as u32, 20.0, 0.27, 50.0),
        };
        Loudness {
            rays,
            reach,
            size,
            heard,
        }
    }

    /// The loudest one that a kart makes.
    fn of(kart: &Kart, now: Tick, is_shocked: bool) -> Option<Self> {
        match kart.motion() {
            Motion::Respawning { .. } => None,
            _ if is_shocked => Some(Self::Shock),
            _ if kart.boost_left(now) > 0.0 => Some(Self::Boost),
            Motion::Drifting { .. } => Some(Self::Drift),
            _ => Some(Self::Engine),
        }
    }
}

const MOST_RAYS: usize = 6;
/// As many dots as there can ever be.
const ROOM: usize = GRID_PLACES * MOST_RAYS * LIFE as usize;

/// What one player sees, and where they hear from.
#[derive(Clone, Copy, Debug)]
struct Eye {
    /// Among the views of this station.
    rank: usize,
    kart: KartId,
    ear: Vec3,
    at: Vec3,
    /// Towards the right of the picture, and into it.
    right: Vec3,
    ahead: Vec3,
    /// Half the picture one metre away, across and up.
    half: Vec2,
    clip_from_world: Mat4,
}

impl Eye {
    fn hears(&self, noise: Noise, from: Vec3) -> bool {
        self.ear.distance(from) < noise.loudness().heard
    }

    /// Whether a point is inside the picture, even behind something.
    fn frames(&self, point: Vec3) -> bool {
        let clip = self.clip_from_world * point.extend(1.0);
        clip.w > 0.0 && clip.x.abs() <= clip.w && clip.y.abs() <= clip.w
    }

    fn sees(&self, point: Vec3, space: &Space) -> bool {
        self.frames(point) && space.is_clear(self.at, point)
    }
}

#[derive(SystemParam)]
struct Eyes<'w, 's> {
    views: Query<'w, 's, (&'static View, &'static Camera, &'static GlobalTransform)>,
}

impl Eyes<'_, '_> {
    fn of(&self, race: &Race) -> Vec<Eye> {
        let eyes = self.views.iter().filter_map(|(view, camera, at)| {
            let clip_from_view = camera.clip_from_view();
            Some(Eye {
                rank: view.rank,
                kart: view.shown(),
                ear: race.kart(view.shown())?.body().position + HEIGHT,
                at: at.translation(),
                right: *at.right(),
                ahead: *at.forward(),
                half: Vec2::new(clip_from_view.x_axis.x, clip_from_view.y_axis.y).recip(),
                clip_from_world: clip_from_view * at.to_matrix().inverse(),
            })
        });
        eyes.collect()
    }
}

#[derive(Clone, Copy, Debug)]
struct Dot {
    at: Vec3,
    /// Which way the surface below it faces.
    face: Vec3,
    /// In metres.
    size: f32,
    noise: Noise,
    /// One bit for each view that shows it.
    views: u32,
    born: u32,
}

impl Dot {
    /// From 1 to 0 at the end of its life.
    fn strength(&self, now: f32) -> f32 {
        /// The part of its life in which it fades.
        const FADES: f32 = 0.5;
        let left = 1.0 - (now - self.born as f32) / LIFE as f32;
        (left / FADES).clamp(0.0, 1.0)
    }
}

/// What a kart makes heard, and from where.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Source {
    noise: Noise,
    at: Vec3,
}

/// The dots of a race. It is there only while they are shown.
#[derive(Resource)]
struct Cloud {
    space: Space,
    /// The oldest first.
    dots: VecDeque<Dot>,
    sources: [Option<Source>; GRID_PLACES],
    shocks: [Option<u32>; GRID_PLACES],
    /// Counts the ticks of the game, since those of a race can go back.
    now: u32,
    race: Option<Tick>,
    rays: u32,
}

impl Cloud {
    fn new(space: Space) -> Self {
        Self {
            space,
            dots: VecDeque::with_capacity(ROOM),
            sources: [None; GRID_PLACES],
            shocks: [None; GRID_PLACES],
            now: 0,
            race: None,
            rays: 0,
        }
    }

    fn step(
        &mut self,
        race: &Race,
        events: impl Iterator<Item = Event>,
        shown: SeenSounds,
        eyes: &[Eye],
    ) {
        self.now += 1;
        while self
            .dots
            .front()
            .is_some_and(|dot| dot.born + LIFE <= self.now)
        {
            self.dots.pop_front();
        }
        for event in events {
            match event {
                Event::Contact { karts, speed, .. } if speed > TOUCH => {
                    for kart in karts {
                        self.shocks[kart.index()] = Some(self.now);
                    }
                }
                Event::Kart(kart, KartEvent::Struck(speed)) if speed > TOUCH => {
                    self.shocks[kart.index()] = Some(self.now);
                }
                Event::Kart(kart, KartEvent::Landed) => {
                    self.shocks[kart.index()] = Some(self.now);
                }
                _ => {}
            }
        }
        if self.race.replace(race.tick()) == Some(race.tick()) {
            return;
        }
        self.sources = [None; GRID_PLACES];
        for (id, kart) in race.karts() {
            let shock = self.shocks[id.index()];
            let is_shocked = shock.is_some_and(|since| self.now - since < SHOCK);
            let Some(noise) = Noise::of(kart, race.tick(), is_shocked) else {
                continue;
            };
            let at = kart.body().position + HEIGHT;
            self.sources[id.index()] = Some(Source { noise, at });
            let told = eyes.iter().filter(|eye| {
                let is_wanted = match shown {
                    SeenSounds::Off => false,
                    SeenSounds::All => true,
                    SeenSounds::OutOfSight => !eye.sees(at, &self.space),
                };
                eye.kart != id && eye.hears(noise, at) && is_wanted
            });
            let views = told.fold(0, |views, eye| views | 1 << eye.rank);
            if views != 0 {
                self.cast(noise, at, views);
            }
        }
    }

    fn cast(&mut self, noise: Noise, from: Vec3, views: u32) {
        let Loudness {
            rays, reach, size, ..
        } = noise.loudness();
        for _ in 0..rays {
            let way = way(self.rays);
            self.rays = self.rays.wrapping_add(1);
            if let Some(hit) = self.space.hit(from, way, reach) {
                self.dots.push_back(Dot {
                    at: from + way * hit.away,
                    face: hit.face,
                    size: size * (1.0 - 0.6 * hit.away / reach),
                    noise,
                    views,
                    born: self.now,
                });
            }
        }
    }
}

/// Ways that stay spread, however many are taken (Roberts, 2018).
fn way(ray: u32) -> Vec3 {
    /// 2³² over the plastic number, then over its square.
    const STEPS: [u32; 2] = [3_242_174_889, 2_447_445_414];
    let [up, around] = STEPS.map(|step| ray.wrapping_mul(step) as f32 / u32::MAX as f32);
    let y = LOWEST + (HIGHEST - LOWEST) * up;
    let (sin, cos) = (TAU * around).sin_cos();
    let flat = (1.0 - y * y).sqrt();
    Vec3::new(flat * cos, y, flat * sin)
}

fn listen(
    mut commands: Commands,
    driving: Res<Driving>,
    settings: Res<Settings>,
    eyes: Eyes,
    mut happened: MessageReader<Happened>,
    cloud: Option<ResMut<Cloud>>,
) {
    let race = driving.race();
    let events = happened.read().map(|happened| happened.event);
    match (settings.seen_sounds, cloud) {
        (SeenSounds::Off, None) => events.for_each(drop),
        (SeenSounds::Off, Some(_)) => commands.remove_resource::<Cloud>(),
        (_, None) => {
            let space = Space::new(shapes::solids(race.track()));
            commands.insert_resource(Cloud::new(space));
        }
        (shown, Some(mut cloud)) => cloud.step(race, events, shown, &eyes.of(race)),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use bevy::camera::CameraProjection;
    use bevy::ecs::system::RunSystemOnce;
    use input::{DriveInput, Pedal};
    use protocol::race::RaceId;
    use protocol::room::RaceView;
    use replay::Setup;
    use sim::{GridSize, Tuning};

    use super::*;

    const HOUSE: &str = include_str!("../../../tracks/house.toml");

    /// Two karts on the grid of the house, once the race has started.
    fn race() -> Race {
        let setup = Setup::new(
            HOUSE,
            GridSize::new(2).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        );
        let mut race = setup.unwrap().race();
        (0..400).for_each(|_| go(&mut race));
        race
    }

    fn go(race: &mut Race) {
        race.step(|_| DriveInput {
            pedal: Pedal::Accelerate,
            ..default()
        });
    }

    fn kart(race: &Race, index: usize) -> KartId {
        race.grid().karts().nth(index).unwrap()
    }

    /// Of the player of a kart, who looks from a point towards another one.
    fn eye(race: &Race, index: usize, from: Vec3, to: Vec3) -> Eye {
        let id = kart(race, index);
        let at = Transform::from_translation(from).looking_at(to, Vec3::Y);
        let lens = PerspectiveProjection {
            fov: 1.0,
            aspect_ratio: 2.0,
            ..default()
        };
        let half = 0.5_f32.tan();
        Eye {
            rank: index,
            kart: id,
            ear: race.kart(id).unwrap().body().position + HEIGHT,
            at: from,
            right: *at.right(),
            ahead: *at.forward(),
            half: Vec2::new(2.0 * half, half),
            clip_from_world: lens.get_clip_from_view() * at.to_matrix().inverse(),
        }
    }

    /// Player 0 looks at the other kart, or away from it.
    fn looking(race: &Race, is_towards: bool) -> Eye {
        let [own, other] = [0, 1].map(|index| {
            let kart = race.kart(kart(race, index)).unwrap();
            kart.body().position + HEIGHT
        });
        let from = own + Vec3::Y * 3.0;
        let way = if is_towards {
            other - from
        } else {
            from - other
        };
        eye(race, 0, from, from + way)
    }

    fn cloud(race: &Race) -> Cloud {
        Cloud::new(Space::new(shapes::solids(race.track())))
    }

    fn run(cloud: &mut Cloud, race: &mut Race, ticks: u32, shown: SeenSounds, eyes: &[Eye]) {
        for _ in 0..ticks {
            go(race);
            cloud.step(race, std::iter::empty(), shown, eyes);
        }
    }

    fn noises(cloud: &Cloud) -> Vec<Option<Noise>> {
        let noises = cloud.sources.iter().take(2);
        noises.map(|source| source.map(|s| s.noise)).collect()
    }

    #[test]
    fn dots_land_on_what_is_around_the_other_kart() {
        let mut race = race();
        let mut cloud = cloud(&race);
        let eye = looking(&race, true);
        run(&mut cloud, &mut race, 30, SeenSounds::All, &[eye]);
        assert!(
            (15..=30).contains(&cloud.dots.len()),
            "{}",
            cloud.dots.len()
        );
        let source = cloud.sources[1].unwrap();
        assert_eq!(source.noise, Noise::Engine);
        let reach = Noise::Engine.loudness().reach;
        for dot in &cloud.dots {
            // The kart has moved a little since the first ones.
            assert!(dot.at.distance(source.at) < reach + 8.0);
            assert!((dot.face.length() - 1.0).abs() < 1e-4);
            assert!((0.4 * 0.12..0.12).contains(&dot.size), "{}", dot.size);
            assert_eq!(dot.views, 1);
        }
        let low = cloud.dots.iter().filter(|dot| dot.at.y < source.at.y - 0.7);
        assert!(low.count() > 10, "most are on the road");
    }

    #[test]
    fn dots_go_away_once_the_noise_stops() {
        let mut race = race();
        let mut cloud = cloud(&race);
        let eye = looking(&race, true);
        run(&mut cloud, &mut race, 2 * LIFE, SeenSounds::All, &[eye]);
        let full = cloud.dots.len();
        assert!(full <= LIFE as usize);
        let wait = |cloud: &mut Cloud, ticks: u32| {
            (0..ticks).for_each(|_| {
                cloud.step(&race, std::iter::empty(), SeenSounds::All, &[eye]);
            });
        };
        wait(&mut cloud, LIFE / 2);
        assert!((1..full).contains(&cloud.dots.len()));
        wait(&mut cloud, LIFE / 2);
        assert!(cloud.dots.is_empty(), "a race that waits makes none");
    }

    #[test]
    fn each_player_is_shown_the_others() {
        let mut race = race();
        let mut both = cloud(&race);
        let first = looking(&race, true);
        let second = eye(&race, 1, first.at, first.at + Vec3::X);
        run(&mut both, &mut race, 10, SeenSounds::All, &[first, second]);
        let views = |bits: u32| both.dots.iter().filter(|dot| dot.views == bits).count();
        assert!(views(1) > 0 && views(2) > 0);
        assert_eq!(views(1) + views(2), both.dots.len());
    }

    #[test]
    fn a_kart_in_sight_can_be_left_out() {
        let race = race();
        let dots = |is_towards, shown| {
            let mut race = race.clone();
            let mut cloud = cloud(&race);
            let eye = looking(&race, is_towards);
            run(&mut cloud, &mut race, 5, shown, &[eye]);
            cloud.dots.len()
        };
        assert_eq!(dots(true, SeenSounds::OutOfSight), 0);
        assert!(dots(false, SeenSounds::OutOfSight) > 0);
        assert!(dots(true, SeenSounds::All) > 0);
        assert_eq!(dots(false, SeenSounds::Off), 0);
    }

    #[test]
    fn what_a_wall_hides_is_out_of_sight() {
        let race = race();
        let eye = eye(&race, 0, Vec3::ZERO, Vec3::NEG_Z);
        let wall = |z: f32| {
            Space::new(vec![sound::Solid {
                centre: Vec3::new(0.0, 0.0, z),
                half: Vec3::new(5.0, 5.0, 0.5),
                turn: Quat::IDENTITY,
            }])
        };
        let there = Vec3::new(0.0, 0.0, -10.0);
        assert!(eye.sees(there, &wall(-20.0)));
        assert!(!eye.sees(there, &wall(-5.0)));
        assert!(!eye.sees(-there, &wall(-20.0)), "behind the player");
        // The picture shows 0.546 metres up at one metre, and twice that across.
        for (point, is_framed) in [
            (Vec3::new(10.0, 0.0, -10.0), true),
            (Vec3::new(-10.0, 0.0, -10.0), true),
            (Vec3::new(12.0, 0.0, -10.0), false),
            (Vec3::new(-12.0, 0.0, -10.0), false),
            (Vec3::new(0.0, 5.0, -10.0), true),
            (Vec3::new(0.0, 6.0, -10.0), false),
            (Vec3::new(0.0, -6.0, -10.0), false),
        ] {
            assert_eq!(eye.frames(point), is_framed, "{point}");
        }
    }

    #[test]
    fn a_kart_is_heard_from_as_far_as_it_is_loud() {
        let race = race();
        let eye = looking(&race, true);
        let heard = |noise, away| eye.hears(noise, eye.ear + Vec3::X * away);
        assert!(heard(Noise::Engine, 20.0) && !heard(Noise::Engine, 30.0));
        assert!(heard(Noise::Drift, 30.0) && !heard(Noise::Drift, 50.0));
        assert!(heard(Noise::Boost, 55.0) && !heard(Noise::Boost, 65.0));
    }

    #[test]
    fn a_contact_is_a_shock_for_both_karts() {
        let mut race = race();
        let mut cloud = cloud(&race);
        let karts = [0, 1].map(|index| kart(&race, index));
        let mut meet = |speed, event: Option<Event>| {
            let contact = Event::Contact {
                karts,
                normal: Vec3::X,
                speed,
            };
            go(&mut race);
            let event = event.unwrap_or(contact);
            cloud.step(&race, std::iter::once(event), SeenSounds::All, &[]);
            noises(&cloud)
        };
        let engine = Some(Noise::Engine);
        let shock = Some(Noise::Shock);
        assert_eq!(meet(0.5, None), [engine; 2], "they lean on each other");
        assert_eq!(meet(3.0, None), [shock; 2]);
        for _ in 1..SHOCK {
            assert_eq!(meet(0.5, None), [shock; 2]);
        }
        assert_eq!(meet(0.5, None), [engine; 2]);
        let landed = Event::Kart(karts[1], KartEvent::Landed);
        assert_eq!(meet(0.0, Some(landed)), [engine, shock]);
    }

    #[test]
    fn the_loudest_noise_of_a_kart_is_shown() {
        let mut race = setup_of_bots();
        let mut seen = Vec::new();
        for _ in 0..120 * 40 {
            let inputs = bots::complete(&race, &[None; 4]);
            race.step(|id| inputs[id.index()]);
            for (_, kart) in race.karts() {
                let noise = Noise::of(kart, race.tick(), false);
                let is_boosted = kart.boost_left(race.tick()) > 0.0;
                let expected = match kart.motion() {
                    Motion::Respawning { .. } => None,
                    _ if is_boosted => Some(Noise::Boost),
                    Motion::Drifting { .. } => Some(Noise::Drift),
                    _ => Some(Noise::Engine),
                };
                assert_eq!(noise, expected);
                if !seen.contains(&noise) {
                    seen.push(noise);
                }
            }
        }
        for noise in [Noise::Engine, Noise::Drift, Noise::Boost] {
            assert!(seen.contains(&Some(noise)), "{noise:?} in {seen:?}");
        }
    }

    fn setup_of_bots() -> Race {
        let setup = Setup::new(
            HOUSE,
            GridSize::new(4).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        );
        setup.unwrap().race()
    }

    /// A race of one player among three karts.
    pub(super) fn driving() -> Driving {
        let view = RaceView {
            id: RaceId(1),
            track: HOUSE.into(),
            grid: GridSize::new(3).unwrap().into(),
            first: 1,
            karts: 1,
            items: sim::Items::PutAway,
        };
        Driving::live(&view, false).unwrap()
    }

    #[test]
    fn the_dots_are_there_only_while_they_are_asked_for() {
        let mut world = World::new();
        world.init_resource::<Messages<Happened>>();
        world.insert_resource(driving());
        world.init_resource::<Settings>();
        let mut has_dots = |shown| {
            world.resource_mut::<Settings>().seen_sounds = shown;
            world.run_system_once(listen).unwrap();
            world.get_resource::<Cloud>().map(|cloud| cloud.now)
        };
        assert_eq!(has_dots(SeenSounds::Off), None);
        assert_eq!(has_dots(SeenSounds::All), Some(0));
        assert_eq!(has_dots(SeenSounds::OutOfSight), Some(1));
        assert_eq!(has_dots(SeenSounds::Off), None);
    }

    #[test]
    fn rays_go_everywhere_around_the_horizon() {
        let ways: Vec<_> = (0..240).map(way).collect();
        assert!(ways.iter().all(|way| (way.length() - 1.0).abs() < 1e-5));
        assert!(ways.iter().all(|way| (LOWEST..=HIGHEST).contains(&way.y)));
        let mean = ways.iter().sum::<Vec3>() / 240.0;
        assert!(mean.distance(Vec3::new(0.0, -0.125, 0.0)) < 0.02, "{mean}");
        let quarter = |x: f32, z: f32| {
            let there = ways.iter().filter(|way| way.x * x > 0.0 && way.z * z > 0.0);
            there.count()
        };
        for count in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            assert!((50..=70).contains(&quarter(count.0, count.1)));
        }
    }

    #[test]
    fn a_dot_fades_at_the_end_of_its_life() {
        let dot = Dot {
            at: Vec3::ZERO,
            face: Vec3::Y,
            size: 1.0,
            noise: Noise::Drift,
            views: 1,
            born: 100,
        };
        let strengths = [100.0, 130.0, 145.0, 160.0, 170.0].map(|now| dot.strength(now));
        assert_eq!(strengths, [1.0, 1.0, 0.5, 0.0, 0.0]);
    }
}
