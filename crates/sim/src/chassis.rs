//! Where the weight and the wheels of a kart are. Metres, from the point between its wheels, on
//! the road. X is to the right and -Z ahead.

use glam::Vec3;

use crate::tuning::KART_RADIUS;

pub const WHEELS: usize = 4;
const CORNERS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axle {
    Front,
    Rear,
}

/// The wheels that the engine turns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drive {
    Front,
    Rear,
    All,
}

impl Drive {
    pub(crate) fn turns(self, axle: Axle) -> bool {
        match self {
            Self::Front => axle == Axle::Front,
            Self::Rear => axle == Axle::Rear,
            Self::All => true,
        }
    }
}

/// A wheel and the place it has on its kart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mount {
    pub axle: Axle,
    /// Where the wheel touches a flat road.
    pub at: Vec3,
    pub radius: f32,
    pub width: f32,
    /// Of the weight of a kart at rest.
    pub(crate) share: f32,
}

/// A part that other karts bump into.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub at: Vec3,
    pub radius: f32,
}

/// The two wheels of an axle, as in `models/karts.py`.
#[derive(Clone, Copy)]
pub(crate) struct Pair {
    /// From the middle of the kart.
    pub(crate) out: f32,
    pub(crate) ahead: f32,
    pub(crate) radius: f32,
    pub(crate) width: f32,
}

impl Pair {
    /// Share of the weight of a kart in both wheels.
    const fn weight(self) -> f32 {
        /// For each cubic metre of wheels.
        const DENSITY: f32 = 1.2;
        2.0 * DENSITY * self.radius * self.radius * self.width
    }

