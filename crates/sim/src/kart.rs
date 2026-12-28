use glam::Vec3;
use input::{Button, DriveInput, Pedal};
use serde::{Deserialize, Serialize};
use track::{Sample, Spot, Track, Way};

use crate::event::{BoostCause, KartEvent};
use crate::fingerprint::Digest;
use crate::time::{STEP, Tick, ticks};
use crate::tuning::{ROAD_THICKNESS, Tuning};

/// A kart that moves further in one tick was put back on the road.
const JUMP: f32 = 2.0;
/// In seconds, above every duration of the tuning.
const LONGEST_WAIT: f32 = 20.0;
const MOST_LAPS: u32 = 10_000;

/// What a kart needs to know of the race during a tick.
#[derive(Clone, Copy)]
pub(crate) struct Moment<'a> {
    pub(crate) track: &'a Track,
    pub(crate) tuning: &'a Tuning,
    pub(crate) start: Tick,
    pub(crate) now: Tick,
}

/// What moves a kart on the road during a tick, in metres per second squared. The road then holds
/// the kart up, and contacts come on top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forces {
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    /// Along `forward`. Negative when slowing.
    pub push: f32,
    /// Against the slide, along `right`.
    pub grip: f32,
    /// Along `up`.
    pub gravity: f32,
    /// The speed that `push` leads to.
    pub target: f32,
}

