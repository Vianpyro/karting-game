//! What karts throw around them: cotton in a drift, felt torn from the verge, stars from a hit and
//! paper at the finish. It follows the race that is drawn and never changes it.

use std::array;
use std::f32::consts::TAU;

use bevy::prelude::*;
use sim::{Event, Kart, KartEvent, KartId, Motion, Race, TICKS_PER_SECOND};

use super::{Coat, Dress, coated, join, shown_if};
use crate::dress::BRASS;
use crate::matter::Matter;
use crate::on_screen::OnScreen;
use crate::race::Happened;

/// Ticks that a slow frame may catch up. Beyond, the race was moved by hand.
const LEAP: u32 = 60;
/// Ticks between two tufts of cotton behind a kart that drifts.
const COTTON_EVERY: u32 = 5;
/// The same for the felt of the verge.
const FELT_EVERY: u32 = 4;
/// Slower wheels tear nothing off, in metres per second.
const TEARS: f32 = 5.0;
/// A shorter jump lands without cotton, in ticks.
const JUMP: u32 = 30;
/// Slower contacts make no star, in metres per second.
const HARD: f32 = 2.5;
/// Ticks before a kart that stays against something makes stars again.
const HOLD: u32 = 40;
/// Share of the speed of its kart that what bursts keeps.
const CARRIED: f32 = 0.9;
/// Where the wheels behind touch the ground, from the middle of a kart.
const WHEEL: Vec3 = Vec3::new(0.72, 0.12, 1.12);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stuff {
    Cotton,
    Felt,
    Star,
    Paper,
}

impl Stuff {
    const ALL: [Self; 4] = [Self::Cotton, Self::Felt, Self::Star, Self::Paper];

    /// How many there are at once. The oldest one goes when another is needed.
    fn count(self) -> usize {
        match self {
            Self::Cotton => 96,
            Self::Felt => 56,
            Self::Star => 24,
            Self::Paper => 72,
        }
    }

    /// Seconds before it is gone.
    fn lasts(self) -> f32 {
        match self {
            Self::Cotton => 0.55,
            Self::Felt => 0.5,
            Self::Star => 0.6,
            Self::Paper => 2.2,
        }
    }

    /// How much the air slows it, for each second.
    fn drag(self) -> f32 {
        match self {
            Self::Cotton => 5.0,
            Self::Felt => 1.0,
            Self::Star => 2.5,
            Self::Paper => 2.8,
        }
    }

    /// The speed it falls at in the end, in metres per second. Cotton rises.
    fn falls(self) -> f32 {
        match self {
            Self::Cotton => -0.5,
            Self::Felt => 10.0,
            Self::Star => 3.0,
            Self::Paper => 2.6,
        }
    }

    /// From 0 to 1 and back, for an `age` from 0 to 1. Nothing is ever half transparent, it shrinks.
    fn size(self, age: f32) -> f32 {
        let grows = match self {
            Self::Cotton => 0.35,
            Self::Felt | Self::Star | Self::Paper => 0.08,
        };
        let shrinks = match self {
            Self::Cotton | Self::Star => 0.45,
            Self::Felt | Self::Paper => 0.8,
        };
        if age < grows {
            0.4 + 0.6 * age / grows
        } else {
            1.0 - ((age - shrinks) / (1.0 - shrinks)).max(0.0)
        }
    }

