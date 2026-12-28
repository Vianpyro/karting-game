//! What each wheel does to its kart. Forces are given for each kilogram, as accelerations.

use glam::{Quat, Vec3};
use input::{DriveInput, Pedal};
use track::{Sample, Spot, Track};

use crate::chassis::{Axle, Chassis, Mount, WHEELS};
use crate::kart::Body;
use crate::time::STEP;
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
    pub(crate) is_drifting: bool,
}

/// The place of the kart, from which its wheels look for the ground.
#[derive(Clone, Copy)]
pub(crate) struct Footing<'a> {
    pub(crate) track: &'a Track,
    pub(crate) spot: Spot,
    pub(crate) road: Sample,
}

impl Footing<'_> {
    /// The road under a wheel, and how high the wheel is above it.
    fn under(&self, point: Vec3) -> Option<(Vec3, f32, Ground)> {
        let from_kart = point - self.road.position;
        let mut spot = self.spot;
        spot.distance += from_kart.dot(self.road.forward);
        let mut road = self.track.at(spot);
        let across = |road: &Sample| (point - road.position).dot(road.right).abs();
        if across(&road) > road.half_width {
            // Another road may start or end here.
            road = self.track.at(self.track.place(point, self.spot).spot());
        }
        let up = road.up();
        let height = (point - road.position).dot(up);
        let ground = match across(&road) - road.half_width {
            beyond if beyond <= 0.0 => Ground::Road,
            beyond if beyond <= track::VERGE => Ground::Verge,
            _ => return None,
        };
        (height > -ROAD_THICKNESS).then_some((up, height, ground))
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
    /// In a drift that is not steered.
    pub drift: f32,
    /// Added or removed by steering the drift.
    pub drift_range: f32,
}

