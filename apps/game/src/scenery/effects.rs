//! What karts throw around them: smoke and sparks in a drift, felt torn from the verge, stars from a
//! hit and paper at the finish. It follows the race that is drawn and never changes it.

use std::array;
use std::f32::consts::TAU;

use bevy::mesh::MeshTag;
use bevy::prelude::*;
use sim::{Body, Boost, Event, Kart, KartEvent, KartId, Motion, Race, Slot, TICKS_PER_SECOND};

use super::{Coat, Dress, coated, join, shown_if};
use crate::dress::BRASS;
use crate::matter::Matter;
use crate::on_screen::OnScreen;
use crate::particles::{self, Heat, Paint, Particles, Traits};
use crate::race::Happened;

/// Ticks that a slow frame may catch up. Beyond, the race was moved by hand.
const LEAP: u32 = 60;
/// Ticks between two puffs of smoke behind a kart that drifts.
const SMOKE_EVERY: u32 = 2;
/// The same once the drift burns, which would hide the light otherwise.
const THIN_SMOKE_EVERY: u32 = 5;
/// Ticks between two lights at each wheel that burns. Each one is there for twice as long.
const GLOW_EVERY: u32 = 4;
/// The same for the felt of the verge.
const FELT_EVERY: u32 = 4;
/// Slower wheels tear nothing off, in metres per second.
const TEARS: f32 = 5.0;
/// A shorter jump lands without smoke, in ticks.
const JUMP: u32 = 30;
/// Slower contacts make no star, in metres per second.
const HARD: f32 = 2.5;
/// Ticks before a kart that stays against something makes stars again.
const HOLD: u32 = 40;
/// Share of the speed of its kart that what bursts keeps.
const CARRIED: f32 = 0.9;
/// Seconds of its flight that a spark is as long as.
const STREAK: f32 = 0.03;
/// How many puffs and sparks there are at once.
const FUMES: usize = 1536;
/// Where the wheels behind touch the ground, from the middle of a kart.
const WHEEL: Vec3 = Vec3::new(0.72, 0.12, 1.12);

/// How the air carries something.
trait Flies: Copy {
    /// Seconds before it is gone.
    fn lasts(self) -> f32;

    /// How much the air slows it, for each second.
    fn drag(self) -> f32;

    /// The speed it falls at in the end, in metres per second. Smoke rises.
    fn falls(self) -> f32;
}

/// What is solid, and shrinks before it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stuff {
    Felt,
    Star,
    Paper,
}

impl Flies for Stuff {
    fn lasts(self) -> f32 {
        match self {
            Self::Felt => 0.5,
            Self::Star => 0.6,
            Self::Paper => 2.2,
        }
    }

    fn drag(self) -> f32 {
        match self {
            Self::Felt => 1.0,
            Self::Star => 2.5,
            Self::Paper => 2.8,
        }
    }

    fn falls(self) -> f32 {
        match self {
            Self::Felt => 10.0,
            Self::Star => 3.0,
            Self::Paper => 2.6,
        }
    }
}

impl Stuff {
    const ALL: [Self; 3] = [Self::Felt, Self::Star, Self::Paper];

    /// How many there are at once. The oldest one goes when another is needed.
    fn count(self) -> usize {
        match self {
            Self::Felt => 56,
            Self::Star => 24,
            Self::Paper => 72,
        }
    }

    /// From 0 to 1 and back, for an `age` from 0 to 1. Nothing is ever half transparent, it shrinks.
    fn size(self, age: f32) -> f32 {
        const GROWS: f32 = 0.08;
        let shrinks = match self {
            Self::Star => 0.45,
            Self::Felt | Self::Paper => 0.8,
        };
        if age < GROWS {
            0.4 + 0.6 * age / GROWS
        } else {
            1.0 - ((age - shrinks) / (1.0 - shrinks)).max(0.0)
        }
    }