    /// One for each colour.
    fn shapes(self, dress: &Dress) -> Vec<Mesh> {
        match self {
            Self::Cotton => {
                let tuft = |x, y, z, radius: f32| {
                    let ball = Sphere::new(radius).mesh().ico(1).ok()?;
                    Some(ball.translated_by(Vec3::new(x, y, z)))
                };
                let tufts = [
                    tuft(0.0, 0.0, 0.0, 0.2),
                    tuft(0.15, 0.05, 0.04, 0.13),
                    tuft(-0.1, 0.09, -0.1, 0.14),
                ];
                let tufts = tufts.into_iter().flatten();
                let white = (dress.kerbs[1].0, Matter::Felt);
                vec![join(tufts.map(|ball| coated(ball, white)))]
            }
            Self::Felt => dress
                .verge
                .map(|coat| coated(Cuboid::new(0.13, 0.05, 0.1).into(), coat))
                .into(),
            Self::Star => vec![star((BRASS, Matter::Lacquer))],
            Self::Paper => [0, 2, 4, 6]
                .map(|n| (dress.paints[n], Matter::Card))
                .map(|coat| coated(Cuboid::new(0.2, 0.012, 0.13).into(), coat))
                .into(),
        }
    }
}

fn star(coat: Coat) -> Mesh {
    let point = Triangle2d::new(
        Vec2::new(0.0, 0.24),
        Vec2::new(-0.085, -0.03),
        Vec2::new(0.085, -0.03),
    );
    join((0..5).map(|n| {
        let turned = Quat::from_rotation_z(n as f32 / 5.0 * TAU);
        coated(
            Mesh::from(Extrusion::new(point, 0.05)).rotated_by(turned),
            coat,
        )
    }))
}

/// One thing in the air, from the moment it was thrown.
#[derive(Clone, Copy, Debug)]
struct Flight {
    /// On the clock of the race.
    since: f32,
    from: Vec3,
    velocity: Vec3,
    /// Tells it apart from the others.
    seed: u32,
}

impl Flight {
    /// Slowed by the air, until it only falls.
    fn position(&self, stuff: Stuff, seconds: f32) -> Vec3 {
        let drag = stuff.drag();
        let gone = (1.0 - (-drag * seconds).exp()) / drag;
        self.from + self.velocity * gone + Vec3::NEG_Y * stuff.falls() * (seconds - gone)
    }

    fn pose(&self, stuff: Stuff, now: f32) -> Option<Transform> {
        let seconds = now - self.since;
        let age = seconds / stuff.lasts();
        if !(0.0..1.0).contains(&age) {
            return None;
        }
        let [x, y, z] = scatter(self.seed);
        let around = Vec3::new(x, y, z).normalize_or(Vec3::Y);
        let turns = match stuff {
            Stuff::Cotton => 1.0,
            Stuff::Felt | Stuff::Star => 9.0,
            Stuff::Paper => 6.0,
        };
        Some(
            Transform::from_translation(self.position(stuff, seconds))
                .with_rotation(Quat::from_axis_angle(around, x * TAU + turns * seconds))
                .with_scale(Vec3::splat(stuff.size(age) * (1.0 + 0.3 * y))),
        )
    }
}

/// Three numbers from -1 to 1.
fn scatter(seed: u32) -> [f32; 3] {
    let mut bits = seed;
    array::from_fn(|_| {
        bits = (bits ^ bits >> 15).wrapping_add(0x9e37_79b9);
        bits = bits.wrapping_mul(0x85eb_ca6b);
        bits ^= bits >> 13;
        (bits >> 8) as f32 / (1 << 23) as f32 - 1.0
    })
}

/// The flights of one stuff.
#[derive(Debug)]
struct Pool {
    flights: Vec<Option<Flight>>,
    next: usize,
}

impl Pool {
    fn new(stuff: Stuff) -> Self {
        Self {
            flights: vec![None; stuff.count()],
            next: 0,
        }
    }

    fn throw(&mut self, flight: Flight) {
        self.flights[self.next] = Some(flight);
        self.next = (self.next + 1) % self.flights.len();
    }
}

/// What a kart was doing when it was last seen.
#[derive(Clone, Copy, Debug)]
struct Before {
    airborne_since: Option<u32>,
    has_finished: bool,
}

