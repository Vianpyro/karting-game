//! Where the weight and the wheels of a kart are. Metres, from the point between its wheels, on
//! the road. X is to the right and -Z ahead.

use glam::Vec3;

pub const WHEELS: usize = 4;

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
}

impl Chassis {
    /// The one of every kart for now. Its weight is too low to tip on a flat road.
    pub const COMMON: Self = {
        const fn mount(axle: Axle, x: f32, z: f32) -> Mount {
            let at = Vec3::new(x, 0.0, z);
            Mount { axle, at }
        }
        Self {
            wheels: [
                mount(Axle::Front, -0.76, -0.75),
                mount(Axle::Front, 0.76, -0.75),
                mount(Axle::Rear, -0.76, 0.75),
                mount(Axle::Rear, 0.76, 0.75),
            ],
            drive: Drive::Rear,
            centre_of_gravity: Vec3::new(0.0, 0.3, 0.0),
            spread: Vec3::new(0.6, 0.6, 0.5),
        }
    };

    /// Between the axles.
    pub fn base(&self) -> f32 {
        let [front, _, rear, _] = &self.wheels;
        rear.at.z - front.at.z
    }
}