    /// One for each colour.
    fn shapes(self, dress: &Dress) -> Vec<Mesh> {
        match self {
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

/// What comes off the wheels behind.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fume {
    /// In the light of its kart.
    Smoke(KartId),
    /// `beside` is the velocity of its kart, which it is seen from.
    Spark { heat: Heat, beside: Vec3 },
    /// Goes this way from the wheel, and this far.
    Bolt { heat: Heat, reach: Vec3 },
    /// This large, in metres.
    Glow { heat: Heat, radius: f32 },
}

impl Flies for Fume {
    fn lasts(self) -> f32 {
        match self {
            Self::Smoke(_) => 0.9,
            Self::Spark { heat, .. } => match heat {
                Heat::White => 0.2,
                Heat::Blue => 0.24,
                Heat::Orange => 0.3,
            },
            Self::Bolt { .. } => 0.07,
            Self::Glow { .. } => 2.0 * GLOW_EVERY as f32 / TICKS_PER_SECOND as f32,
        }
    }

    fn drag(self) -> f32 {
        match self {
            Self::Smoke(_) => 3.0,
            Self::Spark { .. } => 2.5,
            // They stay with their kart.
            Self::Bolt { .. } | Self::Glow { .. } => 0.01,
        }
    }

    fn falls(self) -> f32 {
        match self {
            Self::Smoke(_) => -0.7,
            Self::Spark { .. } => 4.0,
            Self::Bolt { .. } | Self::Glow { .. } => 0.0,
        }
    }
}

impl Fume {
    fn paint(self) -> Paint {
        match self {
            Self::Smoke(kart) => Paint::Smoke(kart),
            Self::Spark { heat, .. } => Paint::Spark(heat),
            Self::Bolt { heat, .. } => Paint::Bolt(heat),
            Self::Glow { heat, .. } => Paint::Glow(heat),
        }
    }
}

/// What a drift makes, more and more of it. Each is how many, then in how many ticks.
struct Fire {
    heat: Heat,
    sparks: (u32, u32),
    bolts: Option<(u32, u32)>,
    /// How large the light at each wheel is, in metres.
    glow: Option<f32>,
    smoke: (u32, u32),
}

impl Fire {
    fn of(charge: Option<Boost>) -> Self {
        match charge {
            None => Self {
                heat: Heat::White,
                sparks: (1, 5),
                bolts: None,
                glow: None,
                smoke: (1, SMOKE_EVERY),
            },
            Some(Boost::Small) => Self {
                heat: Heat::Blue,
                sparks: (3, 2),
                bolts: Some((1, 3)),
                glow: Some(0.6),
                smoke: (1, THIN_SMOKE_EVERY),
            },
            Some(Boost::Large) => Self {
                heat: Heat::Orange,
                sparks: (3, 1),
                bolts: Some((1, 2)),
                glow: Some(0.85),
                smoke: (1, THIN_SMOKE_EVERY),
            },
        }
    }
}

/// One thing in the air, from the moment it was thrown.
#[derive(Clone, Copy, Debug)]
struct Flight<Kind> {
    kind: Kind,
    /// On the clock of the race.
    since: f32,
    from: Vec3,
    velocity: Vec3,
    /// Tells it apart from the others.
    seed: u32,
}

impl<Kind: Flies> Flight<Kind> {
    /// From 0 to 1, while it is in the air.
    fn age(&self, now: f32) -> Option<f32> {
        let age = (now - self.since) / self.kind.lasts();
        (0.0..1.0).contains(&age).then_some(age)
    }

    /// What the air leaves of the speed it had, from 1 to 0.
    fn left(&self, now: f32) -> f32 {
        (-self.kind.drag() * (now - self.since)).exp()
    }

    /// Slowed by the air, until it only falls.
    fn position(&self, now: f32) -> Vec3 {
        let gone = (1.0 - self.left(now)) / self.kind.drag();
        let fallen = self.kind.falls() * (now - self.since - gone);
        self.from + self.velocity * gone + Vec3::NEG_Y * fallen
    }

    fn velocity(&self, now: f32) -> Vec3 {
        let left = self.left(now);
        self.velocity * left + Vec3::NEG_Y * self.kind.falls() * (1.0 - left)
    }
}

impl Flight<Stuff> {
    fn pose(&self, now: f32) -> Option<Transform> {
        let age = self.age(now)?;
        let [x, y, z] = scatter(self.seed);
        let around = Vec3::new(x, y, z).normalize_or(Vec3::Y);
        let turns = match self.kind {
            Stuff::Felt | Stuff::Star => 9.0,
            Stuff::Paper => 6.0,
        };
        let turned = x * TAU + turns * (now - self.since);
        Some(
            Transform::from_translation(self.position(now))
                .with_rotation(Quat::from_axis_angle(around, turned))
                .with_scale(Vec3::splat(self.kind.size(age) * (1.0 + 0.3 * y))),
        )
    }
}

impl Flight<Fume> {
    /// A puff is as large as its scale, and a spark lies along the first axis.
    fn pose(&self, now: f32) -> Option<(Transform, f32)> {
        let age = self.age(now)?;
        let at = Transform::from_translation(self.position(now));
        let at = match self.kind {
            Fume::Smoke(_) => {
                let [more, ..] = scatter(self.seed);
                let grown = 1.0 - (1.0 - age).powi(2);
                at.with_scale(Vec3::splat(
                    0.35_f32.lerp(1.15, grown) * (1.0 + 0.25 * more),
                ))
            }
            Fume::Spark { beside, .. } => {
                let seen = self.velocity(now) - beside;
                let long = (seen.length() * STREAK).clamp(0.025, 0.5);
                along(at, seen.normalize_or(Vec3::Y), long, 0.022)
            }
            Fume::Bolt { reach, .. } => {
                let half = reach / 2.0;
                let at = Transform::from_translation(at.translation + half);
                along(at, half.normalize_or(Vec3::Y), half.length(), 0.2)
            }
            Fume::Glow { radius, .. } => {
                let [more, ..] = scatter(self.seed);
                at.with_scale(Vec3::splat(radius * (1.0 + 0.3 * more)))
            }
        };
        Some((at, age))
    }
}

/// Lies along its first axis, and is this wide.
fn along(at: Transform, way: Vec3, long: f32, wide: f32) -> Transform {
    at.with_rotation(Quat::from_rotation_arc(Vec3::X, way))
        .with_scale(Vec3::new(long, wide, wide))
}

/// Three numbers from -1 to 1.
pub(super) fn scatter(seed: u32) -> [f32; 3] {
    let mut bits = seed;
    array::from_fn(|_| {
        bits = (bits ^ bits >> 15).wrapping_add(0x9e37_79b9);
        bits = bits.wrapping_mul(0x85eb_ca6b);
        bits ^= bits >> 13;
        (bits >> 8) as f32 / (1 << 23) as f32 - 1.0
    })
}

/// Things in the air at the same time.
#[derive(Debug)]
struct Pool<Kind> {
    flights: Vec<Option<Flight<Kind>>>,
    next: usize,
}

impl<Kind: Copy> Pool<Kind> {
    fn new(count: usize) -> Self {
        Self {
            flights: vec![None; count],
            next: 0,
        }
    }

    fn throw(&mut self, flight: Flight<Kind>) {
        self.flights[self.next] = Some(flight);
        self.next = (self.next + 1) % self.flights.len();
    }
}

/// The wheels of a drifting kart that burn.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ember {
    pub(crate) at: [Vec3; 2],
    pub(crate) heat: Option<Boost>,
}

/// What a kart was doing when it was last seen.
#[derive(Clone, Copy, Debug)]
struct Before {
    airborne_since: Option<u32>,
    has_finished: bool,
    /// Whether it has found nothing yet.
    is_empty: bool,
    has_bubble: bool,
    is_spun_out: bool,
    ember: Option<Ember>,
}

/// Everything in the air, in the race that is drawn.
#[derive(Debug, Resource)]
pub(crate) struct Effects {
    solids: [Pool<Stuff>; Stuff::ALL.len()],
    fumes: Pool<Fume>,
    tick: u32,
    karts: Vec<Before>,
    /// When each kart last made stars.
    struck: Vec<Option<u32>>,
    thrown: u32,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            solids: Stuff::ALL.map(|stuff| Pool::new(stuff.count())),
            fumes: Pool::new(FUMES),
            tick: 0,
            karts: Vec::new(),
            struck: Vec::new(),
            thrown: 0,
        }
    }
}