/// Everything in the air, in the race that is drawn.
#[derive(Debug, Resource)]
pub(crate) struct Effects {
    pools: [Pool; Stuff::ALL.len()],
    tick: u32,
    karts: Vec<Before>,
    /// When each kart last made stars.
    struck: Vec<Option<u32>>,
    thrown: u32,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            pools: Stuff::ALL.map(Pool::new),
            tick: 0,
            karts: Vec::new(),
            struck: Vec::new(),
            thrown: 0,
        }
    }
}

impl Effects {
    fn throw(&mut self, stuff: Stuff, since: f32, from: Vec3, velocity: Vec3) {
        self.thrown = self.thrown.wrapping_add(1);
        let flight = Flight {
            since,
            from,
            velocity,
            seed: self.thrown,
        };
        self.pools[stuff as usize].throw(flight);
    }

    /// In every direction around a kart, which takes them along for a moment.
    fn burst(&mut self, stuff: Stuff, count: usize, since: f32, from: Vec3, along: Vec3) {
        let (up, out) = match stuff {
            Stuff::Cotton | Stuff::Felt => (0.8, 5.0),
            Stuff::Star => (3.5, 3.5),
            Stuff::Paper => (9.0, 6.0),
        };
        for n in 0..count {
            let [turn, more, _] = scatter(self.thrown.wrapping_mul(31));
            let angle = (n as f32 + 0.4 * turn) / count as f32 * TAU;
            let out = Vec3::new(angle.cos(), 0.0, angle.sin()) * out * (1.0 + 0.4 * more);
            let velocity = along * CARRIED + out + Vec3::Y * up * (1.0 + 0.3 * turn);
            self.throw(stuff, since, from, velocity);
        }
    }

    /// What karts throw from one tick to another.
    fn follow(&mut self, race: &Race, events: impl Iterator<Item = Event>) {
        let now = race.tick().count();
        if now < self.tick || now - self.tick > LEAP || self.karts.len() != race.grid().get() {
            let karts = race.karts().map(|(_, kart)| before(kart, now, None));
            *self = Self {
                karts: karts.collect(),
                struck: vec![None; race.grid().get()],
                tick: now,
                ..Self::default()
            };
            return;
        }
        for event in events {
            self.strike(race, event);
        }
        let passes = |every| self.tick / every != now / every;
        let (cotton, felt) = (passes(COTTON_EVERY), passes(FELT_EVERY));
        let clock = race.clock();
        for (id, kart) in race.karts() {
            let body = kart.body();
            let earlier = self.karts[id.index()];
            let side = if self.thrown.is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            if cotton && matches!(kart.motion(), Motion::Drifting { .. }) {
                let wheel = WHEEL * Vec3::new(side, 1.0, 1.0);
                let from = body.position + body.orientation * wheel;
                self.throw(Stuff::Cotton, clock, from, body.velocity * 0.35 + Vec3::Y);
            }
            if felt && body.speed() > TEARS {
                self.tear(race, id, side);
            }
            let after = before(kart, now, earlier.airborne_since);
            let flew = earlier.airborne_since.map_or(0, |since| now - since);
            let is_down = !matches!(
                kart.motion(),
                Motion::Airborne { .. } | Motion::Respawning { .. }
            );
            if flew > JUMP && is_down {
                let ground = body.position + 0.1 * Vec3::Y;
                self.burst(Stuff::Cotton, 10, clock, ground, body.velocity);
            }
            if after.has_finished && !earlier.has_finished {
                let above = body.position + 1.6 * Vec3::Y;
                self.burst(Stuff::Paper, 24, clock, above, body.velocity);
            }
            self.karts[id.index()] = after;
        }
        self.tick = now;
    }

    /// The wheels of one side at a time.
    fn tear(&mut self, race: &Race, id: KartId, side: f32) {
        let Some(forces) = race.forces(id, input::DriveInput::default()) else {
            return;
        };
        let away = forces.right * side;
        let torn = forces.wheels.into_iter().flatten().find(|wheel| {
            let middle = race.kart(id).map_or(wheel.at, |kart| kart.body().position);
            wheel.ground == sim::Ground::Verge && (wheel.at - middle).dot(away) > 0.0
        });
        if let (Some(wheel), Some(kart)) = (torn, race.kart(id)) {
            let velocity = kart.body().velocity * 0.3 + away * 1.5 + 3.5 * Vec3::Y;
            self.throw(Stuff::Felt, race.clock(), wheel.at, velocity);
        }
    }

