//! What each wheel does to its kart. Forces are given for each kilogram, as accelerations.

use std::array;

use glam::{Quat, Vec3};
use input::{Acceleration, DriveInput, Pedal};
use track::{Sample, Spot, Track};

use crate::body::Body;
use crate::chassis::{Axle, Chassis, Mount, WHEELS};
use crate::kart::Drifter;
use crate::tuning::{ROAD_THICKNESS, Tuning};

/// Compression that the springs take before they harden, beyond that of a kart at rest.
const TRAVEL: f32 = 0.1;
/// How much harder they get, so that a fall does not go through the road.
const HARDENING: f32 = 8.0;
/// Harder springs would oscillate with 120 ticks per second.
const HARDEST: f32 = 700.0;
/// A wheel seen from further aside than this no longer stands on the road.
const FLATTEST: f32 = 0.3;
/// Share of the grip that pushing can take at most.
const MOST_EATEN: f32 = 0.75;
/// Share of the tipping limit that a turn may reach.
const UPRIGHT: f32 = 0.9;
/// No part of a kart touches the ground this far under its road, or beside it.
const FAR: f32 = 3.0;
/// The wheels in front turn no further, in radians.
const FURTHEST: f32 = 0.9;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Road,
    Verge,
}

/// A wheel that touches the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wheel {
    pub at: Vec3,
    pub ground: Ground,
    /// What it carries.
    pub load: f32,
    /// All that the ground does to it.
    pub force: Vec3,
    /// How fast it slides to its right.
    pub slide: f32,
}

/// What moves a kart during a tick, in metres per second squared. Contacts come on top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Forces {
    pub forward: Vec3,
    pub right: Vec3,
    pub gravity: Vec3,
    /// In front then behind, the left one first. None in the air.
    pub wheels: [Option<Wheel>; WHEELS],
    /// Of the engine and the brakes, along `forward`.
    pub push: f32,
    /// The speed that `push` leads to.
    pub target: f32,
    /// Around the centre of gravity, in radians per second squared.
    pub(crate) twist: Vec3,
}

impl Forces {
    pub fn total(&self) -> Vec3 {
        self.wheels
            .iter()
            .flatten()
            .fold(self.gravity, |sum, w| sum + w.force)
    }

    /// What holds the kart across the road.
    pub fn grip(&self) -> f32 {
        self.wheels
            .iter()
            .flatten()
            .map(|w| w.force.dot(self.right))
            .sum()
    }

    pub(crate) fn touches(&self) -> bool {
        self.wheels.iter().any(Option::is_some)
    }

    /// Whether a wheel that the engine turns is on the ground.
    pub(crate) fn drives(&self, chassis: &Chassis) -> bool {
        let mut wheels = self.wheels.iter().zip(&chassis.wheels);
        wheels.any(|(wheel, mount)| wheel.is_some() && chassis.drive.turns(mount.axle))
    }

    pub(crate) fn slides_behind(&self) -> bool {
        /// In metres per second.
        const SLIDES: f32 = 0.5;
        let [.., left, right] = &self.wheels;
        [left, right]
            .into_iter()
            .flatten()
            .any(|w| w.slide.abs() > SLIDES)
    }
}

/// How the driver and the race ask the wheels to behave.
#[derive(Clone, Copy)]
pub(crate) struct Demand {
    pub(crate) input: DriveInput,
    pub(crate) is_boosted: bool,
    pub(crate) drifter: Option<Drifter>,
    /// How far the grip may go.
    pub(crate) reach: Reach,
}

/// What limits the grip of a kart besides its wheels.
#[derive(Clone, Copy)]
pub(crate) enum Reach {
    Free,
    /// It turns without tipping.
    Upright,
    /// It is stopped from any slide without tipping.
    Steady,
}

impl Reach {
    /// As a share of what each wheel carries.
    fn limit(self, chassis: &Chassis) -> f32 {
        /// A kart that is stopped at once leans further than one that turns.
        const STEADY: f32 = 0.75;
        match self {
            Self::Free => f32::INFINITY,
            Self::Upright => UPRIGHT * chassis.tipping(),
            Self::Steady => STEADY * chassis.tipping(),
        }
    }
}

/// What a point of a kart is above, or in.
pub(crate) enum Under {
    /// `height` is negative below the surface.
    Surface {
        normal: Vec3,
        height: f32,
        ground: Ground,
    },
    /// The side or the bottom of the road, closer than its surface to a point that is in it.
    Behind { normal: Vec3, depth: f32 },
}

/// The place of the kart, from which its wheels look for the ground.
#[derive(Clone, Copy)]
pub(crate) struct Footing<'a> {
    pub(crate) track: &'a Track,
    pub(crate) spot: Spot,
    pub(crate) road: Sample,
    /// Whether the centre of gravity of the kart is higher than the road.
    pub(crate) is_above: bool,
}