impl Effects {
    fn flight<Kind>(&mut self, kind: Kind, since: f32, from: Vec3, velocity: Vec3) -> Flight<Kind> {
        self.thrown = self.thrown.wrapping_add(1);
        Flight {
            kind,
            since,
            from,
            velocity,
            seed: self.thrown,
        }
    }

    fn throw(&mut self, stuff: Stuff, since: f32, from: Vec3, velocity: Vec3) {
        let flight = self.flight(stuff, since, from, velocity);
        self.solids[stuff as usize].throw(flight);
    }

    fn blow(&mut self, fume: Fume, since: f32, from: Vec3, velocity: Vec3) {
        let flight = self.flight(fume, since, from, velocity);
        self.fumes.throw(flight);
    }

    /// In every direction around a kart, which takes them along for a moment.
    fn burst(&mut self, stuff: Stuff, count: usize, since: f32, from: Vec3, along: Vec3) {
        let (up, out) = match stuff {
            Stuff::Felt => (0.8, 5.0),
            Stuff::Star => (3.5, 3.5),
            Stuff::Paper => (9.0, 6.0),
        };
        for velocity in self.ring(count, up, out) {
            self.throw(stuff, since, from, along * CARRIED + velocity);
        }
    }

    /// Velocities all around, `up` and `out` more or less.
    fn ring(&self, count: usize, up: f32, out: f32) -> impl Iterator<Item = Vec3> + use<> {
        let first = self.thrown;
        (0..count).map(move |n| {
            let [turn, more, _] = scatter(first.wrapping_add(n as u32).wrapping_mul(31));
            let angle = (n as f32 + 0.4 * turn) / count as f32 * TAU;
            Vec3::new(angle.cos(), 0.0, angle.sin()) * out * (1.0 + 0.4 * more)
                + Vec3::Y * up * (1.0 + 0.3 * turn)
        })
    }