    fn strike(&mut self, race: &Race, event: Event) {
        let place = |id| race.kart(id).map(|kart| *kart.body());
        let (karts, speed, at, along) = match event {
            Event::Contact { karts, speed, .. } => {
                let [Some(one), Some(other)] = karts.map(place) else {
                    return;
                };
                let along = one.velocity.midpoint(other.velocity);
                (karts, speed, one.position.midpoint(other.position), along)
            }
            Event::Kart(kart, KartEvent::Struck(speed)) => {
                let Some(body) = place(kart) else { return };
                (
                    [kart; 2],
                    speed,
                    body.position + body.facing(),
                    body.velocity,
                )
            }
            Event::Kart(..) => return,
        };
        let now = race.tick().count();
        let is_held = |kart: KartId| {
            let last = self.struck.get(kart.index()).copied().flatten();
            // The network can tell of an earlier tick.
            last.is_some_and(|last| now < last + HOLD)
        };
        if speed < HARD || karts.into_iter().any(is_held) {
            return;
        }
        for kart in karts {
            if let Some(last) = self.struck.get_mut(kart.index()) {
                *last = Some(now);
            }
        }
        let count = 4 + (speed / 3.0).min(4.0) as usize;
        self.burst(Stuff::Star, count, race.clock(), at + 0.7 * Vec3::Y, along);
    }
}

fn before(kart: &Kart, now: u32, airborne_since: Option<u32>) -> Before {
    Before {
        airborne_since: matches!(kart.motion(), Motion::Airborne { .. })
            .then(|| airborne_since.unwrap_or(now)),
        has_finished: kart.finished().is_some(),
    }
}

/// Shows one flight of a pool, if there is one.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Piece {
    stuff: Stuff,
    place: usize,
}

/// The shapes of each stuff, one for each of its colours.
pub(super) struct Thrown([Vec<Mesh>; Stuff::ALL.len()]);

impl Thrown {
    pub(super) fn new(dress: &Dress) -> Self {
        Self(Stuff::ALL.map(|stuff| stuff.shapes(dress)))
    }

    /// All the pieces, hidden until something is thrown.
    pub(super) fn pieces(
        self,
        mut keep: impl FnMut(Mesh) -> Handle<Mesh>,
    ) -> Vec<(Piece, Mesh3d, Visibility)> {
        let mut pieces = Vec::new();
        for (stuff, shapes) in Stuff::ALL.into_iter().zip(self.0) {
            let shapes: Vec<_> = shapes.into_iter().map(&mut keep).collect();
            let hung = shapes.iter().cycle().take(stuff.count()).enumerate();
            pieces.extend(hung.map(|(place, shape)| {
                let piece = Piece { stuff, place };
                (piece, Mesh3d(shape.clone()), Visibility::Hidden)
            }));
        }
        pieces
    }
}

