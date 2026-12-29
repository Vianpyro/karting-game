//! What a driver can ask of a kart, whatever the device, a bot or a recorded race.

/// From -1.0, full left, to 1.0, full right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Steer(f32);

impl Steer {
    pub const STRAIGHT: Self = Self(0.0);

    /// Out of range values are clamped, and a value that is not a number steers straight.
    pub fn new(value: f32) -> Self {
        if value.is_nan() {
            Self::STRAIGHT
        } else {
            Self(value.clamp(-1.0, 1.0))
        }
    }

    pub fn get(self) -> f32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pedal {
    #[default]
    Coast,
    Accelerate,
    Brake,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Button {
    #[default]
    Up,
    Down,
}

/// Whether the kart accelerates and drifts alone. By hand, a drift may tip it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Acceleration {
    #[default]
    Automatic,
    Manual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Throw {
    Forward,
    Backward,
}

/// One tick of driving.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DriveInput {
    pub steer: Steer,
    pub pedal: Pedal,
    pub acceleration: Acceleration,
    pub drift: Button,
    pub item: Option<Throw>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steer_stays_in_range() {
        assert_eq!(Steer::new(0.25).get(), 0.25);
        assert_eq!(Steer::new(-7.0).get(), -1.0);
        assert_eq!(Steer::new(f32::INFINITY).get(), 1.0);
        assert_eq!(Steer::new(f32::NAN), Steer::STRAIGHT);
    }
}
