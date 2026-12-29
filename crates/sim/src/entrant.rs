//! Who takes part in a race: a driver in a vehicle, on each place of the grid.

use serde::{Deserialize, Serialize};
use thiserror::Error;
use track::{CupId, GRID_PLACES};

use crate::race::{GridSize, GridSizeError};
use crate::vehicle::Vehicle;

macro_rules! drivers {
    ($($name:ident)*) => {
        /// Who sits in a vehicle, named after what they wear. It changes nothing to how it drives.
        /// A new one is a name here, a hat in `models/drivers.py` and a name in the texts.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum Driver {
            $($name,)*
        }

        impl Driver {
            /// In the order players see them.
            pub const ALL: &[Self] = &[$(Self::$name,)*];
        }
    };
}

drivers! { Helmet Aviator Chef Crown Beanie Straw Buns Curls Wizard Propeller }

const _: () = assert!(
    Driver::ALL.len() >= GRID_PLACES,
    "a full grid has different drivers"
);

/// On one place of the grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Entrant {
    pub vehicle: Vehicle,
    pub driver: Driver,
}

impl Entrant {
    /// For a bot. Vehicles take turns along the grid, and drivers differ.
    pub fn of_place(place: usize) -> Self {
        Self {
            vehicle: Vehicle::ALL[place % Vehicle::ALL.len()],
            driver: Driver::ALL[place % Driver::ALL.len()],
        }
    }
}

/// What a player chose so far. Without a choice, the vehicle is the usual one and the driver depends
/// on their place, so that friends differ even when they play from several stations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Wish {
    pub vehicle: Option<Vehicle>,
    pub driver: Option<Driver>,
}

impl Wish {
    pub fn at(self, place: usize) -> Entrant {
        Entrant {
            vehicle: self.vehicle.unwrap_or(Vehicle::USUAL),
            driver: self.driver.unwrap_or(Entrant::of_place(place).driver),
        }
    }
}

/// What a player says before each race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Readiness {
    #[default]
    Preparing,
    Ready,
}

impl Readiness {
    pub fn other(self) -> Self {
        match self {
            Self::Preparing => Self::Ready,
            Self::Ready => Self::Preparing,
        }
    }
}

/// The same, with the vote of a player. Whoever votes is ready.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stance {
    #[default]
    Preparing,
    Ready,
    Voted(CupId),
}

impl Stance {
    pub fn readiness(&self) -> Readiness {
        match self {
            Self::Preparing => Readiness::Preparing,
            Self::Ready | Self::Voted(_) => Readiness::Ready,
        }
    }

    /// Says ready, or takes back whatever was said.
    pub fn other(&self) -> Self {
        match self {
            Self::Preparing => Self::Ready,
            Self::Ready | Self::Voted(_) => Self::Preparing,
        }
    }

    pub fn vote(&self) -> Option<&CupId> {
        match self {
            Self::Voted(cup) => Some(cup),
            Self::Preparing | Self::Ready => None,
        }
    }
}

/// Who chooses the next race of a room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Governance {
    /// All the players, who vote.
    #[default]
    Together,
    Host,
}

/// Someone who plays on a station, before a race.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Player {
    pub wish: Wish,
    pub stance: Stance,
}

