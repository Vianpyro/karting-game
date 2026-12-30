use std::cmp::Ordering;
use std::sync::Arc;

use input::{DriveInput, DrivingMode};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use track::{GRID_PLACES, Track};

use crate::chassis::Chassis;
use crate::contact::collide;
use crate::entrant::Grid;
use crate::event::{Event, KartEvent};
use crate::fingerprint::{Digest, Fingerprint};
use crate::items::Items;
use crate::kart::{Kart, Moment};
use crate::snapshot::{Snapshot, SnapshotError};
use crate::time::Tick;
use crate::tuning::{COUNTDOWN, Tuning};
use crate::vehicle::Vehicle;
use crate::wheels::{Forces, Turning};

pub const LAPS: i32 = 3;

const START: Tick = Tick(0).after(COUNTDOWN);

/// From one kart to a full grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct GridSize(usize);

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("a grid has from 1 to {GRID_PLACES} karts")]
pub struct GridSizeError;

impl TryFrom<u8> for GridSize {
    type Error = GridSizeError;

    fn try_from(karts: u8) -> Result<Self, GridSizeError> {
        Self::new(karts.into()).ok_or(GridSizeError)
    }
}

impl From<GridSize> for u8 {
    fn from(grid: GridSize) -> Self {
        grid.0 as Self
    }
}

impl GridSize {
    pub const FULL: Self = Self(GRID_PLACES);

    pub fn new(karts: usize) -> Option<Self> {
        (1..=GRID_PLACES).contains(&karts).then_some(Self(karts))
    }

    pub fn get(self) -> usize {
        self.0
    }

    pub fn kart(self, index: usize) -> Option<KartId> {
        (index < self.0).then_some(KartId(index))
    }

    pub fn karts(self) -> impl Iterator<Item = KartId> {
        (0..self.0).map(KartId)
    }
}

/// Its number, which says nothing about where it starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KartId(pub(crate) usize);

impl KartId {
    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Debug)]
pub struct Race {
    pub(crate) track: Arc<Track>,
    grid: Grid,
    /// Before the character of each vehicle.
    tuning: Tuning,
    /// What each kart drives with.
    suited: Vec<Tuning>,
    pub(crate) tick: Tick,
    pub(crate) karts: Vec<Kart>,
    items: Items,
    /// When each box of the track is there again. Empty without items.
    pub(crate) boxes: Vec<Tick>,
}

impl Race {
    pub fn new(track: Arc<Track>, grid: impl Into<Grid>, tuning: Tuning, items: Items) -> Self {
        let grid = grid.into();
        let spots = track.grid();
        let karts = grid
            .places()
            .iter()
            .map(|place| Kart::on_grid(&spots[*place], &track))
            .collect();
        let boxes = match items {
            Items::Out => vec![Tick::default(); track.item_boxes().len()],
            Items::PutAway => Vec::new(),
        };
        Self {
            track,
            suited: suited(&grid, &tuning),
            grid,
            tuning,
            tick: Tick::default(),
            karts,
            items,
            boxes,
        }
    }

    /// The same track, grid and tuning, from the countdown.
    pub fn again(&self) -> Self {
        self.with(self.grid.clone())
    }

    /// As [`Self::again`], with other entrants.
    pub fn with(&self, grid: Grid) -> Self {
        Self::new(self.track.clone(), grid, self.tuning, self.items)
    }

    /// Asks for the input of each kart, then moves them all by one tick. A kart that has finished
    /// is not asked, and coasts.
    pub fn step(&mut self, mut input: impl FnMut(KartId) -> DriveInput) -> Vec<Event> {
        let mut events = Vec::new();
        let mut thrown = Vec::with_capacity(self.karts.len());
        let now = self.tick;
        let moment = |id: KartId| Moment {
            track: &self.track,
            tuning: &self.suited[id.0],
            chassis: vehicle_in(&self.grid, id).chassis(),
            start: START,
            now,
        };
        for (index, kart) in self.karts.iter_mut().enumerate() {
            let id = KartId(index);
            let input = match kart.finished {
                Some(_) => DriveInput::default(),
                None => input(id),
            };
            thrown.push(input.item);
            kart.step(input, moment(id), &mut |event| {
                events.push(Event::Kart(id, event));
            });
        }
        let vehicle = |id| vehicle_in(&self.grid, id);
        let bounce = self.tuning.bounce;
        let before: Vec<_> = self.karts.iter().map(|kart| kart.body).collect();
        collide(&mut self.karts, vehicle, bounce, now, &mut events);
        for (index, (kart, before)) in self.karts.iter_mut().zip(&before).enumerate() {
            let id = KartId(index);
            if kart.body.position != before.position {
                kart.meet_walls(before, moment(id), &mut |event| {
                    events.push(Event::Kart(id, event));
                });
            }
        }
        self.play_items(&thrown);
        self.tick.0 += 1;
        for (index, kart) in self.karts.iter_mut().enumerate() {
            if kart.finished.is_none() && kart.progress().laps >= LAPS {
                kart.finished = Some(self.tick);
                events.push(Event::Kart(KartId(index), KartEvent::Finished));
            }
        }
        events
    }