impl Footing<'_> {
    /// Whether a point is too far for any ground, which is quicker than looking for it.
    fn is_far(&self, from_road: Vec3) -> bool {
        let aside = from_road.dot(self.road.right).abs();
        from_road.dot(self.road.up()) < -FAR || aside > self.road.half_width + track::VERGE + FAR
    }

    pub(crate) fn under(&self, point: Vec3) -> Option<Under> {
        let from_kart = point - self.road.position;
        if self.is_far(from_kart) {
            return None;
        }
        let mut spot = self.spot;
        spot.distance += from_kart.dot(self.road.forward);
        let mut road = self.track.at(spot);
        let across = |road: &Sample| (point - road.position).dot(road.right);
        if across(&road).abs() > road.half_width {
            // Another road may start or end here.
            spot = self.track.place(point, self.spot).spot();
            road = self.track.at(spot);
        }
        if !self.track.has_ground(spot) {
            return None;
        }
        let up = road.up();
        let height = (point - road.position).dot(up);
        let across = across(&road);
        let beyond = across.abs() - road.half_width;
        let ground = match beyond {
            _ if beyond <= 0.0 => Ground::Road,
            _ if beyond <= track::VERGE => Ground::Verge,
            _ => return None,
        };
        if height <= -ROAD_THICKNESS {
            return None;
        }
        let (aside, below) = (track::VERGE - beyond, ROAD_THICKNESS + height);
        // However hard it lands, a kart leaves the road by the surface that it came through.
        let landed = self.is_above && aside >= ROAD_THICKNESS;
        Some(if landed || height >= -aside.min(below) {
            Under::Surface {
                normal: up,
                height,
                ground,
            }
        } else if !self.is_above && below < aside {
            Under::Behind {
                normal: -up,
                depth: below,
            }
        } else {
            Under::Behind {
                normal: if across < 0.0 {
                    -road.right
                } else {
                    road.right
                },
                depth: aside,
            }
        })
    }
}

/// The furthest that the driver can turn the wheels in front at this speed.
pub(crate) fn lock(speed: f32, tuning: &Tuning) -> f32 {
    tuning.lock * (tuning.full_lock_speed / speed.abs().max(tuning.full_lock_speed))
}

/// How fast a kart can turn, in radians per second, when its wheels hold.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turning {
    pub rolling: f32,
    /// The fastest that does not tip the kart.
    pub upright: f32,
    /// The fastest in a drift that the kart started alone.
    pub alone: f32,
    /// In a drift that is not steered.
    pub drift: f32,
    /// Added by steering the drift to its side.
    pub tighter: f32,
    /// Removed by steering it to the other side.
    pub wider: f32,
}

impl Turning {
    pub(crate) fn of(
        speed: f32,
        acceleration: Acceleration,
        chassis: &Chassis,
        tuning: &Tuning,
    ) -> Self {
        let upright =
            UPRIGHT * chassis.tipping() * tuning.gravity / speed.abs().max(tuning.full_lock_speed);
        let fastest = match acceleration {
            Acceleration::Automatic => upright,
            Acceleration::Manual => f32::INFINITY,
        };
        let drift = (tuning.drift_angle * tuning.grip).min(fastest);
        let range = tuning.drift_range * tuning.grip;
        let rolling = lock(speed, tuning).tan() * speed.abs() / chassis.base();
        Self {
            rolling,
            upright,
            alone: rolling * tuning.auto_drift_turn,
            drift,
            tighter: range.min(fastest - drift),
            wider: range,
        }
    }

    /// In a drift steered by this much to its side, or to the other one when negative.
    pub(crate) fn drifting(&self, steer: f32) -> f32 {
        self.drift
            + steer
                * if steer > 0.0 {
                    self.tighter
                } else {
                    self.wider
                }
    }

    /// How much to steer a drift so that it turns this fast.
    pub fn steers_drift(&self, wanted: f32) -> f32 {
        let more = wanted - self.drift;
        let range = if more > 0.0 { self.tighter } else { self.wider };
        (more / range.max(f32::EPSILON)).clamp(-1.0, 1.0)
    }
}

/// The angle in a drift that slides the wheels in front by `slide`, once the kart turns.
pub(crate) fn lean(slide: f32, speed: f32, chassis: &Chassis, tuning: &Tuning) -> f32 {
    /// A drift ends before, unless the workshop lets it go on.
    const SLOWEST: f32 = 5.0;
    slide * (1.0 + tuning.grip * chassis.base() / 2.0 / speed.max(SLOWEST))
}

/// The angle of the wheels in front, to the right.
pub(crate) fn angle(body: &Body, is_drifting: bool) -> f32 {
    if !is_drifting {
        return body.steer;
    }
    // In a drift, they point where the kart goes, and the driver turns them from there.
    let velocity = body.orientation.inverse() * body.velocity;
    let course = velocity.x.atan2(-velocity.z);
    (course + body.steer).clamp(-FURTHEST, FURTHEST)
}

