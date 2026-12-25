use glam::Vec3;
use input::{Button, DriveInput, Pedal};
use track::{Sample, Track};

use crate::time::{STEP, Tick, ticks};
use crate::tuning::*;

#[derive(Clone, Copy, Debug, PartialEq)]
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Charge(u32);

impl Charge {
    /// What releasing the drift now would give.
    pub fn boost(self) -> Option<Boost> {
        if self.0 >= ticks(LARGE_CHARGE) {
            Some(Boost::Large)
        } else if self.0 >= ticks(SMALL_CHARGE) {
            Some(Boost::Small)
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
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
        left: f32,
    },
    Respawning {
        until: Tick,
    },
}

/// Where a kart is in the race. A later progress is greater.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct Progress {
    /// Laps completed, -1 before the start line is first crossed.
    pub laps: i32,
    /// From the start line.
    pub distance: f32,
}

impl Progress {
    fn move_to(&mut self, distance: f32, length: f32) {
        let step = distance - self.distance;
        if step.abs() > length / 2.0 {
            self.laps -= step.signum() as i32;
        }
        self.distance = distance;
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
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

    pub(crate) fn is_solid(&self) -> bool {
        !matches!(self.motion, Motion::Respawning { .. })
    }

    pub(crate) fn step(&mut self, input: DriveInput, track: &Track, start: Tick, now: Tick) {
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
                if pressed.is_some_and(|at| at.after(START_WINDOW) >= start) {
                    self.boost(START_BOOST, now);
                }
                self.motion = Motion::Rolling;
            }
            Motion::Respawning { until } if now < until => {}
            Motion::Respawning { .. } => self.motion = Motion::Rolling,
            Motion::Airborne { left } => {
                self.fly(input);
                self.advance(track, Some(left), now);
            }
            Motion::Rolling | Motion::Drifting { .. } => {
                let road = track.at(self.progress.distance);
                self.change_drift(input, now);
                self.roll(input, &road, track, now);
                self.advance(track, None, now);
            }
        }
    }

    fn boost(&mut self, seconds: f32, now: Tick) {
        self.boost_until = self.boost_until.max(now.after(seconds));
    }

    fn change_drift(&mut self, input: DriveInput, now: Tick) {
        let (speed, steer) = (self.body.speed(), input.steer.get());
        self.motion = match (self.motion, input.drift) {
            (Motion::Drifting { side, charge }, Button::Down) if speed > DRIFT_KEEP_SPEED => {
                Motion::Drifting {
                    side,
                    charge: Charge(charge.0 + 1),
                }
            }
            (Motion::Drifting { charge, .. }, Button::Up) => {
                match charge.boost() {
                    Some(Boost::Small) => self.boost(SMALL_BOOST, now),
                    Some(Boost::Large) => self.boost(LARGE_BOOST, now),
                    None => {}
                }
                Motion::Rolling
            }
            (Motion::Rolling, Button::Down)
                if speed > DRIFT_START_SPEED && steer.abs() > DRIFT_START_STEER =>
            {
                Motion::Drifting {
                    side: if steer < 0.0 { Side::Left } else { Side::Right },
                    charge: Charge::default(),
                }
            }
            _ => Motion::Rolling,
        };
    }

    fn roll(&mut self, input: DriveInput, road: &Sample, track: &Track, now: Tick) {
        let up = road.up();
        let steer = input.steer.get();
        let (turn, grip) = match self.motion {
            Motion::Drifting { side, .. } => {
                (side.sign() * DRIFT_TURN + steer * DRIFT_RANGE, DRIFT_GRIP)
            }
            _ => {
                let bite = (self.body.speed() / FULL_TURN_SPEED).clamp(-1.0, 1.0);
                (steer * TURN * bite, GRIP)
            }
        };
        self.turn_towards(turn);

        let forward = self.body.facing().reject_from(up).normalize();
        let right = forward.cross(up);
        let velocity = self.body.velocity;
        let (along, across, off) = (velocity.dot(forward), velocity.dot(right), velocity.dot(up));

        let on_verge = track
            .place(self.body.position, self.progress.distance)
            .offset
            .abs()
            > road.half_width;
        let (target, slowing, force) = match input.pedal {
            Pedal::Brake => (-REVERSE_SPEED, BRAKE, BRAKE),
            _ if self.is_boosted(now) => (BOOST_SPEED, BRAKE, BOOST_ENGINE),
            Pedal::Accelerate if on_verge => (VERGE_SPEED, BRAKE, ENGINE),
            Pedal::Accelerate => (TOP_SPEED, BRAKE, ENGINE),
            Pedal::Coast => (0.0, ROLLING_DRAG, ROLLING_DRAG),
        };
        let push = ((target - along) * SETTLE).clamp(-slowing, force);

        self.body.velocity = forward * (along + push * STEP)
            + right * (across - across * grip * STEP)
            + up * (off - GRAVITY * STEP);
    }

    fn fly(&mut self, input: DriveInput) {
        self.turn_towards(input.steer.get() * AIR_TURN);
        self.body.velocity.y -= GRAVITY * STEP;
    }

    fn turn_towards(&mut self, turn: f32) {
        self.body.turn += (turn - self.body.turn) * TURN_RESPONSE * STEP;
        self.body.heading += self.body.turn * STEP;
    }

    /// Moves the kart and settles its contact with the road.
    fn advance(&mut self, track: &Track, left: Option<f32>, now: Tick) {
        let from = self.progress.distance;
        self.body.position += self.body.velocity * STEP;
        let place = track.place(self.body.position, from);
        self.progress.move_to(place.distance, track.length());

        let road = track.at(place.distance);
        let supported =
            place.offset.abs() <= road.half_width + track::VERGE && place.height > -ROAD_THICKNESS;
        if supported && place.height <= 0.0 {
            let up = road.up();
            self.body.position -= up * place.height;
            self.body.velocity -= up * self.body.velocity.dot(up).min(0.0);
            if left.is_some() {
                self.motion = Motion::Rolling;
            }
            let padded = |pad: &Vec3| pad.distance(self.body.position) < PAD_REACH;
            if track.boost_pads().iter().any(padded) {
                self.boost(PAD_BOOST, now);
            }
        } else if place.height < -FALL {
            let spot = track.at(left.unwrap_or(from));
            self.body = Body::at_rest(&spot);
            self.progress.move_to(left.unwrap_or(from), track.length());
            self.motion = Motion::Respawning {
                until: now.after(RESPAWN),
            };
        } else if left.is_none() && (!supported || place.height > SUSPENSION) {
            self.motion = Motion::Airborne { left: from };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_start_line_changes_the_lap() {
        let mut progress = Progress {
            laps: 1,
            distance: 50.0,
        };
        for (distance, laps) in [(45.0, 1), (90.0, 1), (4.0, 2), (95.0, 1)] {
            progress.move_to(distance, 100.0);
            assert_eq!(progress, Progress { laps, distance });
        }
    }
}
