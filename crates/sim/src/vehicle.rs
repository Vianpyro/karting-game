//! The vehicles and what each one is good at. A new one is a line of `vehicles!`, a shape in
//! `models/karts.py` and a name in the texts of the game.

use serde::{Deserialize, Serialize};
use track::GRID_PLACES;

use crate::race::{GridSize, GridSizeError, KartId};
use crate::tuning::{Tuning, Values};

/// What a vehicle can be better or worse at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quality {
    Speed,
    Acceleration,
    Handling,
    /// How fast it still goes next to the road.
    OffRoad,
}

impl Quality {
    pub const ALL: [Self; 4] = [
        Self::Speed,
        Self::Acceleration,
        Self::Handling,
        Self::OffRoad,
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

    /// Above or below 1.0, by `step` for each point away from the usual.
    fn scale(self, quality: Quality, step: f32) -> f32 {
        1.0 + step * (f32::from(self.points(quality)) - f32::from(Self::USUAL))
    }
}

macro_rules! vehicles {
    ($($(#[doc = $what:literal])+ $name:ident: $speed:literal, $acceleration:literal, $handling:literal, $off_road:literal;)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum Vehicle {
            $($(#[doc = $what])+ $name,)*
        }

        impl Vehicle {
            /// In the order players see them.
            pub const ALL: &[Self] = &[$(Self::$name,)*];

            pub const fn character(self) -> Character {
                match self {
                    $(Self::$name => const { Character::new([$speed, $acceleration, $handling, $off_road]) },)*
                }
            }
        }
    };
}

vehicles! {
    // Speed, acceleration, handling, off-road.
    /// A wind-up toy, average at everything.
    Clockwork: 3, 3, 3, 3;
    /// A crate on the wheels of a pram.
    Soapbox: 2, 3, 5, 2;
    /// A racing car of the thirties.
    Racer: 5, 3, 2, 2;
    /// A small farm tractor.
    Tractor: 2, 4, 2, 4;
}

impl Vehicle {
    /// For a kart that nobody chose. They take turns along the grid.
    pub fn of_place(place: usize) -> Self {
        Self::ALL[place % Self::ALL.len()]
    }
}

impl Tuning {
    /// The same values for a vehicle of this character.
    pub fn suited(&self, character: Character) -> Self {
        let speed = character.scale(Quality::Speed, 0.015);
        let engine = character.scale(Quality::Acceleration, 0.25);
        let handling = character.scale(Quality::Handling, 0.05);
        let off_road = character.scale(Quality::OffRoad, 0.2);
        let top_speed = self.top_speed * speed;
        let values = Values {
            top_speed,
            boost_speed: self.boost_speed * speed,
            // Changed by hand, the ground may slow a kart less than its engine does.
            verge_speed: (self.verge_speed * off_road).min(top_speed),
            engine: self.engine * engine,
            settle: self.settle * engine,
            turn: self.turn * handling,
            turn_response: self.turn_response * handling,
            drift_turn: self.drift_turn * handling,
            drift_range: self.drift_range * handling,
            ..**self
        };
        Self::within(values)
    }
}

/// The vehicle of each kart of a race.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Vehicle>", into = "Vec<Vehicle>")]
pub struct Grid(Vec<Vehicle>);

impl Grid {
    pub fn size(&self) -> GridSize {
        // Checked when it was made.
        GridSize::new(self.0.len()).unwrap_or(GridSize::FULL)
    }

    pub fn vehicle(&self, kart: KartId) -> Vehicle {
        let known = self.0.get(kart.index()).copied();
        known.unwrap_or_else(|| Vehicle::of_place(kart.index()))
    }

    pub fn vehicles(&self) -> &[Vehicle] {
        &self.0
    }

    /// `chosen` come first, and the other places have those nobody chose.
    pub fn filled(chosen: impl IntoIterator<Item = Vehicle>, size: GridSize) -> Self {
        let others = (0..).map(Vehicle::of_place);
        let mut vehicles: Vec<_> = others.take(size.get()).collect();
        for (place, vehicle) in vehicles.iter_mut().zip(chosen) {
            *place = vehicle;
        }
        Self(vehicles)
    }
}

impl TryFrom<Vec<Vehicle>> for Grid {
    type Error = GridSizeError;

    fn try_from(vehicles: Vec<Vehicle>) -> Result<Self, GridSizeError> {
        match vehicles.len() {
            1..=GRID_PLACES => Ok(Self(vehicles)),
            _ => Err(GridSizeError),
        }
    }
}

impl From<Grid> for Vec<Vehicle> {
    fn from(grid: Grid) -> Self {
        grid.0
    }
}

/// Karts that all drive as the [`Tuning`] says.
impl From<GridSize> for Grid {
    fn from(size: GridSize) -> Self {
        Self(vec![Vehicle::Clockwork; size.get()])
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
            (Quality::Speed, &["top_speed", "boost_speed"][..]),
            (Quality::Acceleration, &["engine", "settle"]),
            (
                Quality::Handling,
                &["turn", "turn_response", "drift_turn", "drift_range"],
            ),
            (Quality::OffRoad, &["verge_speed"]),
        ] {
            for points in [1, 5] {
                let mut character = Character([Character::USUAL; 4]);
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

    #[test]
    fn chosen_vehicles_come_before_the_others() {
        let size = GridSize::new(6).unwrap();
        let grid = Grid::filled([Vehicle::Tractor, Vehicle::Tractor], size);
        let mut expected: Vec<_> = (0..6).map(Vehicle::of_place).collect();
        expected[..2].fill(Vehicle::Tractor);
        assert_eq!(grid.vehicles(), expected);
        assert_eq!(grid.size(), size);
        let crowd = [Vehicle::Racer; 12];
        assert_eq!(Grid::filled(crowd, size).vehicles(), &crowd[..6]);
    }

    #[test]
    fn a_grid_travels_as_its_vehicles() {
        for count in [0, 11] {
            let vehicles = vec![Vehicle::Racer; count];
            assert_eq!(Grid::try_from(vehicles), Err(GridSizeError));
        }
        let vehicles = vec![Vehicle::Racer, Vehicle::Soapbox];
        let grid = Grid::try_from(vehicles.clone()).unwrap();
        assert_eq!(Vec::from(grid), vehicles);
    }
}