/// A wheel on the ground.
#[derive(Clone, Copy)]
struct Stand {
    /// From the position of the kart.
    arm: Vec3,
    normal: Vec3,
    ground: Ground,
    velocity: Vec3,
    compression: f32,
    load: f32,
    /// Of the weight of a kart at rest.
    share: f32,
}

/// How a wheel on the ground moves over it.
#[derive(Clone, Copy)]
struct Slip {
    ahead: Vec3,
    /// To its right.
    aside: Vec3,
    slide: f32,
    /// What would stop the slide.
    side: f32,
}

/// Two wheels side by side, tied so that the kart leans less. The one that is lower gives some of
/// its load to the other.
fn level(pair: &mut [Option<Stand>; 2], tuning: &Tuning) {
    let [Some(left), Some(right)] = pair else {
        return;
    };
    let given =
        tuning.roll_bar * stiffness(tuning) * left.share * (left.compression - right.compression)
            / 2.0;
    let given = given.clamp(-left.load, right.load);
    left.load += given;
    right.load -= given;
}

fn stand(mount: &Mount, body: &Body, footing: Footing, tuning: &Tuning) -> Option<Stand> {
    let arm = body.orientation * mount.at;
    let Under::Surface {
        normal,
        height,
        ground,
    } = footing.under(body.position + arm)?
    else {
        return None;
    };
    let velocity = body.speed_at(arm);
    let leaning = (body.orientation * Vec3::Y).dot(normal);
    let compression = tuning.sag - height / leaning.max(FLATTEST);
    let load = mount.share * spring(compression, velocity.dot(normal), tuning);
    (leaning > FLATTEST && compression > 0.0).then_some(Stand {
        arm,
        normal,
        ground,
        velocity,
        compression,
        load,
        share: mount.share,
    })
}

pub(crate) fn weigh(
    body: &Body,
    chassis: &Chassis,
    footing: Footing,
    demand: Demand,
    tuning: &Tuning,
) -> Forces {
    let gravity = Vec3::NEG_Y * tuning.gravity;
    let up = footing.road.up();
    let forward = body
        .forward()
        .reject_from(up)
        .normalize_or(footing.road.forward);
    let right = forward.cross(up);
    let centre = body.orientation * chassis.centre_of_gravity;
    let steering = Quat::from_rotation_y(-angle(body, demand.drifter.is_some()));
    let speed = body.velocity.dot(forward);
    let climb = gravity.dot(forward);
    let furthest = demand.reach.limit(chassis);

    let mut forces = Forces {
        forward,
        right,
        gravity,
        wheels: [None; WHEELS],
        push: 0.0,
        target: aim(demand, Ground::Road, speed, climb, tuning).speed,
        twist: Vec3::ZERO,
    };
    let mut moment = Vec3::ZERO;
    let mut standing = chassis
        .wheels
        .map(|mount| stand(&mount, body, footing, tuning));
    for pair in standing.as_chunks_mut::<2>().0 {
        level(pair, tuning);
    }
    let carried = |axle: Axle| -> f32 {
        let wheels = chassis.wheels.iter().zip(&standing);
        let of_axle = wheels.filter(|(mount, _)| mount.axle == axle);
        of_axle
            .filter_map(|(_, stands)| Some(stands.as_ref()?.load))
            .sum()
    };
    let weight: f32 = standing.iter().flatten().map(|wheel| wheel.load).sum();
    let slip = |mount: &Mount, stands: &Stand| {
        let points = match mount.axle {
            Axle::Front => body.orientation * (steering * Vec3::NEG_Z),
            Axle::Rear => body.forward(),
        };
        let ahead = points.reject_from(stands.normal).normalize_or(forward);
        let aside = ahead.cross(stands.normal);
        let grip = match (mount.axle, demand.drifter) {
            (Axle::Rear, Some(Drifter::Player)) => tuning.drift_grip,
            (Axle::Rear, Some(Drifter::Kart)) => tuning.auto_drift_grip,
            _ => tuning.grip,
        };
        let slide = stands.velocity.dot(aside);
        // Sharing between the axles too would spin a kart that brakes in a turn, its weight going
        // ahead.
        let share = 2.0 * stands.share * stands.load / carried(mount.axle).max(f32::EPSILON);
        let side = (-slide * grip - gravity.dot(aside)) * share;
        Slip {
            ahead,
            aside,
            slide,
            side,
        }
    };
    let slips: [Option<Slip>; WHEELS] =
        array::from_fn(|n| standing[n].map(|stands| slip(&chassis.wheels[n], &stands)));
    let sides: f32 = slips.iter().flatten().map(|slip| slip.side).sum();
    // Limiting each wheel alone would leave nothing to straighten a kart that slides, which only a
    // drift wants.
    let (held_back, each) = if demand.drifter.is_some() {
        (1.0, furthest)
    } else {
        let all = furthest * weight / sides.abs().max(f32::EPSILON);
        (all.min(1.0), f32::INFINITY)
    };
    let wheels = forces.wheels.iter_mut().zip(&chassis.wheels);
    for ((wheel, mount), (stands, slip)) in wheels.zip(standing.iter().zip(&slips)) {
        let (Some(stands), Some(slip)) = (stands, slip) else {
            continue;
        };
        let Stand {
            arm,
            normal,
            ground,
            load,
            ..
        } = *stands;
        let Slip {
            ahead,
            aside,
            slide,
            side,
        } = *slip;

        let aim = aim(demand, ground, speed, climb, tuning);
        let (wanted, strongest) = (aim.wanted(speed, climb), aim.strongest);
        let (push, towards, eaten) =
            match pushed(mount, chassis, demand, speed, wanted, strongest, tuning) {
                Push::Engine(push) => (push, ahead, push.abs()),
                // Along the wheels, brakes would spin a kart that slides.
                Push::Brakes(push) => (push, body.forward().reject_from(normal), 0.0),
            };

        let hold = tuning.hold
            * load
            * match ground {
                Ground::Road => 1.0,
                Ground::Verge => tuning.verge_hold,
            }
            * match mount.axle {
                Axle::Front => 1.0,
                Axle::Rear => tuning.rear_hold,
            };
        let eaten = (tuning.push_cost * eaten / hold).min(MOST_EATEN);
        let hold = (hold * (1.0 - eaten * eaten).sqrt()).min(each * load);
        let side = (side * held_back).clamp(-hold, hold);

        let along = towards * push;
        let across = normal * load + aside * side;
        let from_centre = arm - centre;
        // Closer to the centre, a push turns the kart and moves its weight less.
        let closer = right * from_centre.dot(right) * (1.0 - tuning.one_sided)
            + normal * from_centre.dot(normal) * (1.0 - tuning.dive);
        moment += from_centre.cross(across) + (from_centre - closer).cross(along);
        forces.push += push * towards.dot(forward);
        *wheel = Some(Wheel {
            at: body.position + arm,
            ground,
            load,
            force: along + across,
            slide,
        });
    }
    forces.twist = body.turned_by(moment, chassis);
    forces
}