    /// What will move a kart during the next tick with this input. None when it is not on the
    /// road.
    pub fn forces(&self, id: KartId, input: DriveInput) -> Option<Forces> {
        let kart = self.kart(id)?;
        let input = match kart.finished {
            Some(_) => DriveInput::default(),
            None => input,
        };
        kart.forces(
            input,
            Moment {
                track: &self.track,
                tuning: self.tuning_of(id),
                chassis: self.chassis_of(id),
                start: START,
                now: self.tick,
            },
        )
    }

    /// Drives on with other values.
    pub fn retune(&mut self, tuning: Tuning) {
        self.suited = suited(&self.grid, &tuning);
        self.tuning = tuning;
    }

    /// Puts a kart at rest on the middle of the road, this far from the start line.
    pub fn place(&mut self, id: KartId, distance: f32) {
        if let Some(kart) = self.karts.get_mut(id.0) {
            kart.place(distance, &self.track);
        }
    }

    /// Gives a kart back the state it had earlier in this race.
    pub fn put_back(&mut self, id: KartId, earlier: Kart) {
        if let Some(kart) = self.karts.get_mut(id.0) {
            *kart = earlier;
        }
    }

    /// The state of this tick, to be given to another copy of the race.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            tick: self.tick,
            karts: self.karts.clone(),
            boxes: self.boxes.clone(),
        }
    }

    /// Goes to the state of another copy of this race.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Result<(), SnapshotError> {
        snapshot.check(self.grid(), self.boxes.len(), &self.track)?;
        self.tick = snapshot.tick;
        self.karts.clone_from(&snapshot.karts);
        self.boxes.clone_from(&snapshot.boxes);
        Ok(())
    }

    /// The one that every vehicle starts from.
    pub fn tuning(&self) -> &Tuning {
        &self.tuning
    }

    /// The one that a kart drives with.
    pub fn tuning_of(&self, id: KartId) -> &Tuning {
        self.suited.get(id.0).unwrap_or(&self.tuning)
    }

    pub fn chassis_of(&self, id: KartId) -> &'static Chassis {
        vehicle_in(&self.grid, id).chassis()
    }

    /// How fast a kart can turn at this speed.
    pub fn turning(&self, id: KartId, speed: f32) -> Turning {
        Turning::of(
            speed,
            DrivingMode::Automatic,
            self.chassis_of(id),
            self.tuning_of(id),
        )
    }

    pub fn items(&self) -> Items {
        self.items
    }

    pub fn grid(&self) -> GridSize {
        self.grid.size()
    }

    pub fn entrants(&self) -> &Grid {
        &self.grid
    }

    pub fn kart(&self, id: KartId) -> Option<&Kart> {
        self.karts.get(id.0)
    }

    pub fn track(&self) -> &Track {
        &self.track
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }

    /// Seconds since the start, negative during the countdown.
    pub fn clock(&self) -> f32 {
        self.tick.seconds_since(START)
    }

    /// Seconds a kart took to finish.
    pub fn time_of(&self, kart: &Kart) -> Option<f32> {
        kart.finished().map(|at| at.seconds_since(START))
    }

    pub fn fingerprint(&self) -> Fingerprint {
        let mut digest = Digest::new();
        digest.word(self.tick.0);
        for kart in &self.karts {
            kart.digest(&mut digest);
        }
        self.boxes.iter().for_each(|back| digest.word(back.0));
        digest.finish()
    }

    pub fn karts(&self) -> impl Iterator<Item = (KartId, &Kart)> {
        self.karts.iter().enumerate().map(|(i, k)| (KartId(i), k))
    }

    /// From first to last.
    pub fn ranking(&self) -> Vec<KartId> {
        let mut ranking: Vec<_> = self.karts().collect();
        ranking.sort_by(|(_, a), (_, b)| {
            let further = || {
                let order = b.progress().partial_cmp(&a.progress());
                order.unwrap_or(Ordering::Equal)
            };
            match (a.finished(), b.finished()) {
                (Some(a), Some(b)) => a.cmp(&b).then_with(further),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => further(),
            }
        });
        ranking.into_iter().map(|(id, _)| id).collect()
    }
}

fn vehicle_in(grid: &Grid, id: KartId) -> Vehicle {
    let entrant = grid.entrants().get(id.0);
    entrant.map_or(Vehicle::USUAL, |one| one.vehicle)
}

fn suited(grid: &Grid, tuning: &Tuning) -> Vec<Tuning> {
    let characters = grid.entrants().iter().map(|one| one.vehicle.character());
    characters
        .map(|character| tuning.suited(character))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grid_travels_as_its_number_of_karts() {
        for karts in 1..=GRID_PLACES as u8 {
            assert_eq!(GridSize::try_from(karts).map(u8::from), Ok(karts));
        }
        for karts in [0, 11] {
            assert_eq!(GridSize::try_from(karts), Err(GridSizeError));
        }
    }
}