    const fn mounts(self, axle: Axle, share: f32) -> [Mount; 2] {
        const fn mount(pair: Pair, axle: Axle, share: f32, side: f32) -> Mount {
            Mount {
                axle,
                at: Vec3::new(side * pair.out, 0.0, -pair.ahead),
                radius: pair.radius,
                width: pair.width,
                share: share / 2.0,
            }
        }
        [
            mount(self, axle, share, -1.0),
            mount(self, axle, share, 1.0),
        ]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chassis {
    /// Those in front come first.
    pub wheels: [Mount; WHEELS],
    pub drive: Drive,
    pub centre_of_gravity: Vec3,
    /// How hard it is to turn around each axis, for each kilogram.
    pub(crate) inertia: Vec3,
    /// What of the kart can touch the ground, besides the tread of its wheels.
    pub(crate) corners: [Vec3; CORNERS],
}

impl Chassis {
    /// `height` is that of the weight of the body and its driver, which is over the middle.
    pub(crate) const fn new(drive: Drive, front: Pair, rear: Pair, height: f32) -> Self {
        /// How far from its middle the weight of the body is spread.
        const SPREAD: Vec3 = Vec3::new(0.5, 0.42, 0.4);
        let body = 1.0 - front.weight() - rear.weight();
        let centre = Vec3::new(
            0.0,
            body * height + front.weight() * front.radius + rear.weight() * rear.radius,
            -front.weight() * front.ahead - rear.weight() * rear.ahead,
        );

        let mut inertia = Vec3::ZERO;
        let parts = [
            (body, SPREAD, Vec3::new(0.0, height, 0.0)),
            (
                front.weight(),
                Vec3::ZERO,
                Vec3::new(front.out, front.radius, -front.ahead),
            ),
            (
                rear.weight(),
                Vec3::ZERO,
                Vec3::new(rear.out, rear.radius, -rear.ahead),
            ),
        ];
        let mut n = 0;
        while n < parts.len() {
            let (weight, spread, at) = parts[n];
            let (x, y, z) = (at.x, at.y - centre.y, at.z - centre.z);
            inertia.x += weight * (spread.x * spread.x + y * y + z * z);
            inertia.y += weight * (spread.y * spread.y + x * x + z * z);
            inertia.z += weight * (spread.z * spread.z + x * x + y * y);
            n += 1;
        }

        let base = front.ahead - rear.ahead;
        let on_front = (-centre.z - rear.ahead) / base;
        let [front_left, front_right] = front.mounts(Axle::Front, on_front);
        let [rear_left, rear_right] = rear.mounts(Axle::Rear, 1.0 - on_front);

        const fn corners(x: f32, y: f32, z: f32) -> [Vec3; 2] {
            [Vec3::new(-x, y, z), Vec3::new(x, y, z)]
        }
        const fn hubs(pair: Pair) -> [Vec3; 2] {
            corners(pair.out + pair.width / 2.0, pair.radius, -pair.ahead)
        }
        let ([a, b], [c, d]) = (corners(0.45, 0.25, -0.4), corners(0.45, 0.25, 0.4));
        let ([e, f], [g, h]) = (corners(0.4, 1.15, -0.45), corners(0.4, 1.15, 0.45));
        let ([i, j], [k, l]) = (hubs(front), hubs(rear));
        Self {
            wheels: [front_left, front_right, rear_left, rear_right],
            drive,
            centre_of_gravity: centre,
            inertia,
            corners: [a, b, c, d, e, f, g, h, i, j, k, l],
        }
    }

    /// The sideways acceleration that tips it on a flat road, as a share of gravity.
    pub fn tipping(&self) -> f32 {
        let [_, front, _, rear] = &self.wheels;
        // It tips over the line between the two wheels of a side.
        let across = front.at.x * front.share * 2.0 + rear.at.x * rear.share * 2.0;
        across / self.centre_of_gravity.y
    }

    /// Between the axles.
    pub fn base(&self) -> f32 {
        let [front, _, rear, _] = &self.wheels;
        rear.at.z - front.at.z
    }

    /// Two for the body, then one for each wheel, as far out as its side.
    pub fn balls(&self) -> [Ball; 2 + WHEELS] {
        let body = |z| Ball {
            at: Vec3::new(0.0, 0.5, z),
            radius: KART_RADIUS,
        };
        let [a, b, c, d] = self.wheels.map(|wheel| {
            let out = wheel.at.x.abs() + wheel.width / 2.0 - wheel.radius;
            let x = if wheel.at.x < 0.0 { -out } else { out };
            Ball {
                at: Vec3::new(x, wheel.radius, wheel.at.z),
                radius: wheel.radius,
            }
        });
        [body(-0.4), body(0.4), a, b, c, d]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Vehicle;

    #[test]
    fn the_weight_of_a_kart_at_rest_is_on_its_wheels() {
        for vehicle in Vehicle::ALL {
            let chassis = vehicle.chassis();
            let wheels = &chassis.wheels;
            assert!(wheels.iter().all(|wheel| wheel.share > 0.1), "{vehicle:?}");
            assert!((wheels.iter().map(|wheel| wheel.share).sum::<f32>() - 1.0).abs() < 1e-5);
            let over: Vec3 = wheels.iter().map(|wheel| wheel.at * wheel.share).sum();
            let centre = chassis.centre_of_gravity;
            assert!(
                (over - centre.with_y(0.0)).length() < 1e-5,
                "{over} {centre}"
            );
        }
    }

    #[test]
    fn heavy_wheels_pull_the_weight_towards_them() {
        let pair = |ahead, radius| Pair {
            out: 0.7,
            ahead,
            radius,
            width: 0.3,
        };
        let even = Chassis::new(Drive::Rear, pair(0.7, 0.3), pair(-0.7, 0.3), 0.5);
        let heavy = Chassis::new(Drive::Rear, pair(0.7, 0.3), pair(-0.7, 0.5), 0.5);
        assert!(even.centre_of_gravity.z.abs() < 1e-6 && even.centre_of_gravity.y < 0.5);
        assert!(heavy.centre_of_gravity.z > 0.05);
        assert!(heavy.wheels[2].share > heavy.wheels[0].share);
        assert!(heavy.inertia.y > even.inertia.y);
    }

    #[test]
    fn the_balls_of_the_wheels_reach_their_sides_and_the_road() {
        for vehicle in Vehicle::ALL {
            let chassis = vehicle.chassis();
            let [_, _, wheels @ ..] = chassis.balls();
            for (ball, wheel) in wheels.iter().zip(&chassis.wheels) {
                let side = wheel.at.x.abs() + wheel.width / 2.0;
                assert!((ball.at.x.abs() + ball.radius - side).abs() < 1e-5);
                assert!(ball.at.x * wheel.at.x > 0.0);
                assert_eq!(ball.at.y, ball.radius);
            }
        }
    }
}