/// The entrant of each kart of a race, and where it starts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<(Entrant, u8)>", into = "Vec<(Entrant, u8)>")]
pub struct Grid {
    entrants: Vec<Entrant>,
    /// The place of each kart, 0 being the closest to the start line. Each is taken once.
    places: Vec<usize>,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum GridError {
    #[error(transparent)]
    Size(#[from] GridSizeError),
    #[error("two karts start at the same place, or one starts out of the grid")]
    Places,
}

impl Grid {
    pub fn size(&self) -> GridSize {
        // Checked when it was made.
        GridSize::new(self.entrants.len()).unwrap_or(GridSize::FULL)
    }

    pub fn entrants(&self) -> &[Entrant] {
        &self.entrants
    }

    /// Where each kart starts. Place 0 is the closest to the start line.
    pub fn places(&self) -> &[usize] {
        &self.places
    }

    /// The same entrants, who start in another order. `below` gives a number below its argument.
    pub fn shuffled(mut self, mut below: impl FnMut(usize) -> usize) -> Self {
        for last in (1..self.places.len()).rev() {
            self.places.swap(last, below(last + 1).min(last));
        }
        self
    }

    fn in_order(entrants: Vec<Entrant>) -> Self {
        Self {
            places: (0..entrants.len()).collect(),
            entrants,
        }
    }

    /// `players` have the first karts, and bots the others. They leave its driver to a player.
    pub fn filled(players: impl IntoIterator<Item = Entrant>, size: GridSize) -> Self {
        let mut all: Vec<_> = players.into_iter().take(size.get()).collect();
        let bots = (all.len()..size.get()).map(Entrant::of_place);
        let players = all.clone();
        let is_taken = |driver| players.iter().any(|player| player.driver == driver);
        let is_usual = |driver| bots.clone().any(|bot| bot.driver == driver);
        let free = Driver::ALL.iter().copied();
        let mut free = free.filter(|driver| !is_taken(*driver) && !is_usual(*driver));
        all.extend(bots.clone().map(|bot| {
            Entrant {
                driver: Some(bot.driver)
                    .filter(|driver| !is_taken(*driver))
                    .or_else(|| free.next())
                    .unwrap_or(bot.driver),
                ..bot
            }
        }));
        Self::in_order(all)
    }
}

impl TryFrom<Vec<Entrant>> for Grid {
    type Error = GridSizeError;

    fn try_from(entrants: Vec<Entrant>) -> Result<Self, GridSizeError> {
        match entrants.len() {
            1..=GRID_PLACES => Ok(Self::in_order(entrants)),
            _ => Err(GridSizeError),
        }
    }
}

impl TryFrom<Vec<(Entrant, u8)>> for Grid {
    type Error = GridError;

    fn try_from(karts: Vec<(Entrant, u8)>) -> Result<Self, GridError> {
        let (entrants, places): (Vec<_>, Vec<_>) = karts
            .into_iter()
            .map(|(entrant, place)| (entrant, usize::from(place)))
            .unzip();
        let grid = Self::try_from(entrants)?;
        if grid.places.iter().all(|place| places.contains(place)) {
            Ok(Self { places, ..grid })
        } else {
            Err(GridError::Places)
        }
    }
}

impl From<Grid> for Vec<(Entrant, u8)> {
    fn from(grid: Grid) -> Self {
        let places = grid.places.into_iter().map(|place| place as u8);
        grid.entrants.into_iter().zip(places).collect()
    }
}

/// Karts that all drive as the [`Tuning`](crate::Tuning) says.
impl From<GridSize> for Grid {
    fn from(size: GridSize) -> Self {
        let vehicle = Vehicle::USUAL;
        let places = (0..size.get()).map(Entrant::of_place);
        Self::in_order(places.map(|usual| Entrant { vehicle, ..usual }).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn drivers(grid: &Grid) -> Vec<Driver> {
        grid.entrants().iter().map(|one| one.driver).collect()
    }

    #[test]
    fn whoever_chooses_nothing_has_the_usual_vehicle_and_their_own_driver() {
        let usual: Vec<_> = (0..GRID_PLACES).map(|n| Wish::default().at(n)).collect();
        let drivers: HashSet<_> = usual.iter().map(|one| one.driver).collect();
        assert_eq!(drivers.len(), GRID_PLACES);
        assert!(usual.iter().all(|one| one.vehicle == Vehicle::USUAL));
        let bots: Vec<_> = (0..GRID_PLACES).map(Entrant::of_place).collect();
        for neighbours in bots.windows(Vehicle::ALL.len()) {
            let vehicles: HashSet<_> = neighbours.iter().map(|one| one.vehicle).collect();
            assert_eq!(vehicles.len(), Vehicle::ALL.len());
        }
        let wish = Wish {
            driver: Some(Driver::Wizard),
            ..Wish::default()
        };
        assert_eq!(wish.at(3).driver, Driver::Wizard);
        assert_eq!(wish.at(3).vehicle, Vehicle::USUAL);
    }

    #[test]
    fn readiness_is_said_and_taken_back() {
        assert_eq!(Readiness::Preparing.other(), Readiness::Ready);
        assert_eq!(Readiness::Ready.other(), Readiness::Preparing);
    }

    #[test]
    fn players_come_before_the_bots() {
        let size = GridSize::new(6).unwrap();
        let player = Entrant {
            vehicle: Vehicle::Tractor,
            driver: Driver::Helmet,
        };
        let grid = Grid::filled([player; 2], size);
        let mut expected: Vec<_> = (0..6).map(Entrant::of_place).collect();
        expected[..2].fill(player);
        assert_eq!(grid.entrants(), expected);
        assert_eq!(grid.size(), size);
        assert_eq!(Grid::filled([player; 12], size).entrants(), [player; 6]);
    }

    #[test]
    fn bots_never_have_the_driver_of_a_player_nor_of_each_other() {
        for players in 0..=GRID_PLACES {
            // Those that the last places usually have.
            let chosen = (0..players).map(|n| Entrant::of_place(GRID_PLACES - 1 - n));
            let grid = Grid::filled(chosen, GridSize::FULL);
            let different: HashSet<_> = drivers(&grid).into_iter().collect();
            assert_eq!(different.len(), GRID_PLACES, "{players} players");
        }
        let chosen = [Driver::Helmet, Driver::Wizard].map(|driver| Entrant {
            driver,
            ..Entrant::of_place(0)
        });
        let grid = Grid::filled(chosen, GridSize::FULL);
        assert_eq!(
            grid.entrants()[8].driver,
            Driver::Aviator,
            "the only one left"
        );
        let chosen = Entrant {
            driver: Driver::Crown,
            ..Entrant::of_place(0)
        };
        let grid = Grid::filled([chosen], GridSize::FULL);
        let mut expected = Driver::ALL.to_vec();
        expected.swap(0, 3);
        assert_eq!(drivers(&grid), expected, "only one bot gives way");
    }

    #[test]
    fn a_grid_of_a_size_only_has_the_usual_vehicle() {
        let grid = Grid::from(GridSize::FULL);
        let vehicles = grid.entrants().iter().map(|one| one.vehicle);
        assert!(vehicles.eq([Vehicle::Clockwork; GRID_PLACES]));
    }

    #[test]
    fn a_grid_travels_as_its_entrants() {
        for count in [0, 11] {
            let entrants = vec![Entrant::of_place(0); count];
            assert_eq!(Grid::try_from(entrants), Err(GridSizeError));
        }
        let entrants: Vec<_> = (1..3).map(Entrant::of_place).collect();
        let grid = Grid::try_from(entrants.clone()).unwrap();
        assert_eq!(grid.entrants(), entrants);

        let grid = grid.shuffled(|_| 0);
        assert_eq!(grid.places(), [1, 0]);
        let karts = Vec::from(grid.clone());
        assert_eq!(karts, [(entrants[0], 1), (entrants[1], 0)]);
        assert_eq!(Grid::try_from(karts), Ok(grid));
        for places in [[0, 0], [1, 2]] {
            let karts: Vec<_> = entrants.iter().copied().zip(places).collect();
            assert_eq!(Grid::try_from(karts), Err(GridError::Places));
        }
        let none: Vec<(Entrant, u8)> = Vec::new();
        assert_eq!(Grid::try_from(none), Err(GridError::Size(GridSizeError)));
    }

    #[test]
    fn every_order_can_be_drawn_and_none_twice() {
        let size = GridSize::new(4).unwrap();
        let orders = (0..4).flat_map(|a| (0..3).flat_map(move |b| (0..2).map(move |c| [a, b, c])));
        let orders = orders.map(|draws| {
            let mut draws = draws.into_iter();
            let mut asked = Vec::new();
            let grid = Grid::from(size).shuffled(|count| {
                asked.push(count);
                draws.next().unwrap()
            });
            assert_eq!(asked, [4, 3, 2]);
            assert_eq!(grid.entrants(), Grid::from(size).entrants());
            grid.places().to_vec()
        });
        assert_eq!(orders.collect::<HashSet<_>>().len(), 24);
        let wild = Grid::from(size).shuffled(|_| usize::MAX);
        assert_eq!(wild, Grid::from(size));
    }
}