/// What the engine or the brakes try to do.
struct Aim {
    /// The speed they settle on.
    speed: f32,
    settle: f32,
    strongest: f32,
    /// Whether they make up for slopes, to hold the same speed on them.
    holds: bool,
}

impl Aim {
    fn wanted(&self, speed: f32, climb: f32) -> f32 {
        (self.speed - speed) * self.settle - if self.holds { climb } else { 0.0 }
    }

    /// The one that takes the kart further from this speed.
    fn or(self, other: Self, speed: f32, climb: f32) -> Self {
        if other.wanted(speed, climb) > self.wanted(speed, climb) {
            other
        } else {
            self
        }
    }
}

/// What the driver asks for on this ground.
fn aim(demand: Demand, ground: Ground, speed: f32, climb: f32, tuning: &Tuning) -> Aim {
    let hold = |speed, strongest| Aim {
        speed,
        settle: tuning.settle,
        strongest,
        holds: true,
    };
    let (held, open) = match (demand.input.pedal, ground) {
        (Pedal::Brake, _) => return hold(-tuning.reverse_speed, tuning.brake),
        _ if demand.is_boosted => {
            let held = hold(tuning.boost_speed, tuning.boost_engine);
            // As much as from the speed that is held, or a fast kart would gain nothing.
            let gained = speed + tuning.boost_speed - tuning.top_speed;
            let open = Aim {
                speed: gained,
                ..held
            };
            (held, open)
        }
        (Pedal::Accelerate, Ground::Road) => {
            let held = hold(tuning.top_speed, tuning.engine);
            let open = Aim {
                speed: tuning.open_speed,
                settle: tuning.open_settle,
                holds: false,
                ..held
            };
            (held, open)
        }
        (Pedal::Accelerate, Ground::Verge) => return hold(tuning.verge_speed, tuning.engine),
        (Pedal::Coast, _) => return hold(0.0, tuning.rolling_drag),
    };
    match demand.input.acceleration {
        Acceleration::Automatic => held,
        Acceleration::Manual => held.or(open, speed, climb),
    }
}

/// What moves a wheel along.
enum Push {
    Engine(f32),
    Brakes(f32),
}

/// Every wheel brakes, but only some are turned by the engine.
fn pushed(
    mount: &Mount,
    chassis: &Chassis,
    demand: Demand,
    speed: f32,
    wanted: f32,
    strongest: f32,
    tuning: &Tuning,
) -> Push {
    let brakes = match demand.input.pedal {
        Pedal::Coast if !demand.is_boosted => Some(strongest),
        Pedal::Brake if speed > 0.0 => Some(strongest),
        Pedal::Brake => None,
        _ => (wanted < 0.0).then_some(tuning.brake),
    };
    if let Some(strongest) = brakes {
        return Push::Brakes(wanted.clamp(-strongest, strongest) / WHEELS as f32);
    }
    if !chassis.drive.turns(mount.axle) {
        return Push::Engine(0.0);
    }
    let driven = chassis
        .wheels
        .iter()
        .filter(|m| chassis.drive.turns(m.axle))
        .count();
    Push::Engine(wanted.clamp(-strongest, strongest) / driven as f32)
}