    /// The wheels that burn, one place for each side of each kart that drifts.
    pub(crate) fn embers(&self) -> impl Iterator<Item = Ember> {
        self.karts.iter().filter_map(|kart| kart.ember)
    }

    /// Sparks and smoke come off the wheels behind, a side after the other, and lightning around
    /// both.
    fn burn(&mut self, race: &Race, id: KartId, ember: Ember) {
        let Some(kart) = race.kart(id) else { return };
        let (now, body) = (race.tick().count(), *kart.body());
        let (clock, then) = (race.clock(), self.tick);
        let passes = |(count, every): (u32, u32)| count * (now / every - then / every);
        let fire = Fire::of(ember.heat);
        let puffs = passes(fire.smoke);
        for n in 0..puffs {
            let [aside, up, along] = scatter(self.thrown.wrapping_mul(17));
            let from = ember.at[(now / fire.smoke.1 + n) as usize % 2];
            let velocity = body.velocity * (0.35 + 0.1 * along)
                + body.orientation * Vec3::new(0.9 * aside, 0.7 + 0.5 * up, 0.0);
            self.blow(Fume::Smoke(id), clock, from, velocity);
        }
        let sparks = passes(fire.sparks);
        let elapsed = (now - then) as f32 / TICKS_PER_SECOND as f32;
        for n in 0..sparks {
            let ago = elapsed * n as f32 / sparks as f32;
            let from = ember.at[(now + n) as usize % 2] - body.velocity * ago;
            self.spit(&body, fire.heat, clock - ago, from);
        }
        for n in 0..fire.bolts.map_or(0, passes) {
            let [aside, up, back] = scatter(self.thrown.wrapping_mul(23));
            let reach = Vec3::new(1.2 * aside, 0.3 + 0.3 * up, 0.4 + 0.6 * back);
            let bolt = Fume::Bolt {
                heat: fire.heat,
                reach: body.orientation * reach,
            };
            let from = ember.at[(now / 2 + n) as usize % 2];
            self.blow(bolt, clock, from, body.velocity);
        }
        if let Some(radius) = fire.glow
            && passes((1, GLOW_EVERY)) > 0
        {
            for from in ember.at {
                let heat = fire.heat;
                self.blow(Fume::Glow { heat, radius }, clock, from, body.velocity);
            }
        }
    }

    /// One spark in every direction above the road, more behind. Few go far, and the others stay
    /// around the wheel.
    fn spit(&mut self, body: &Body, heat: Heat, since: f32, from: Vec3) {
        let [aside, up, back] = scatter(self.thrown.wrapping_mul(31));
        let [luck, ..] = scatter(self.thrown.wrapping_mul(47));
        let force = 2.5 + 9.0 * (0.5 + 0.5 * luck).powi(3);
        let away = Vec3::new(aside, 0.45 + 0.4 * up, 0.35 + 0.7 * back) * force;
        let velocity = body.velocity * 0.85 + body.orientation * away;
        let beside = body.velocity;
        self.blow(Fume::Spark { heat, beside }, since, from, velocity);
    }