impl Turning {
    pub(crate) fn of(speed: f32, chassis: &Chassis, tuning: &Tuning) -> Self {
        Self {
            rolling: lock(speed, tuning).tan() * speed.abs() / chassis.base(),
            drift: tuning.drift_angle * tuning.grip,
            drift_range: tuning.drift_range * tuning.grip,
        }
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
    let steering = Quat::from_rotation_y(-angle(body, demand.is_drifting));
    let speed = body.velocity.dot(forward);
    let climb = gravity.dot(forward);

    let mut forces = Forces {
        forward,
        right,
        gravity,
        wheels: [None; WHEELS],
        push: 0.0,
        target: engine(demand, Ground::Road, tuning).0,
        twist: Vec3::ZERO,
    };
    let mut moment = Vec3::ZERO;
    for (wheel, mount) in forces.wheels.iter_mut().zip(&chassis.wheels) {
        let arm = body.orientation * mount.at;
        let at = body.position + arm;
        let Some((normal, height, ground)) = footing.under(at) else {
            continue;
        };
        let velocity = body.velocity + body.spin.cross(arm);
        let load = spring(body, normal, height, velocity, tuning);
        if load <= 0.0 {
            continue;
        }
        let points = match mount.axle {
            Axle::Front => body.orientation * (steering * Vec3::NEG_Z),
            Axle::Rear => body.forward(),
        };
        let ahead = points.reject_from(normal).normalize_or(forward);
        let aside = ahead.cross(normal);

        let (target, strongest) = engine(demand, ground, tuning);
        let wanted = (target - speed) * tuning.settle - climb;
        let (push, eaten) = pushed(mount, chassis, demand, speed, wanted, strongest, tuning);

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
        let hold = hold * (1.0 - eaten * eaten).sqrt();
        let grip = match mount.axle {
            Axle::Rear if demand.is_drifting => tuning.drift_grip,
            _ => tuning.grip,
        };
        let slide = velocity.dot(aside);
        // Following the load here would spin a kart that brakes in a turn, its weight going ahead.
        let side = (-slide * grip - gravity.dot(aside)) / WHEELS as f32;
        let side = side.clamp(-hold, hold);

        let along = ahead * push;
        let across = normal * load + aside * side;
        let from_centre = arm - centre;
        // Closer to the centre, a push turns the kart and moves its weight less.
        let closer = right * from_centre.dot(right) * (1.0 - tuning.one_sided)
            + normal * from_centre.dot(normal) * (1.0 - tuning.dive);
        moment += from_centre.cross(across) + (from_centre - closer).cross(along);
        forces.push += push * ahead.dot(forward);
        *wheel = Some(Wheel {
            at,
            ground,
            load,
            force: along + across,
            slide,
        });
    }
    let local = body.orientation.inverse() * moment;
    forces.twist = body.orientation * (local / (chassis.spread * chassis.spread));
    forces
}

/// The speed that the driver asks for on this ground, and how strongly.
fn engine(demand: Demand, ground: Ground, tuning: &Tuning) -> (f32, f32) {
    match (demand.input.pedal, ground) {
        (Pedal::Brake, _) => (-tuning.reverse_speed, tuning.brake),
        _ if demand.is_boosted => (tuning.boost_speed, tuning.boost_engine),
        (Pedal::Accelerate, Ground::Road) => (tuning.top_speed, tuning.engine),
        (Pedal::Accelerate, Ground::Verge) => (tuning.verge_speed, tuning.engine),
        (Pedal::Coast, _) => (0.0, tuning.rolling_drag),
    }
}

/// What a wheel gives along its direction, and what of it comes from the engine. Every wheel
/// brakes, but only some are turned by the engine.
fn pushed(
    mount: &Mount,
    chassis: &Chassis,
    demand: Demand,
    speed: f32,
    wanted: f32,
    strongest: f32,
    tuning: &Tuning,
) -> (f32, f32) {
    let brakes = match demand.input.pedal {
        Pedal::Coast if !demand.is_boosted => Some(strongest),
        Pedal::Brake if speed > 0.0 => Some(strongest),
        Pedal::Brake => None,
        _ => (wanted < 0.0).then_some(tuning.brake),
    };
    if let Some(strongest) = brakes {
        return (wanted.clamp(-strongest, strongest) / WHEELS as f32, 0.0);
    }
    if !chassis.drive.turns(mount.axle) {
        return (0.0, 0.0);
    }
    let driven = chassis
        .wheels
        .iter()
        .filter(|m| chassis.drive.turns(m.axle))
        .count();
    let push = wanted.clamp(-strongest, strongest) / driven as f32;
    (push, push.abs())
}

/// What a wheel carries, 0 in the air.
fn spring(body: &Body, normal: Vec3, height: f32, velocity: Vec3, tuning: &Tuning) -> f32 {
    let leaning = (body.orientation * Vec3::Y).dot(normal);
    if leaning < FLATTEST {
        return 0.0;
    }
    let compression = tuning.sag - height / leaning;
    if compression <= 0.0 {
        return 0.0;
    }
    let stiffness = tuning.gravity / tuning.sag;
    let softened = stiffness.min(HARDEST);
    let beyond = (compression - tuning.sag - TRAVEL).max(0.0);
    let damping = 2.0 * tuning.damping * softened.sqrt();
    let carried =
        softened * (compression - tuning.sag) + tuning.gravity + HARDENING * softened * beyond
            - damping * velocity.dot(normal);
    carried.max(0.0) / WHEELS as f32
}

impl Body {
    /// Moves freely for a tick under these forces.
    pub(crate) fn move_by(&mut self, total: Vec3, twist: Vec3, chassis: &Chassis) {
        let centre = self.orientation * chassis.centre_of_gravity;
        let velocity = self.velocity + self.spin.cross(centre) + total * STEP;
        let middle = self.position + centre + velocity * STEP;
        self.spin += twist * STEP;
        let turned = Quat::from_scaled_axis(self.spin * STEP) * self.orientation;
        self.orientation = turned.normalize();
        let centre = self.orientation * chassis.centre_of_gravity;
        self.position = middle - centre;
        self.velocity = velocity - self.spin.cross(centre);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use input::{Button, Steer};
    use proptest::prelude::*;

    use super::*;
    use crate::chassis::Drive;

    const GO: Demand = Demand {
        input: DriveInput {
            steer: Steer::STRAIGHT,
            pedal: Pedal::Accelerate,
            drift: Button::Up,
            item: None,
        },
        is_boosted: false,
        is_drifting: false,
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
    fn road(bank: f32, height: impl Fn(f32) -> f32) -> Track {
        let points: String = (0..48)
            .map(|i| {
                let angle = i as f32 / 48.0 * std::f32::consts::TAU;
                let (x, z) = (400.0 * angle.cos(), 400.0 * angle.sin());
                let y = height(angle);
                format!("{{ at = [{x}, {y}, {z}], width = 10, bank = {bank} }},")
            })
            .collect();
        Track::parse(&format!("theme = \"test\"\npoints = [{points}]")).unwrap()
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
                chassis: Chassis::COMMON,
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
        assert!(nose_down.forces(with(Pedal::Brake)).push < -5.0);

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
            is_drifting: bool,
        ) {
            let mut rig = Rig::moving(0.0);
            rig.body.position += Vec3::from(place) * Vec3::new(1.0, 0.05, 1.0);
            rig.body.velocity = velocity.into();
            rig.body.spin = spin.into();
            let axis = Vec3::from(axis).normalize_or(Vec3::X);
            rig.body.orientation = Quat::from_axis_angle(axis, turned);
            rig.body.steer = steer;
            rig.run(Demand { is_drifting, ..BOOSTED }, 0.5);
            prop_assert!(rig.body.position.is_finite() && rig.body.orientation.is_finite());
            prop_assert!(rig.body.velocity.length() < 200.0, "{:?}", rig.body);
        }
    }
}