pub(crate) fn throw(
    on_screen: OnScreen,
    fixed: Res<Time<Fixed>>,
    mut happened: MessageReader<Happened>,
    mut effects: ResMut<Effects>,
    mut pieces: Query<(&Piece, &mut Transform, &mut Visibility)>,
) {
    let events = happened.read().map(|happened| happened.event);
    let Some(seen) = on_screen.seen() else { return };
    let race = seen.race();
    effects.follow(race, events);
    let now = race.clock() + (fixed.overstep_fraction() - 1.0) / TICKS_PER_SECOND as f32;
    for (piece, mut at, mut shown) in &mut pieces {
        let flight = effects.pools[piece.stuff as usize].flights[piece.place];
        let pose = flight.and_then(|flight| flight.pose(piece.stuff, now));
        shown.set_if_neq(shown_if(pose.is_some()));
        if let Some(pose) = pose {
            *at = pose;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::lobby::demo::tests::HOUSE;
    use replay::Setup;
    use sim::{GridSize, Tuning};

    fn setup(karts: usize) -> Setup {
        Setup::new(HOUSE, GridSize::new(karts).unwrap(), Tuning::default()).unwrap()
    }

    fn count(effects: &Effects, stuff: Stuff) -> usize {
        let flights = &effects.pools[stuff as usize].flights;
        flights.iter().flatten().count()
    }

    fn drive(race: &mut Race, effects: &mut Effects) {
        let inputs = bots::complete(race, &vec![None; race.grid().get()]);
        let events = race.step(|id| inputs[id.index()]);
        effects.follow(race, events.into_iter());
    }

    #[test]
    fn what_is_thrown_shrinks_and_goes() {
        for stuff in Stuff::ALL {
            let flight = Flight {
                since: 2.0,
                from: Vec3::X,
                velocity: 3.0 * Vec3::Y,
                seed: 5,
            };
            let at = |seconds| flight.pose(stuff, 2.0 + seconds);
            assert!(at(-0.01).is_none() && at(stuff.lasts() * 1.001).is_none());
            assert_eq!(at(0.0).unwrap().translation, Vec3::X);
            assert!(at(0.05).unwrap().translation.y > 0.0);
            let end = at(stuff.lasts() * 0.999).unwrap();
            assert!(end.scale.x < 0.02, "{stuff:?} {end:?}");
            let slowly = flight.position(stuff, 60.0) - flight.position(stuff, 59.0);
            assert!((slowly.y + stuff.falls()).abs() < 0.01, "{stuff:?}");
        }
    }

    #[test]
    fn a_lap_throws_cotton_and_the_finish_throws_paper() {
        let mut race = setup(2).race();
        let mut effects = Effects::default();
        let mut has_drifted = false;
        while race.karts().all(|(_, kart)| kart.finished().is_none()) {
            assert_eq!(count(&effects, Stuff::Paper), 0);
            drive(&mut race, &mut effects);
            has_drifted |= race
                .karts()
                .any(|(_, kart)| matches!(kart.motion(), Motion::Drifting { .. }));
            assert!(race.clock() < 400.0, "nobody finishes");
        }
        assert_eq!(count(&effects, Stuff::Cotton) > 0, has_drifted);
        assert_eq!(count(&effects, Stuff::Paper), 24);
        drive(&mut race, &mut effects);
        assert_eq!(count(&effects, Stuff::Paper), 24);
    }

    #[test]
    fn a_hard_contact_makes_stars_once() {
        let race = setup(2).race();
        let mut effects = Effects::default();
        effects.follow(&race, std::iter::empty());
        let karts: Vec<_> = race.grid().karts().collect();
        let hit = |speed| Event::Contact {
            karts: [karts[0], karts[1]],
            normal: Vec3::X,
            speed,
        };
        effects.follow(&race, [hit(1.0)].into_iter());
        assert_eq!(count(&effects, Stuff::Star), 0);
        let wall = Event::Kart(karts[0], KartEvent::Struck(9.0));
        effects.follow(&race, [hit(6.0), hit(6.0), wall].into_iter());
        assert_eq!(count(&effects, Stuff::Star), 6);
    }

    #[test]
    fn a_race_that_goes_back_has_nothing_in_the_air() {
        let mut race = setup(1).race();
        let start = race.snapshot();
        let mut effects = Effects::default();
        (0..50).for_each(|_| drive(&mut race, &mut effects));
        effects.throw(Stuff::Star, race.clock(), Vec3::ZERO, Vec3::ZERO);
        race.restore(&start).unwrap();
        effects.follow(&race, std::iter::empty());
        assert_eq!(count(&effects, Stuff::Star), 0);
    }
}