fn stiffness(tuning: &Tuning) -> f32 {
    (tuning.gravity / tuning.sag).min(HARDEST)
}

/// What the wheels carry together when all of them are pressed this much.
fn spring(compression: f32, rising: f32, tuning: &Tuning) -> f32 {
    let stiffness = stiffness(tuning);
    let beyond = (compression - tuning.sag - TRAVEL).max(0.0);
    let damping = 2.0 * tuning.damping * stiffness.sqrt();
    let carried =
        stiffness * (compression - tuning.sag) + tuning.gravity + HARDENING * stiffness * beyond
            - damping * rising;
    carried.max(0.0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use input::{Button, Steer};
    use proptest::prelude::*;

    use super::*;
    use crate::Vehicle;
    use crate::chassis::Drive;
    use crate::time::STEP;

    const GO: Demand = Demand {
        input: DriveInput {
            steer: Steer::STRAIGHT,
            pedal: Pedal::Accelerate,
            acceleration: Acceleration::Automatic,
            drift: Button::Up,
            item: None,
        },
        is_boosted: false,
        drifter: None,
        reach: Reach::Free,
    };
    const BOOSTED: Demand = Demand {
        is_boosted: true,
        ..GO
    };

    fn with(pedal: Pedal) -> Demand {
        let input = DriveInput { pedal, ..GO.input };
        Demand { input, ..GO }
    }

    /// Almost straight, 10 metres wide.
    pub(crate) fn road(bank: f32, height: impl Fn(f32) -> f32) -> Track {
        let points: String = (0..48)
            .map(|i| {
                let angle = i as f32 / 48.0 * std::f32::consts::TAU;
                let (x, z) = (400.0 * angle.cos(), 400.0 * angle.sin());
                let y = height(angle);
                format!("{{ at = [{x}, {y}, {z}], width = 10, bank = {bank} }},")
            })
            .collect();
        Track::curved(&format!("theme = \"test\"\npoints = [{points}]")).unwrap()
    }

    fn flat() -> Track {
        road(0.0, |_| 0.0)
    }

    struct Rig {
        track: Track,
        body: Body,
        chassis: Chassis,
        spot: Spot,
    }

    impl Rig {
        fn on(track: Track, distance: f32) -> Self {
            let road = track.at(distance);
            Self {
                body: Body::at_rest(&road),
                spot: track.place(road.position, distance).spot(),
                chassis: *Vehicle::Clockwork.chassis(),
                track,
            }
        }

        fn moving(speed: f32) -> Self {
            let mut rig = Self::on(flat(), 50.0);
            rig.body.velocity = rig.body.forward() * speed;
            rig
        }

        fn aside(mut self, offset: f32) -> Self {
            self.body.position = self.track.at(self.spot).across(offset);
            self
        }

        /// Lifts the axle in front, or the one behind when negative.
        fn lifted(mut self, radians: f32) -> Self {
            self.body.orientation *= Quat::from_rotation_x(radians);
            self
        }

        fn forces(&self, demand: Demand) -> Forces {
            let footing = Footing {
                track: &self.track,
                spot: self.spot,
                road: self.track.at(self.spot),
                is_above: true,
            };
            weigh(
                &self.body,
                &self.chassis,
                footing,
                demand,
                &Tuning::default(),
            )
        }

        fn run(&mut self, demand: Demand, seconds: f32) {
            for _ in 0..(seconds / STEP) as u32 {
                let forces = self.forces(demand);
                self.body
                    .move_by(forces.total(), forces.twist, &self.chassis);
                self.spot = self.track.place(self.body.position, self.spot).spot();
            }
        }

        fn offset(&self) -> f32 {
            self.track.place(self.body.position, self.spot).offset
        }
    }

    #[test]
    fn a_kart_rests_on_any_road() {
        let roads = [
            flat(),
            road(15.0, |_| 0.0),
            road(0.0, |angle| 40.0 * angle.sin()),
        ];
        for track in roads {
            let mut rig = Rig::on(track, 50.0);
            rig.run(with(Pedal::Coast), 2.0);
            let settled = rig.body;
            rig.run(with(Pedal::Coast), 3.0);
            let moved = rig.body.position.distance(settled.position);
            assert!(moved < 0.05, "{moved}");
            assert!(rig.body.spin.length() < 0.01, "{:?}", rig.body);
            assert_eq!(rig.forces(GO).wheels.iter().flatten().count(), WHEELS);
        }
    }

    fn under(track: &Track, distance: f32, point: Vec3, is_above: bool) -> Option<Under> {
        let footing = Footing {
            track,
            spot: distance.into(),
            road: track.at(distance),
            is_above,
        };
        footing.under(point)
    }

    #[test]
    fn the_road_is_found_from_anywhere_near() {
        let house = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        for from in (0..700).step_by(7).map(|n| n as f32) {
            for ahead in [-2.0, 2.0] {
                let point = house.at(from + ahead).position;
                let Some(Under::Surface { height, ground, .. }) = under(&house, from, point, true)
                else {
                    panic!("nothing at {from}");
                };
                assert!(height.abs() < 0.02, "{from} {height}");
                assert_eq!(ground, Ground::Road);
            }
        }
    }

    #[test]
    fn the_ground_beside_the_lap_may_be_that_of_a_fork() {
        let house = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
        let has_road = |from: f32, side: f32| {
            let lap = house.at(from);
            let point = lap.across(side * (lap.half_width + track::VERGE + 0.5));
            matches!(
                under(&house, from, point, true),
                Some(Under::Surface {
                    ground: Ground::Road,
                    ..
                })
            )
        };
        let leaves = (408..440).any(|n| has_road(n as f32, 1.0) || has_road(n as f32, -1.0));
        assert!(leaves);
        assert!(!(100..200).any(|n| has_road(n as f32, 1.0) || has_road(n as f32, -1.0)));
    }

    #[test]
    fn a_point_in_the_road_leaves_it_by_the_way_it_came() {
        #[derive(Debug, PartialEq)]
        enum Way {
            Up,
            Down,
            Aside,
        }
        // The edge of the verge is 7 metres from the middle.
        for (inside, height, is_above, expected) in [
            (3.0, -0.5, true, Some((Way::Up, 0.5))),
            (0.4, -0.1, true, Some((Way::Up, 0.1))),
            (0.4, -0.55, true, Some((Way::Aside, 0.4))),
            (0.1, -0.3, true, Some((Way::Aside, 0.1))),
            (0.1, -0.3, false, Some((Way::Aside, 0.1))),
            (3.0, -0.5, false, Some((Way::Down, 0.1))),
            (3.0, -0.2, false, Some((Way::Up, 0.2))),
            (3.0, -0.7, true, None),
            (3.0, -4.0, true, None),
            (-0.1, -0.1, true, None),
            (-4.0, 0.0, true, None),
        ] {
            for side in [-1.0, 1.0] {
                let track = flat();
                let road = track.at(50.0);
                let point = road.across(side * (7.0 - inside)) + road.up() * height;
                let found = under(&track, 50.0, point, is_above).map(|under| match under {
                    Under::Surface { height, .. } => (Way::Up, -height),
                    Under::Behind { normal, depth } if normal.dot(road.up()) < -0.9 => {
                        (Way::Down, depth)
                    }
                    Under::Behind { normal, depth } => {
                        assert!(normal.dot(road.right * side) > 0.99, "{normal}");
                        (Way::Aside, depth)
                    }
                });
                let is_right = match (&found, &expected) {
                    (Some((way, depth)), Some((wanted, deep))) => {
                        way == wanted && (depth - deep).abs() < 0.01
                    }
                    (None, None) => true,
                    _ => false,
                };
                assert!(is_right, "{inside} {height} {is_above}: {found:?}");
            }
        }
    }

    #[test]
    fn a_wheel_over_the_edge_carries_nothing() {
        let forces = Rig::moving(10.0).aside(6.8).forces(GO);
        let stands = forces.wheels.map(|wheel| wheel.map(|wheel| wheel.ground));
        let verge = Some(Ground::Verge);
        assert_eq!(stands, [verge, None, verge, None]);
    }

    #[test]
    fn a_leaning_wheel_reaches_less_far() {
        let touches = |height: f32| {
            let mut rig = Rig::moving(0.0).lifted(1.0);
            // Its wheels behind are the lowest.
            let lowest = rig.body.orientation * rig.chassis.wheels[2].at;
            rig.body.position.y += height - lowest.y;
            rig.forces(GO).touches()
        };
        assert!(touches(0.04) && !touches(0.07));
    }

    #[test]
    fn a_sliding_wheel_holds_by_what_it_carries_and_stands_on() {
        let tuning = Tuning::default();
        for (offset, ground) in [(0.0, 1.0), (6.0, tuning.verge_hold)] {
            let mut rig = Rig::moving(10.0).aside(offset);
            rig.body.velocity += rig.body.orientation * Vec3::X * 15.0;
            let forces = rig.forces(with(Pedal::Coast));
            let wheels = [0, 2].map(|n| forces.wheels[n].unwrap());
            for (wheel, axle) in wheels.iter().zip([1.0, tuning.rear_hold]) {
                let hold = -wheel.force.dot(forces.right) / wheel.load;
                assert!((hold - tuning.hold * ground * axle).abs() < 1e-2, "{hold}");
            }
        }
    }

    #[test]
    fn a_drift_that_may_not_tip_the_kart_holds_less() {
        let held = |reach| {
            let mut rig = Rig::moving(20.0);
            rig.body.velocity += rig.body.orientation * Vec3::X * 15.0;
            let demand = Demand {
                drifter: Some(Drifter::Player),
                reach,
                ..with(Pedal::Coast)
            };
            rig.forces(demand).grip().abs() / Tuning::default().gravity
        };
        let tips = Vehicle::Clockwork.chassis().tipping();
        assert!(held(Reach::Free) > 1.0);
        let upright = held(Reach::Upright);
        assert!(upright < tips && upright > 0.5, "{upright} {tips}");
    }

    #[test]
    fn braking_and_pushing_move_the_weight() {
        let tuning = Tuning::default();
        let rig = Rig::moving(10.0);
        let [push, brake] = [GO, with(Pedal::Brake)].map(|demand| {
            let forces = rig.forces(demand);
            let local = rig.body.orientation.inverse() * forces.twist * rig.chassis.inertia;
            (forces.push, local.x)
        });
        let height = rig.chassis.centre_of_gravity.y;
        let expected = tuning.dive * height * (push.0 - brake.0);
        assert!((push.1 - brake.1 - expected).abs() < 0.05 * expected);
    }

    #[test]
    fn a_turned_wheel_pushes_where_it_points() {
        let mut rig = Rig::moving(10.0);
        rig.chassis.drive = Drive::Front;
        rig.body.steer = 0.4;
        let push = rig.forces(GO).push;
        assert!((push - Tuning::default().engine * 0.4_f32.cos()).abs() < 1e-3);
    }

    #[test]
    fn a_wheel_is_where_its_kart_has_it() {
        let rig = Rig::moving(10.0);
        for (wheel, mount) in rig.forces(GO).wheels.iter().zip(&rig.chassis.wheels) {
            let expected = rig.body.position + rig.body.orientation * mount.at;
            assert!(wheel.unwrap().at.distance(expected) < 1e-4);
        }
    }

    #[test]
    fn a_kart_turns_as_fast_as_told() {
        let tuning = Tuning::default();
        let mut rig = Rig::moving(6.0);
        rig.body.steer = lock(6.0, &tuning);
        rig.run(with(Pedal::Coast), 0.3);
        let speed = rig.body.speed();
        let turning = Turning::of(speed, Acceleration::Automatic, &rig.chassis, &tuning);
        let turns = -rig.body.spin.y;
        assert!(
            (turns / turning.rolling - 1.0).abs() < 0.1,
            "{turns} {turning:?}"
        );
    }

    #[test]
    fn springs_harden_only_at_the_end_of_their_travel() {
        let tuning = Tuning::default();
        let hardens = |pressed: f32| {
            let more = spring(tuning.sag + pressed + 0.01, 0.0, &tuning)
                - spring(tuning.sag + pressed, 0.0, &tuning);
            more / 0.01 / stiffness(&tuning)
        };
        for (pressed, expected) in [
            (-0.05, 1.0),
            (TRAVEL - 0.02, 1.0),
            (TRAVEL + 0.01, 1.0 + HARDENING),
        ] {
            assert!((hardens(pressed) - expected).abs() < 1e-2, "{pressed}");
        }
    }

    #[test]
    fn springs_without_bounce_come_to_rest_from_one_side() {
        let lowest = |damping| {
            let values = crate::Values {
                damping,
                ..crate::Values::default()
            };
            let tuning = Tuning::new(values).unwrap();
            let (mut pressed, mut rising) = (0.05, 0.0);
            let mut lowest = pressed;
            for _ in 0..12_000 {
                rising += (spring(tuning.sag + pressed, rising, &tuning) - tuning.gravity) * 1e-4;
                pressed -= rising * 1e-4;
                lowest = f32::min(lowest, pressed);
            }
            assert!(pressed.abs() < 1e-3, "{pressed}");
            lowest
        };
        assert!(lowest(1.0) > -1e-4 && lowest(0.6) < -1e-3);
    }

    #[test]
    fn wheels_in_the_air_neither_push_nor_brake() {
        let mut rig = Rig::moving(10.0);
        rig.body.position.y += 1.0;
        for demand in [GO, BOOSTED, with(Pedal::Brake)] {
            let forces = rig.forces(demand);
            assert_eq!(forces.total(), forces.gravity);
            assert_eq!((forces.push, forces.twist), (0.0, Vec3::ZERO));
        }
    }

    #[test]
    fn an_engine_needs_the_wheels_it_turns_on_the_ground() {
        let nose_down = Rig::moving(10.0).lifted(-0.3);
        for demand in [GO, BOOSTED] {
            assert!(Rig::moving(10.0).forces(demand).push > 5.0);
            let forces = nose_down.forces(demand);
            assert!(forces.touches());
            assert_eq!(forces.push, 0.0);
        }
        let coasting = DriveInput {
            pedal: Pedal::Coast,
            ..GO.input
        };
        let released = Demand {
            input: coasting,
            ..BOOSTED
        };
        assert_eq!(
            nose_down.forces(released).push,
            0.0,
            "nor does a boost brake"
        );

        // Every wheel brakes, and only those of the engine drive backwards.
        assert!(nose_down.forces(with(Pedal::Brake)).push < -5.0);
        let too_fast = Rig::moving(30.0).lifted(-0.3);
        assert!(too_fast.forces(GO).push < -1.0);
        let backwards = with(Pedal::Brake);
        assert!(Rig::moving(-1.0).forces(backwards).push < -5.0);
        assert_eq!(Rig::moving(-1.0).lifted(-0.3).forces(backwards).push, 0.0);

        let mut pulled = nose_down;
        pulled.chassis.drive = Drive::Front;
        assert!(pulled.forces(GO).push > 5.0);
    }

    #[test]
    fn steering_needs_the_wheels_in_front_on_the_ground_and_some_speed() {
        let steered = |mut rig: Rig| {
            let straight = rig.forces(GO);
            rig.body.steer = 0.2;
            let turned = rig.forces(GO);
            (turned.grip() - straight.grip()).abs()
        };
        assert!(steered(Rig::moving(10.0)) > 1.0);
        assert_eq!(steered(Rig::moving(10.0).lifted(0.3)), 0.0);
        assert!(steered(Rig::moving(0.0)) < 0.01);
    }

    #[test]
    fn two_wheels_on_the_verge_pull_to_their_side() {
        let after = |steer: f32| {
            let mut rig = Rig::moving(20.0).aside(5.0);
            rig.body.steer = steer * lock(20.0, &Tuning::default());
            let heading = rig.body.heading();
            rig.run(GO, 0.4);
            (rig.offset(), rig.body.heading() - heading)
        };
        let (offset, turned) = after(0.0);
        assert!(offset > 5.01 && turned > 0.0, "{offset} {turned}");
        let (offset, turned) = after(-0.5);
        assert!(offset < 5.0 && turned < 0.0, "{offset} {turned}");
    }

    #[test]
    fn a_wheel_that_pushes_holds_less() {
        let held = |drive, demand| {
            let mut rig = Rig::moving(10.0);
            rig.chassis.drive = drive;
            rig.body.velocity += rig.body.forward().cross(Vec3::Y) * 10.0;
            let forces = rig.forces(demand);
            let side = |wheel: Option<Wheel>| wheel.unwrap().force.dot(forces.right).abs();
            [0, 2].map(|wheel| side(forces.wheels[wheel]))
        };
        let coasting = held(Drive::Rear, with(Pedal::Coast));
        for (drive, pushing, free) in [(Drive::Rear, 1, 0), (Drive::Front, 0, 1)] {
            let forces = held(drive, GO);
            assert!((forces[free] - coasting[free]).abs() < 1e-3);
            assert!(forces[pushing] < 0.99 * coasting[pushing]);
        }
    }

    #[test]
    fn a_drift_turns_as_much_as_it_is_steered() {
        let of = |acceleration| {
            let tuning = Tuning::default();
            Turning::of(24.0, acceleration, Vehicle::Clockwork.chassis(), &tuning)
        };
        let (automatic, manual) = (of(Acceleration::Automatic), of(Acceleration::Manual));
        assert!(automatic.drifting(1.0) <= automatic.upright + 1e-4);
        assert!(manual.drifting(1.0) > manual.upright);
        for turning in [automatic, manual] {
            for steer in [-1.0, -0.3, 0.0, 0.6, 1.0] {
                let back = turning.steers_drift(turning.drifting(steer));
                assert!((back - steer).abs() < 1e-3, "{steer} {back}");
            }
        }
    }

    #[test]
    fn the_verge_slows_unless_boosted() {
        let push = |speed, demand| Rig::moving(speed).aside(6.0).forces(demand).push;
        let verge = Tuning::default().verge_speed;
        assert!(push(verge + 2.0, GO) < -1.0);
        assert!(push(verge - 2.0, GO) > 1.0);
        assert!(push(verge + 2.0, BOOSTED) > 1.0);
    }

    proptest! {
        #[test]
        fn forces_are_never_infinite(
            place in prop::array::uniform3(-20.0_f32..20.0),
            velocity in prop::array::uniform3(-60.0_f32..60.0),
            spin in prop::array::uniform3(-30.0_f32..30.0),
            axis in prop::array::uniform3(-1.0_f32..1.0),
            turned in 0.0_f32..6.3,
            steer in -1.0_f32..1.0,
            drifter in prop::sample::select(vec![None, Some(Drifter::Player), Some(Drifter::Kart)]),
        ) {
            let mut rig = Rig::moving(0.0);
            rig.body.position += Vec3::from(place) * Vec3::new(1.0, 0.05, 1.0);
            rig.body.velocity = velocity.into();
            rig.body.spin = spin.into();
            let axis = Vec3::from(axis).normalize_or(Vec3::X);
            rig.body.orientation = Quat::from_axis_angle(axis, turned);
            rig.body.steer = steer;
            rig.run(Demand { drifter, ..BOOSTED }, 0.5);
            prop_assert!(rig.body.position.is_finite() && rig.body.orientation.is_finite());
            prop_assert!(rig.body.velocity.length() < 200.0, "{:?}", rig.body);
        }
    }
}
