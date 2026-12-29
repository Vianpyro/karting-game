use glam::Vec3;
use input::{Acceleration, Button, DriveInput, Pedal};
use serde::{Deserialize, Serialize};
use track::{Barrier, Sample, Spot, Track, Way};

use crate::body::Body;
use crate::chassis::Chassis;
use crate::event::{BoostCause, KartEvent};
use crate::fingerprint::Digest;
use crate::race::LAPS;
use crate::time::{STEP, Tick, ticks};
use crate::tuning::Tuning;
use crate::wheels::{self, Demand, Footing, Forces, Reach, Turning};

/// In seconds, above every duration of the tuning.
const LONGEST_WAIT: f32 = 20.0;
/// A kart has settled when it slides less than this, in metres per second.
const SETTLED: f32 = 1.0;
/// A kart that rubs the ground and goes slower than this despite its engine is caught on something,
/// in metres per second.
const HANGING: f32 = 1.0;
const MOST_LAPS: u32 = 10_000;
/// A slower kart touches a wall without a shock.
const BUMP: f32 = 1.0;
/// How far from a length of 1 an orientation may be.
const ROUNDING: f32 = 1e-3;

/// What a kart needs to know of the race during a tick.
#[derive(Clone, Copy)]
pub(crate) struct Moment<'a> {
    pub(crate) track: &'a Track,
    pub(crate) tuning: &'a Tuning,
    pub(crate) chassis: &'a Chassis,
    pub(crate) start: Tick,
    pub(crate) now: Tick,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    /// What goes to the right by this much, seen as going to this side, and the other way round.
    pub fn towards(self, right: f32) -> f32 {
        match self {
            Self::Left => -right,
            Self::Right => right,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Boost {
    Small,
    Large,
}

/// How long a drift has been held, in ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Charge(pub u32);

impl Charge {
    /// What releasing the drift now would give.
    pub fn boost(self, tuning: &Tuning) -> Option<Boost> {
        if self.0 >= ticks(tuning.large_charge) {
            Some(Boost::Large)
        } else if self.0 >= ticks(tuning.small_charge) {
            Some(Boost::Small)
        } else {
            None
        }
    }

    pub fn seconds(self) -> f32 {
        self.0 as f32 * STEP
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Motion {
    /// Waiting for the start, with the moment drift was pressed if it still is.
    OnGrid {
        pressed: Option<Tick>,
    },
    Rolling,
    Drifting {
        side: Side,
        charge: Charge,
    },
    /// It slides after a drift or a light contact, and its wheels catch it without tipping it.
    Settling,
    /// `left` is where the kart was last on the road.
    Airborne {
        left: Spot,
    },
    /// Unable to drive, its body on the ground and no wheel that the engine turns.
    Stranded {
        since: Tick,
    },
    Respawning {
        until: Tick,
    },
}

/// Where a kart is in the race. A later progress is greater.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Progress {
    /// Laps completed, -1 before the start line is first crossed.
    pub laps: i32,
    /// From the start line, on whichever road the kart is.
    pub distance: f32,
    pub way: Way,
}

impl Progress {
    pub fn spot(&self) -> Spot {
        Spot {
            distance: self.distance,
            way: self.way,
        }
    }

    /// The three parts of a stage count as laps.
    fn move_to(&mut self, Spot { distance, way }: Spot, track: &Track) {
        if let Some(done) = track.done(distance) {
            self.laps = ((done * LAPS as f32).floor() as i32).clamp(-1, LAPS);
        } else {
            let step = distance - self.distance;
            if step.abs() > track.length() / 2.0 {
                self.laps -= step.signum() as i32;
            }
        }
        self.distance = distance;
        self.way = way;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kart {
    pub body: Body,
    pub motion: Motion,
    pub progress: Progress,
    pub boost_until: Tick,
    /// Nothing tips the kart before.
    pub protected_until: Tick,
    pub finished: Option<Tick>,
}

impl Kart {
    pub(crate) fn on_grid(spot: &Sample, track: &Track) -> Self {
        Self {
            body: Body::at_rest(spot),
            motion: Motion::OnGrid { pressed: None },
            progress: Progress {
                laps: -1,
                distance: track.place(spot.position, track.start()).distance,
                way: Way::Lap,
            },
            boost_until: Tick::default(),
            protected_until: Tick::default(),
            finished: None,
        }
    }

    pub fn body(&self) -> &Body {
        &self.body
    }

    pub fn motion(&self) -> Motion {
        self.motion
    }

    /// Of the wheels in front, in radians to the right.
    pub fn wheel_angle(&self) -> f32 {
        wheels::angle(&self.body, matches!(self.motion, Motion::Drifting { .. }))
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn finished(&self) -> Option<Tick> {
        self.finished
    }

    pub fn is_boosted(&self, now: Tick) -> bool {
        now < self.boost_until
    }

    /// Seconds of boost left, 0 without one.
    pub fn boost_left(&self, now: Tick) -> f32 {
        self.boost_until.seconds_since(now).max(0.0)
    }

    /// Seconds during which contacts push this kart without tipping it. None while it waits, when
    /// others pass through it.
    pub fn protection_left(&self, now: Tick) -> Option<f32> {
        let left = self.protected_until.seconds_since(now);
        (self.is_solid() && left > 0.0).then_some(left)
    }

    /// What will move this kart during the next tick, if it is on the road.
    pub(crate) fn forces(mut self, input: DriveInput, moment: Moment) -> Option<Forces> {
        match self.motion {
            Motion::Rolling | Motion::Drifting { .. } | Motion::Settling => {
                self.change_drift(input, moment, &mut |_| {});
                Some(self.weigh(input, moment, self.footing(moment)))
            }
            _ => None,
        }
    }

    /// At rest on the middle of the road, or before the jump that is there.
    pub(crate) fn place(&mut self, distance: f32, track: &Track) {
        let mut spot = track.within(distance).into();
        if !track.has_ground(spot) {
            spot = track.way_back(spot);
        }
        self.body = Body::at_rest(&track.at(spot));
        self.progress = Progress {
            laps: self.progress.laps.max(0),
            distance: spot.distance,
            way: spot.way,
        };
        self.progress.move_to(spot, track);
        if !matches!(self.motion, Motion::OnGrid { .. }) {
            self.motion = Motion::Rolling;
        }
    }

    pub(crate) fn is_solid(&self) -> bool {
        !matches!(self.motion, Motion::Respawning { .. })
    }

    pub(crate) fn step(
        &mut self,
        input: DriveInput,
        moment: Moment,
        report: &mut impl FnMut(KartEvent),
    ) {
        let Moment {
            tuning, start, now, ..
        } = moment;
        match self.motion {
            Motion::OnGrid { pressed } if now < start => {
                self.motion = Motion::OnGrid {
                    pressed: match input.drift {
                        Button::Down => pressed.or(Some(now)),
                        Button::Up => None,
                    },
                };
            }
            Motion::OnGrid { pressed } => {
                if pressed.is_some_and(|at| at.after(tuning.start_window) >= start) {
                    self.boost(tuning.start_boost, now);
                    report(KartEvent::Boosted(BoostCause::Start));
                }
                self.motion = Motion::Rolling;
            }
            Motion::Respawning { until } if now < until => {}
            Motion::Respawning { .. } => {
                self.motion = Motion::Rolling;
                report(KartEvent::Returned);
            }
            Motion::Airborne { .. } | Motion::Stranded { .. } => {
                self.advance(input, moment, report);
            }
            Motion::Rolling | Motion::Drifting { .. } | Motion::Settling => {
                self.change_drift(input, moment, report);
                self.advance(input, moment, report);
            }
        }
    }

    /// Lets the wheels catch a kart that was pushed aside.
    pub(crate) fn settle(&mut self) {
        if self.motion == Motion::Rolling {
            self.motion = Motion::Settling;
        }
    }

    fn boost(&mut self, seconds: f32, now: Tick) {
        self.boost_until = self.boost_until.max(now.after(seconds));
    }

    fn change_drift(
        &mut self,
        input: DriveInput,
        Moment { tuning, now, .. }: Moment,
        report: &mut impl FnMut(KartEvent),
    ) {
        let (speed, steer) = (self.body.speed(), input.steer.get());
        self.motion = match (self.motion, input.drift) {
            (Motion::Drifting { side, charge }, Button::Down)
                if speed > tuning.drift_keep_speed =>
            {
                Motion::Drifting { side, charge }
            }
            (Motion::Drifting { charge, .. }, Button::Up) => {
                let earned = charge.boost(tuning);
                report(KartEvent::DriftEnded(earned));
                if let Some(boost) = earned {
                    let seconds = match boost {
                        Boost::Small => tuning.small_boost,
                        Boost::Large => tuning.large_boost,
                    };
                    self.boost(seconds, now);
                    report(KartEvent::Boosted(BoostCause::Drift(boost)));
                }
                Motion::Settling
            }
            (Motion::Drifting { .. }, Button::Down) => {
                report(KartEvent::DriftEnded(None));
                Motion::Settling
            }
            (Motion::Rolling | Motion::Settling, Button::Down)
                if speed > tuning.drift_start_speed && steer.abs() > tuning.drift_start_steer =>
            {
                let side = if steer < 0.0 { Side::Left } else { Side::Right };
                report(KartEvent::DriftStarted(side));
                Motion::Drifting {
                    side,
                    charge: Charge::default(),
                }
            }
            (Motion::Settling, _) if self.body.skid().abs() > SETTLED => Motion::Settling,
            _ => Motion::Rolling,
        };
    }

    /// Turns the wheels in front, then weighs what all of them do.
    fn weigh(&mut self, input: DriveInput, moment: Moment, footing: Footing) -> Forces {
        let Moment {
            tuning,
            chassis,
            now,
            ..
        } = moment;
        let steer = input.steer.get();
        let is_automatic = input.acceleration == Acceleration::Automatic;
        let (is_drifting, wanted) = match self.motion {
            Motion::Drifting { side, .. } => {
                let speed = self.body.speed();
                let turning = Turning::of(speed, input.acceleration, chassis, tuning);
                let slide = side.towards(turning.drifting(side.towards(steer))) / tuning.grip;
                (true, wheels::lean(slide, speed, chassis, tuning))
            }
            _ => (false, steer * wheels::lock(self.body.speed(), tuning)),
        };
        self.body.steer += (wanted - self.body.steer) * tuning.steer_response * STEP;

        let reach = match self.motion {
            _ if self.protection_left(now).is_some() => Reach::Steady,
            Motion::Drifting { .. } if is_automatic => Reach::Upright,
            // The wheels that catch the kart at the end of a drift would throw it over.
            Motion::Settling => Reach::Steady,
            _ => Reach::Free,
        };
        let demand = Demand {
            input,
            is_boosted: self.is_boosted(now),
            is_drifting,
            reach,
        };
        wheels::weigh(&self.body, chassis, footing, demand, tuning)
    }

    fn footing<'a>(&self, Moment { track, chassis, .. }: Moment<'a>) -> Footing<'a> {
        let spot = self.progress.spot();
        let road = track.at(spot);
        let centre = self.body.position + self.body.orientation * chassis.centre_of_gravity;
        Footing {
            track,
            spot,
            road,
            is_above: (centre - road.position).dot(road.up()) >= 0.0,
        }
    }

    fn advance(&mut self, input: DriveInput, moment: Moment, report: &mut impl FnMut(KartEvent)) {
        let Moment {
            track,
            tuning,
            chassis,
            ..
        } = moment;
        let footing = self.footing(moment);
        let scrapes = self.body.hit_ground(chassis, footing, tuning);
        let forces = self.weigh(input, moment, footing);
        if let Motion::Drifting { charge, .. } = &mut self.motion
            && forces.slides_behind()
        {
            charge.0 += 1;
        }
        let flies = !scrapes && !forces.touches();
        if flies && input.pedal == Pedal::Brake {
            self.body.spin *= 1.0 - tuning.air_brake * STEP;
        }
        let (from, before) = (self.progress, self.body.position);
        let is_jumping = !track.has_ground(from.spot()) || flies && track.is_landing(from.spot());
        // The wheels in front leave the road first, which makes the kart dive.
        if is_jumping && input.acceleration == Acceleration::Automatic {
            self.body.level_with(&footing.road);
        }
        // Wheels that push towards a wall, or that catch the kart when it bounces off, would tip it.
        let is_near = |barrier: &Barrier| barrier.is_near(before);
        if self.motion == Motion::Settling && track.barriers().iter().any(is_near) {
            self.body.level_with(&footing.road);
        }
        self.body.move_by(forces.total(), forces.twist, chassis);
        if let Some(speed) = self.body.hit_barriers(chassis, track) {
            self.settle();
            if speed > BUMP {
                report(KartEvent::Struck(speed));
            }
        }
        let place = track.place(self.body.position, from.spot());
        self.progress.move_to(place.spot(), track);

        if flies {
            self.fly(from.spot(), place.height, moment, report);
        } else {
            if matches!(self.motion, Motion::Airborne { .. }) {
                self.motion = Motion::Rolling;
                report(KartEvent::Landed);
            }
            // One that hangs on the edge of a road may still have a driven wheel on it.
            let hangs = input.pedal == Pedal::Accelerate && self.body.velocity.length() < HANGING;
            if scrapes && (hangs || !forces.drives(chassis)) {
                self.strand(moment, report);
            } else {
                if matches!(self.motion, Motion::Stranded { .. }) {
                    self.motion = Motion::Rolling;
                }
                self.reach_pads(before, moment, report);
            }
        }
        if self.progress.laps > from.laps {
            report(KartEvent::Lap(self.progress.laps));
        }
    }

    /// Nothing holds the kart, which was last at this spot.
    fn fly(&mut self, from: Spot, height: f32, moment: Moment, report: &mut impl FnMut(KartEvent)) {
        let tuning = moment.tuning;
        let left = match self.motion {
            Motion::Airborne { left } => Some(left),
            _ => None,
        };
        if height < -tuning.fall {
            report(KartEvent::Fell);
            self.return_to(left.unwrap_or(from), moment);
        } else if left.is_none()
            && (matches!(self.motion, Motion::Stranded { .. })
                || !(0.0..=tuning.hop).contains(&height))
        {
            self.motion = Motion::Airborne { left: from };
            report(KartEvent::LeftGround);
        }
    }

    fn strand(&mut self, moment: Moment, report: &mut impl FnMut(KartEvent)) {
        let Moment { tuning, now, .. } = moment;
        let since = match self.motion {
            Motion::Stranded { since } => since,
            _ => now,
        };
        if now >= since.after(tuning.stranded) {
            report(KartEvent::PutBack);
            self.return_to(self.progress.spot(), moment);
        } else {
            self.motion = Motion::Stranded { since };
        }
    }

    /// Waits in the middle of the road.
    fn return_to(
        &mut self,
        spot: Spot,
        Moment {
            track, tuning, now, ..
        }: Moment,
    ) {
        let spot = track.way_back(spot);
        self.body = Body::at_rest(&track.at(spot));
        self.progress.move_to(spot, track);
        let until = now.after(tuning.respawn);
        self.motion = Motion::Respawning { until };
        self.protected_until = until.after(tuning.protection);
    }

    fn reach_pads(
        &mut self,
        before: Vec3,
        Moment {
            track, tuning, now, ..
        }: Moment,
        report: &mut impl FnMut(KartEvent),
    ) {
        let on_pad = |position: Vec3| {
            let reached = |pad: &Sample| pad.position.distance(position) < tuning.pad_reach;
            track.boost_pads().iter().any(reached)
        };
        if on_pad(self.body.position) {
            self.boost(tuning.pad_boost, now);
            if !on_pad(before) {
                report(KartEvent::Boosted(BoostCause::Pad));
            }
        }
    }
}

impl Kart {
    /// Whether a race at this tick can go on from this state without overflowing.
    pub(crate) fn is_possible(&self, now: Tick, track: &Track) -> bool {
        let Self {
            body,
            motion,
            progress,
            boost_until,
            protected_until,
            finished,
        } = *self;
        let past = |tick: Tick| tick <= now;
        let soon = |tick: Tick| tick <= now.after(LONGEST_WAIT);
        let is_on = |spot: Spot| spot.distance.is_finite() && track.has(spot.way);
        let motion = match motion {
            Motion::OnGrid { pressed } => pressed.is_none_or(past),
            Motion::Rolling | Motion::Settling => true,
            Motion::Drifting { charge, .. } => past(Tick(charge.0)),
            Motion::Airborne { left } => is_on(left),
            Motion::Stranded { since } => past(since),
            Motion::Respawning { until } => soon(until),
        };
        motion
            && body.position.is_finite()
            && body.velocity.is_finite()
            && body.orientation.is_finite()
            && (body.orientation.length() - 1.0).abs() < ROUNDING
            && body.spin.is_finite()
            && body.steer.is_finite()
            && is_on(progress.spot())
            && progress.laps.unsigned_abs() <= MOST_LAPS
            && soon(boost_until)
            && soon(protected_until)
            && finished.is_none_or(past)
    }

    /// Takes every field apart, so that a new one cannot be forgotten.
    pub(crate) fn digest(&self, digest: &mut Digest) {
        let Self {
            body,
            motion,
            progress,
            boost_until,
            protected_until,
            finished,
        } = *self;
        let Body {
            position,
            velocity,
            orientation,
            spin,
            steer,
        } = body;
        digest.vector(position);
        digest.vector(velocity);
        orientation
            .to_array()
            .into_iter()
            .for_each(|part| digest.float(part));
        digest.vector(spin);
        digest.float(steer);
        match motion {
            Motion::OnGrid { pressed: None } => digest.word(0),
            Motion::OnGrid { pressed: Some(at) } => {
                digest.word(1);
                digest.word(at.0);
            }
            Motion::Rolling => digest.word(2),
            Motion::Drifting { side, charge } => {
                digest.word(3);
                digest.float(side.towards(1.0));
                digest.word(charge.0);
            }
            Motion::Airborne { left } => {
                digest.word(4);
                digest_spot(digest, left);
            }
            Motion::Respawning { until } => {
                digest.word(5);
                digest.word(until.0);
            }
            Motion::Stranded { since } => {
                digest.word(6);
                digest.word(since.0);
            }
            Motion::Settling => digest.word(7),
        }
        digest.word(protected_until.0);
        digest.word(progress.laps.cast_unsigned());
        digest_spot(digest, progress.spot());
        digest.word(boost_until.0);
        // A race never finishes at tick 0.
        digest.word(finished.map_or(0, |at| at.0));
    }
}

fn digest_spot(digest: &mut Digest, Spot { distance, way }: Spot) {
    digest.float(distance);
    // The lap adds nothing, which keeps the fingerprints of races recorded before there were forks.
    if let Way::Fork(index) = way {
        digest.word(u32::from(index));
    }
}

#[cfg(test)]
impl Charge {
    pub(crate) fn held(ticks: u32) -> Self {
        Self(ticks)
    }
}

#[cfg(test)]
impl Kart {
    pub(crate) fn boost_for_test(&mut self, ticks: u32) {
        self.boost_until = Tick(self.boost_until.0 + ticks);
    }

    pub(crate) fn set_progress(&mut self, laps: i32, distance: f32) {
        self.progress = Progress {
            laps,
            distance,
            way: Way::Lap,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_road_and_the_place_of_a_kart_are_in_its_fingerprint() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let print = |distance, way| {
            let mut kart = Kart::on_grid(&track.grid()[0], &track);
            kart.progress = Progress {
                laps: 0,
                distance,
                way,
            };
            let mut digest = Digest::new();
            kart.digest(&mut digest);
            digest.finish()
        };
        let all = [
            print(1.0, Way::Lap),
            print(2.0, Way::Lap),
            print(1.0, Way::Fork(0)),
            print(1.0, Way::Fork(1)),
        ];
        for (index, one) in all.iter().enumerate() {
            assert!(!all[..index].contains(one));
        }
    }

    #[test]
    fn a_kart_is_above_the_road_when_its_weight_is() {
        let track = crate::wheels::tests::road(0.0, |_| 3.0);
        let kart = Kart::on_grid(&track.at(50.0), &track);
        let moment = Moment {
            track: &track,
            tuning: &Tuning::default(),
            chassis: crate::Vehicle::Clockwork.chassis(),
            start: Tick(0),
            now: Tick(1),
        };
        for (height, turned, is_above) in [
            (-0.3, 0.0, true),
            (-0.6, 0.0, false),
            (0.3, std::f32::consts::PI, false),
            (0.6, std::f32::consts::PI, true),
        ] {
            let mut kart = kart;
            kart.body.position.y += height;
            kart.body.orientation *= glam::Quat::from_rotation_z(turned);
            assert_eq!(kart.footing(moment).is_above, is_above, "{height} {turned}");
        }
    }

    #[test]
    fn the_wheels_in_front_follow_the_course_of_a_drift() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let mut kart = Kart::on_grid(&track.grid()[0], &track);
        kart.motion = Motion::Rolling;
        kart.body.steer = 0.1;
        kart.body.velocity = glam::Quat::from_rotation_y(-0.2) * kart.body.forward() * 20.0;
        assert_eq!(kart.wheel_angle(), 0.1);
        kart.motion = Motion::Drifting {
            side: Side::Right,
            charge: Charge::default(),
        };
        assert!((kart.wheel_angle() - 0.3).abs() < 1e-4);
    }

    #[test]
    fn only_the_start_line_changes_the_lap() {
        let mut progress = Progress {
            laps: 1,
            distance: 50.0,
            way: Way::Lap,
        };
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        for (share, laps) in [(0.45, 1), (0.9, 1), (0.04, 2), (0.95, 1)] {
            let distance = share * track.length();
            progress.move_to(distance.into(), &track);
            assert_eq!((progress.laps, progress.distance), (laps, distance));
        }
    }
}
