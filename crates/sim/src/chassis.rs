//! Where the weight and the wheels of a kart are. Metres, from the point between its wheels, on
//! the road. X is to the right and -Z ahead.

use glam::Vec3;

pub const WHEELS: usize = 4;
/// Against other karts, the body is two balls of [`crate::KART_RADIUS`].
pub const BALLS: [Vec3; 2] = [Vec3::new(0.0, 0.5, -0.4), Vec3::new(0.0, 0.5, 0.4)];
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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mount {
    pub axle: Axle,
    /// Where the wheel touches a flat road.
    pub at: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chassis {
    pub wheels: [Mount; WHEELS],
    pub drive: Drive,
    pub centre_of_gravity: Vec3,
    /// How far from each axis the weight is spread.
    pub(crate) spread: Vec3,
    /// What of the body can touch the ground.
    pub(crate) corners: [Vec3; CORNERS],
}

impl Chassis {
    /// The one of every kart for now. It tips only during a boost.
    pub const COMMON: Self = {
        const fn mount(axle: Axle, x: f32, z: f32) -> Mount {
            let at = Vec3::new(x, 0.0, z);
            Mount { axle, at }
        }
        const fn corners(x: f32, y: f32, z: f32) -> [Vec3; 4] {
            [
                Vec3::new(-x, y, -z),
                Vec3::new(x, y, -z),
                Vec3::new(-x, y, z),
                Vec3::new(x, y, z),
            ]
        }
        Self {
            wheels: [
                mount(Axle::Front, -0.76, -0.75),
                mount(Axle::Front, 0.76, -0.75),
                mount(Axle::Rear, -0.76, 0.75),
                mount(Axle::Rear, 0.76, 0.75),
            ],
            drive: Drive::Rear,
            centre_of_gravity: Vec3::new(0.0, 0.62, 0.0),
            spread: Vec3::new(0.6, 0.6, 0.5),
            corners: {
                let [belly, side, top] = [
                    corners(0.45, 0.25, 0.4),
                    corners(0.85, 0.35, 0.9),
                    corners(0.4, 1.15, 0.45),
                ];
                [
                    belly[0], belly[1], belly[2], belly[3], side[0], side[1], side[2], side[3],
                    top[0], top[1], top[2], top[3],
                ]
            },
        }
    };

    /// The sideways acceleration that tips it on a flat road, as a share of gravity.
    pub(crate) fn tipping(&self) -> f32 {
        let centre = self.centre_of_gravity;
        let across = self
            .wheels
            .iter()
            .map(|wheel| (wheel.at.x - centre.x).abs());
        across.fold(f32::INFINITY, f32::min) / centre.y
    }

    /// Between the axles.
    pub fn base(&self) -> f32 {
        let [front, _, rear, _] = &self.wheels;
        rear.at.z - front.at.z
    }
}
