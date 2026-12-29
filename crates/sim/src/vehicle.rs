//! The vehicles and what each one is good at. A new one is a line of `vehicles!`, a shape in
//! `models/karts.py` and a name in the texts of the game.

use serde::{Deserialize, Serialize};

use crate::chassis::{Chassis, Drive, Pair};
use crate::tuning::{Tuning, Values};

/// What a vehicle can be better or worse at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Speed,
    Acceleration,
    Handling,
    /// How fast it still goes next to the road.
    OffRoad,
    /// How hard it is to push.
    Weight,
}

impl Quality {
    pub const ALL: [Self; 5] = [
        Self::Speed,
        Self::Acceleration,
        Self::Handling,
        Self::OffRoad,
        Self::Weight,
    ];
}

/// Points in each [`Quality`]. Every vehicle has as many in all, so that none is simply better.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Character([u8; Quality::ALL.len()]);

impl Character {
    pub const MOST: u8 = 5;
    /// In a quality, for a vehicle that drives exactly as the [`Tuning`] says.
    const USUAL: u8 = 3;
    const BUDGET: u8 = Self::USUAL * Quality::ALL.len() as u8;

    /// Only used in constants, where a broken rule stops the build.
    const fn new(points: [u8; Quality::ALL.len()]) -> Self {
        let mut total = 0;
        let mut n = 0;
        while n < points.len() {
            assert!(points[n] >= 1 && points[n] <= Self::MOST);
            total += points[n];
            n += 1;
        }
        assert!(total == Self::BUDGET, "every vehicle has as many points");
        Self(points)
    }

    pub const fn points(self, quality: Quality) -> u8 {
        self.0[quality as usize]
    }

    /// Of the kart, as a share of the usual one.
    pub(crate) fn weight(self) -> f32 {
        self.scale(Quality::Weight, 0.25)
    }

    /// Above or below 1.0, by `step` for each point away from the usual.
    fn scale(self, quality: Quality, step: f32) -> f32 {
        1.0 + step * (f32::from(self.points(quality)) - f32::from(Self::USUAL))
    }
}

macro_rules! vehicles {
    ($($(#[doc = $what:literal])+ $name:ident: $speed:literal, $acceleration:literal, $handling:literal, $off_road:literal, $weight:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum Vehicle {
            $($(#[doc = $what])+ $name,)*
        }

        impl Vehicle {
            /// In the order players see them.
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            pub const fn character(self) -> Character {
                match self {
                    $(Self::$name => const { Character::new([$speed, $acceleration, $handling, $off_road, $weight]) },)*
                }
            }
        }
    };
}

vehicles! {
    // Speed, acceleration, handling, off-road, weight.
    /// A wind-up toy, average at everything.
    Clockwork: 3, 3, 3, 3, 3;
    /// A crate on the wheels of a pram.
    Soapbox: 2, 3, 5, 3, 2;
    /// A racing car of the thirties.
    Racer: 5, 3, 2, 2, 3;
    /// A small farm tractor.
    Tractor: 1, 4, 3, 3, 4;
}

impl Vehicle {
    /// For a player who chose nothing.
    pub const USUAL: Self = Self::Clockwork;

    /// Its wheels are those of `models/karts.py`.
    pub const fn chassis(self) -> &'static Chassis {
        const fn pair(out: f32, ahead: f32, radius: f32, width: f32) -> Pair {
            Pair {
                out,
                ahead,
                radius,
                width,
            }
        }
        const CLOCKWORK: Chassis = Chassis::new(
            Drive::Rear,
            pair(0.74, 0.82, 0.31, 0.26),
            pair(0.78, -0.62, 0.38, 0.36),
            0.48,
        );
        const SOAPBOX: Chassis = Chassis::new(
            Drive::Front,
            pair(0.76, 0.88, 0.36, 0.1),
            pair(0.76, -0.66, 0.42, 0.1),
            0.54,
        );
        const RACER: Chassis = Chassis::new(
            Drive::Rear,
            pair(0.8, 0.86, 0.42, 0.17),
            pair(0.8, -0.68, 0.46, 0.21),
            0.38,
        );
        const TRACTOR: Chassis = Chassis::new(
            Drive::All,
            pair(0.46, 1.02, 0.27, 0.2),
            pair(0.76, -0.55, 0.6, 0.34),
            0.56,
        );
        match self {
            Self::Clockwork => &CLOCKWORK,
            Self::Soapbox => &SOAPBOX,
            Self::Racer => &RACER,
            Self::Tractor => &TRACTOR,
        }
    }
}

impl Tuning {
    /// The same values for a vehicle of this character.
    pub fn suited(&self, character: Character) -> Self {
        let speed = character.scale(Quality::Speed, 0.0075);
        let engine = character.scale(Quality::Acceleration, 0.25);
        let handling = character.scale(Quality::Handling, 0.05);
        let off_road = character.scale(Quality::OffRoad, 0.2);
        let top_speed = self.top_speed * speed;
        let values = Values {
            top_speed,
            open_speed: self.open_speed * speed,
            boost_speed: self.boost_speed * speed,
            // Changed by hand, the ground may slow a kart less than its engine does.
            verge_speed: (self.verge_speed * off_road).min(top_speed),
            engine: self.engine * engine,
            settle: self.settle * engine,
            lock: self.lock * handling,
            steer_response: self.steer_response * handling,
            drift_angle: self.drift_angle * handling,
            drift_range: self.drift_range * handling,
            ..**self
        };
        Self::within(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tuning::KNOBS;

    #[test]
    fn the_usual_character_changes_nothing() {
        let tuning = Tuning::default();
        assert_eq!(tuning.suited(Vehicle::Clockwork.character()), tuning);
    }

    #[test]
    fn a_point_changes_what_its_quality_says_and_nothing_else() {
        let usual = Tuning::default();
        for (quality, expected) in [
            (
                Quality::Speed,
                &["top_speed", "open_speed", "boost_speed"][..],
            ),
            (Quality::Acceleration, &["engine", "settle"]),
            (
                Quality::Handling,
                &["lock", "steer_response", "drift_angle", "drift_range"],
            ),
            (Quality::OffRoad, &["verge_speed"]),
            (Quality::Weight, &[]),
        ] {
            for points in [1, 5] {
                let mut character = Character([Character::USUAL; Quality::ALL.len()]);
                character.0[quality as usize] = points;
                let suited = usual.suited(character);
                for knob in KNOBS {
                    let (before, after) = ((knob.get)(&usual), (knob.get)(&suited));
                    let moved = expected.contains(&knob.name);
                    assert_eq!(before != after, moved, "{} {quality:?}", knob.name);
                    assert!(!moved || (after > before) == (points == 5), "{}", knob.name);
                }
            }
        }
    }

    #[test]
    fn any_tuning_suits_every_vehicle() {
        for end in [
            KNOBS.iter().map(|k| *k.range.start()).collect::<Vec<_>>(),
            { KNOBS.iter().map(|k| *k.range.end()).collect() },
        ] {
            let mut values = Values::default();
            for (knob, value) in KNOBS.iter().zip(end) {
                (knob.set)(&mut values, value);
            }
            let tuning = Tuning::new(values).unwrap();
            for vehicle in Vehicle::ALL {
                let suited = tuning.suited(vehicle.character());
                assert_eq!(Tuning::new(*suited), Ok(suited), "{vehicle:?}");
            }
        }
    }
}