    /// When the drift gets worth more.
    fn flash(&mut self, race: &Race, id: KartId, ember: Ember) {
        let Some(kart) = race.kart(id) else { return };
        let (body, clock) = (*kart.body(), race.clock());
        let heat = Fire::of(ember.heat).heat;
        for from in ember.at {
            for _ in 0..12 {
                self.spit(&body, heat, clock, from);
            }
            let radius = 1.5;
            self.blow(Fume::Glow { heat, radius }, clock, from, body.velocity);
        }
    }

    /// What karts throw from one tick to another.
    fn follow(&mut self, race: &Race, events: impl Iterator<Item = Event>) {
        let now = race.tick().count();
        if now < self.tick || now - self.tick > LEAP || self.karts.len() != race.grid().get() {
            let karts = race.karts().map(|(id, kart)| before(race, id, kart, None));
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
        let tears = self.tick / FELT_EVERY != now / FELT_EVERY;
        let clock = race.clock();
        for (id, kart) in race.karts() {
            let body = kart.body();
            let earlier = self.karts[id.index()];
            let side = if self.thrown.is_multiple_of(2) {
                1.0
            } else {
                -1.0
            };
            if tears && body.speed() > TEARS {
                self.tear(race, id, side);
            }
            let after = before(race, id, kart, earlier.airborne_since);
            if let Some(ember) = after.ember {
                self.burn(race, id, ember);
                let had = earlier.ember.and_then(|ember| ember.heat);
                if ember.heat.is_some() && ember.heat != had {
                    self.flash(race, id, ember);
                }
            }
            let flew = earlier.airborne_since.map_or(0, |since| now - since);
            let is_down = !matches!(
                kart.motion(),
                Motion::Airborne { .. } | Motion::Respawning { .. }
            );
            if flew > JUMP && is_down {
                let ground = body.position + 0.1 * Vec3::Y;
                for velocity in self.ring(10, 0.8, 5.0) {
                    let velocity = body.velocity * CARRIED + velocity;
                    self.blow(Fume::Smoke(id), clock, ground, velocity);
                }
            }
            if after.has_finished && !earlier.has_finished {
                let above = body.position + 1.6 * Vec3::Y;
                self.burst(Stuff::Paper, 24, clock, above, body.velocity);
            }
            let middle = body.position + 0.7 * Vec3::Y;
            if earlier.is_empty && matches!(kart.bag.slot, Slot::Drawing { .. }) {
                self.burst(Stuff::Paper, 10, clock, middle, body.velocity);
            }
            if after.is_spun_out && !earlier.is_spun_out {
                self.burst(Stuff::Star, 8, clock, middle, body.velocity);
            }
            if earlier.has_bubble && !after.has_bubble {
                self.pop(clock, middle, body.velocity);
            }
            self.karts[id.index()] = after;
        }
        self.tick = now;
    }

    /// Drops from the skin of a bubble.
    fn pop(&mut self, since: f32, middle: Vec3, along: Vec3) {
        for velocity in self.ring(18, 1.5, 4.0) {
            let drop = Fume::Spark {
                heat: Heat::White,
                beside: along,
            };
            let from = middle + velocity.normalize_or(Vec3::Y);
            self.blow(drop, since, from, along + velocity);
        }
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

fn before(race: &Race, id: KartId, kart: &Kart, airborne_since: Option<u32>) -> Before {
    let now = race.tick().count();
    let ember = match kart.motion() {
        Motion::Drifting { charge, .. } => {
            let body = kart.body();
            Some(Ember {
                at: [1.0, -1.0].map(|side| {
                    let wheel = WHEEL * Vec3::new(side, 1.0, 1.0);
                    body.position + body.orientation * wheel
                }),
                heat: charge.boost(race.tuning_of(id)),
            })
        }
        _ => None,
    };
    Before {
        ember,
        airborne_since: matches!(kart.motion(), Motion::Airborne { .. })
            .then(|| airborne_since.unwrap_or(now)),
        has_finished: kart.finished().is_some(),
        is_empty: kart.bag.slot == Slot::Empty,
        has_bubble: kart.has_bubble(race.tick()),
        is_spun_out: matches!(kart.motion(), Motion::SpunOut { .. }),
    }
}

/// Shows one solid thing, if there is one in this place of its pool.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Piece {
    stuff: Stuff,
    place: usize,
}

/// The same for a puff or a spark.
#[derive(Clone, Copy, Component, Debug)]
pub(crate) struct Wisp(usize);

/// All of them, hidden like the pieces.
pub(super) fn wisps(
    square: Handle<Mesh>,
    paint: Handle<Particles>,
) -> impl Iterator<Item = impl Bundle> {
    (0..FUMES).map(move |place| {
        let drawn = particles::drawn(square.clone(), paint.clone());
        (Wisp(place), drawn, Visibility::Hidden)
    })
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
    mut wisps: Query<(&Wisp, &mut Transform, &mut MeshTag, &mut Visibility), Without<Piece>>,
) {
    let events = happened.read().map(|happened| happened.event);
    let Some(seen) = on_screen.seen() else { return };
    let race = seen.race();
    effects.follow(race, events);
    let now = race.clock() + (fixed.overstep_fraction() - 1.0) / TICKS_PER_SECOND as f32;
    for (piece, mut at, mut shown) in &mut pieces {
        let flight = effects.solids[piece.stuff as usize].flights[piece.place];
        let pose = flight.and_then(|flight| flight.pose(now));
        shown.set_if_neq(shown_if(pose.is_some()));
        if let Some(pose) = pose {
            *at = pose;
        }
    }
    for (wisp, mut at, mut tag, mut shown) in &mut wisps {
        let drawn = effects.fumes.flights[wisp.0]
            .and_then(|flight| flight.pose(now).map(|pose| (flight, pose)));
        shown.set_if_neq(shown_if(drawn.is_some()));
        if let Some((flight, (pose, age))) = drawn {
            *at = pose;
            *tag = MeshTag::from(Traits {
                paint: flight.kind.paint(),
                age,
                seed: scatter(flight.seed)[2].to_bits() as u8,
            });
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
        Setup::new(
            HOUSE,
            GridSize::new(karts).unwrap(),
            Tuning::default(),
            sim::Items::PutAway,
        )
        .unwrap()
    }

    fn count(effects: &Effects, stuff: Stuff) -> usize {
        let flights = &effects.solids[stuff as usize].flights;
        flights.iter().flatten().count()
    }

    fn smoke(effects: &Effects) -> usize {
        let flights = effects.fumes.flights.iter().flatten();
        let puffs = flights.filter(|flight| matches!(flight.kind, Fume::Smoke(_)));
        puffs.count()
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
                kind: stuff,
                since: 2.0,
                from: Vec3::X,
                velocity: 3.0 * Vec3::Y,
                seed: 5,
            };
            let at = |seconds| flight.pose(2.0 + seconds);
            assert!(at(-0.01).is_none() && at(stuff.lasts() * 1.001).is_none());
            assert_eq!(at(0.0).unwrap().translation, Vec3::X);
            assert!(at(0.05).unwrap().translation.y > 0.0);
            let end = at(stuff.lasts() * 0.999).unwrap();
            assert!(end.scale.x < 0.02, "{stuff:?} {end:?}");
            let slowly = flight.position(60.0) - flight.position(59.0);
            assert!((slowly.y + stuff.falls()).abs() < 0.01, "{stuff:?}");
            assert!(
                (flight.velocity(60.0) - slowly).length() < 0.01,
                "{stuff:?}"
            );
        }
    }

    #[test]
    fn a_drift_makes_more_and_more_sparks() {
        let mut race = setup(1).race();
        let id = race.grid().karts().next().unwrap();
        let boosts = [None, Some(Boost::Small), Some(Boost::Large)];
        let counts = boosts.map(|heat| {
            let mut effects = Effects::default();
            effects.follow(&race, std::iter::empty());
            for _ in 0..60 {
                race.step(|_| input::DriveInput::default());
                let at = [Vec3::ZERO; 2];
                effects.burn(&race, id, Ember { at, heat });
                effects.tick = race.tick().count();
            }
            assert!(smoke(&effects) >= 60 / THIN_SMOKE_EVERY as usize);
            effects.fumes.flights.iter().flatten().count() - smoke(&effects)
        });
        // Then with lightning, and a light at both wheels.
        assert_eq!(counts, [12, 90 + 20 + 30, 180 + 30 + 30]);
    }

    #[test]
    fn a_lap_throws_smoke_and_the_finish_throws_paper() {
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
        assert_eq!(smoke(&effects) > 0, has_drifted);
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