impl Forces {
    fn applied_to(&self, velocity: Vec3) -> Vec3 {
        self.forward * (velocity.dot(self.forward) + self.push * STEP)
            + self.right * (velocity.dot(self.right) + self.grip * STEP)
            + self.up * (velocity.dot(self.up) + self.gravity * STEP)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Body {
    /// Between the wheels, on the road.
    pub position: Vec3,
    pub velocity: Vec3,
    /// Clockwise seen from above, from -Z.
    pub heading: f32,
    pub(crate) turn: f32,
}

impl Body {
    pub(crate) fn at_rest(spot: &Sample) -> Self {
        Self {
            position: spot.position,
            velocity: Vec3::ZERO,
            heading: spot.forward.x.atan2(-spot.forward.z),
            turn: 0.0,
        }
    }

    pub fn facing(&self) -> Vec3 {
        Vec3::new(self.heading.sin(), 0.0, -self.heading.cos())
    }

    pub fn speed(&self) -> f32 {
        self.velocity.dot(self.facing())
    }

    /// `t` goes from 0, this body, to 1, the one a tick later. A kart that was put back on the road
    /// does not cross the space in between.
    pub fn towards(&self, later: &Self, t: f32) -> Self {
        let mut body = *later;
        if self.position.distance(later.position) < JUMP {
            body.position = self.position.lerp(later.position, t);
            body.velocity = self.velocity.lerp(later.velocity, t);
            body.heading = self.heading + (later.heading - self.heading) * t;
        }
        body
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    fn sign(self) -> f32 {
        match self {
            Self::Left => -1.0,
            Self::Right => 1.0,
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
pub struct Charge(u32);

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
    /// `left` is where the kart was last on the road.
    Airborne {
        left: Spot,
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

    fn move_to(&mut self, Spot { distance, way }: Spot, length: f32) {
        let step = distance - self.distance;
        if step.abs() > length / 2.0 {
            self.laps -= step.signum() as i32;
        }
        self.distance = distance;
        self.way = way;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kart {
    pub(crate) body: Body,
    pub(crate) motion: Motion,
    progress: Progress,
    boost_until: Tick,
    pub(crate) finished: Option<Tick>,
}

impl Kart {
    pub(crate) fn on_grid(spot: &Sample, track: &Track) -> Self {
        Self {
            body: Body::at_rest(spot),
            motion: Motion::OnGrid { pressed: None },
            progress: Progress {
                laps: -1,
                distance: track.place(spot.position, 0.0).distance,
                way: Way::Lap,
            },
            boost_until: Tick::default(),
            finished: None,
        }
    }

    pub fn body(&self) -> &Body {
        &self.body
    }

    pub fn motion(&self) -> Motion {
        self.motion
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

    /// What will move this kart during the next tick, if it is on the road.
    pub(crate) fn forces(mut self, input: DriveInput, moment: Moment) -> Option<Forces> {
        match self.motion {
            Motion::Rolling | Motion::Drifting { .. } => {
                self.change_drift(input, moment, &mut |_| {});
                Some(self.pull(input, moment))
            }
            _ => None,
        }
    }

    /// At rest on the middle of the road.
    pub(crate) fn place(&mut self, distance: f32, track: &Track) {
        self.body = Body::at_rest(&track.at(distance));
        self.progress = Progress {
            laps: self.progress.laps.max(0),
            distance: distance.rem_euclid(track.length()),
            way: Way::Lap,
        };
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
            Motion::Airborne { left } => {
                self.fly(input, tuning);
                self.advance(Some(left), moment, report);
            }
            Motion::Rolling | Motion::Drifting { .. } => {
                self.change_drift(input, moment, report);
                let forces = self.pull(input, moment);
                self.body.velocity = forces.applied_to(self.body.velocity);
                self.advance(None, moment, report);
            }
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
                Motion::Drifting {
                    side,
                    charge: Charge(charge.0 + 1),
                }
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
                Motion::Rolling
            }
            (Motion::Drifting { .. }, Button::Down) => {
                report(KartEvent::DriftEnded(None));
                Motion::Rolling
            }
            (Motion::Rolling, Button::Down)
                if speed > tuning.drift_start_speed && steer.abs() > tuning.drift_start_steer =>
            {
                let side = if steer < 0.0 { Side::Left } else { Side::Right };
                report(KartEvent::DriftStarted(side));
                Motion::Drifting {
                    side,
                    charge: Charge::default(),
                }
            }
            _ => Motion::Rolling,
        };
    }

    /// Turns the kart, then weighs what pulls it.
    fn pull(&mut self, input: DriveInput, moment: Moment) -> Forces {
        let Moment {
            track, tuning, now, ..
        } = moment;
        let place = track.place(self.body.position, self.progress.spot());
        let road = track.at(self.progress.spot());
        let up = road.up();
        let steer = input.steer.get();
        let (turn, grip) = match self.motion {
            Motion::Drifting { side, .. } => (
                side.sign() * tuning.drift_turn + steer * tuning.drift_range,
                tuning.drift_grip,
            ),
            _ => {
                let bite = (self.body.speed() / tuning.full_turn_speed).clamp(-1.0, 1.0);
                (steer * tuning.turn * bite, tuning.grip)
            }
        };
        self.turn_towards(turn, tuning);

        let forward = self.body.facing().reject_from(up).normalize();
        let right = forward.cross(up);
        let velocity = self.body.velocity;

        let on_verge = place.offset.abs() > track.at(place.spot()).half_width;
        let brake = tuning.brake;
        let (target, slowing, force) = match input.pedal {
            Pedal::Brake => (-tuning.reverse_speed, brake, brake),
            _ if self.is_boosted(now) => (tuning.boost_speed, brake, tuning.boost_engine),
            Pedal::Accelerate if on_verge => (tuning.verge_speed, brake, tuning.engine),
            Pedal::Accelerate => (tuning.top_speed, brake, tuning.engine),
            Pedal::Coast => (0.0, tuning.rolling_drag, tuning.rolling_drag),
        };
        Forces {
            forward,
            right,
            up,
            push: ((target - velocity.dot(forward)) * tuning.settle).clamp(-slowing, force),
            grip: -velocity.dot(right) * grip,
            gravity: -tuning.gravity,
            target,
        }
    }

    fn fly(&mut self, input: DriveInput, tuning: &Tuning) {
        self.turn_towards(input.steer.get() * tuning.air_turn, tuning);
        self.body.velocity.y -= tuning.gravity * STEP;
    }

    fn turn_towards(&mut self, turn: f32, tuning: &Tuning) {
        self.body.turn += (turn - self.body.turn) * tuning.turn_response * STEP;
        self.body.heading += self.body.turn * STEP;
    }

    /// Moves the kart and settles its contact with the road.
    fn advance(&mut self, left: Option<Spot>, moment: Moment, report: &mut impl FnMut(KartEvent)) {
        let Moment {
            track, tuning, now, ..
        } = moment;
        let on_pad = |position: Vec3| {
            let reached = |pad: &track::Sample| pad.position.distance(position) < tuning.pad_reach;
            track.boost_pads().iter().any(reached)
        };
        let (from, before) = (self.progress, self.body.position);
        self.body.position += self.body.velocity * STEP;
        let place = track.place(self.body.position, from.spot());
        self.progress.move_to(place.spot(), track.length());

        let road = track.at(place.spot());
        let supported =
            place.offset.abs() <= road.half_width + track::VERGE && place.height > -ROAD_THICKNESS;
        if supported && place.height <= 0.0 {
            let up = road.up();
            self.body.position -= up * place.height;
            self.body.velocity -= up * self.body.velocity.dot(up).min(0.0);
            if left.is_some() {
                self.motion = Motion::Rolling;
                report(KartEvent::Landed);
            }
            if on_pad(self.body.position) {
                self.boost(tuning.pad_boost, now);
                if !on_pad(before) {
                    report(KartEvent::Boosted(BoostCause::Pad));
                }
            }
        } else if place.height < -tuning.fall {
            let left = left.unwrap_or(from.spot());
            self.body = Body::at_rest(&track.at(left));
            self.progress.move_to(left, track.length());
            self.motion = Motion::Respawning {
                until: now.after(tuning.respawn),
            };
            report(KartEvent::Fell);
        } else if left.is_none() && (!supported || place.height > tuning.suspension) {
            self.motion = Motion::Airborne { left: from.spot() };
            report(KartEvent::LeftGround);
        }
        if self.progress.laps > from.laps {
            report(KartEvent::Lap(self.progress.laps));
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
            finished,
        } = *self;
        let past = |tick: Tick| tick <= now;
        let soon = |tick: Tick| tick <= now.after(LONGEST_WAIT);
        let is_on = |spot: Spot| spot.distance.is_finite() && track.has(spot.way);
        let motion = match motion {
            Motion::OnGrid { pressed } => pressed.is_none_or(past),
            Motion::Rolling => true,
            Motion::Drifting { charge, .. } => past(Tick(charge.0)),
            Motion::Airborne { left } => is_on(left),
            Motion::Respawning { until } => soon(until),
        };
        motion
            && body.position.is_finite()
            && body.velocity.is_finite()
            && body.heading.is_finite()
            && body.turn.is_finite()
            && is_on(progress.spot())
            && progress.laps.unsigned_abs() <= MOST_LAPS
            && soon(boost_until)
            && finished.is_none_or(past)
    }

    /// Takes every field apart, so that a new one cannot be forgotten.
    pub(crate) fn digest(&self, digest: &mut Digest) {
        let Self {
            body,
            motion,
            progress,
            boost_until,
            finished,
        } = *self;
        let Body {
            position,
            velocity,
            heading,
            turn,
        } = body;
        digest.vector(position);
        digest.vector(velocity);
        digest.float(heading);
        digest.float(turn);
        match motion {
            Motion::OnGrid { pressed: None } => digest.word(0),
            Motion::OnGrid { pressed: Some(at) } => {
                digest.word(1);
                digest.word(at.0);
            }
            Motion::Rolling => digest.word(2),
            Motion::Drifting { side, charge } => {
                digest.word(3);
                digest.float(side.sign());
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
        }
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
    fn a_body_moves_between_two_ticks_but_not_across_a_return() {
        let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let from = Body::at_rest(&track.at(0.0));
        let near = Body {
            position: from.position + Vec3::X,
            velocity: Vec3::Z * 4.0,
            heading: from.heading + 1.0,
            turn: 0.0,
        };
        let between = from.towards(&near, 0.25);
        assert!(between.position.distance(from.position + Vec3::X * 0.25) < 1e-4);
        assert_eq!(between.velocity, Vec3::Z);
        assert!((between.heading - from.heading - 0.25).abs() < 1e-5);
        for far in [2.0, 3.0] {
            let far = Body {
                position: from.position + Vec3::Y * far,
                ..near
            };
            assert_eq!(from.towards(&far, 0.25), far);
        }
    }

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
    fn only_the_start_line_changes_the_lap() {
        let mut progress = Progress {
            laps: 1,
            distance: 50.0,
            way: Way::Lap,
        };
        for (distance, laps) in [(45.0, 1), (90.0, 1), (4.0, 2), (95.0, 1)] {
            progress.move_to(distance.into(), 100.0);
            assert_eq!((progress.laps, progress.distance), (laps, distance));
        }
    }
}
