use sim::GridSize;

use crate::{Presence, Refusal, StationId};

pub const MAX_WAITING: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Doors {
    Open,
    /// Those who wait stay.
    Closed,
}

#[derive(Debug)]
struct Waiting {
    station: StationId,
    presence: Presence,
}

/// The viewers of a room who wait for a place.
#[derive(Debug)]
pub(crate) struct Audience {
    pub(crate) owner: StationId,
    /// How many people may race, friends included.
    pub(crate) places: GridSize,
    doors: Doors,
    /// The next one first.
    waiting: Vec<Waiting>,
}

impl Audience {
    pub(crate) fn new(owner: StationId) -> Self {
        Self {
            owner,
            places: GridSize::FULL,
            doors: Doors::Open,
            waiting: Vec::new(),
        }
    }

    pub(crate) fn open(&mut self) {
        self.doors = Doors::Open;
    }

    pub(crate) fn close(&mut self) {
        self.doors = Doors::Closed;
    }

    pub(crate) fn check_room(&self) -> Result<(), Refusal> {
        match self.doors {
            Doors::Closed => Err(Refusal::NoQueue),
            Doors::Open if self.waiting.len() >= MAX_WAITING => Err(Refusal::QueueFull),
            Doors::Open => Ok(()),
        }
    }

    pub(crate) fn push(&mut self, station: StationId) {
        self.waiting.push(Waiting {
            station,
            presence: Presence::Here,
        });
    }

    pub(crate) fn remove(&mut self, station: StationId) {
        self.waiting.retain(|w| w.station != station);
    }

    pub(crate) fn has(&self, station: StationId) -> bool {
        self.waiting.iter().any(|w| w.station == station)
    }

    /// Whether the station waits here.
    pub(crate) fn mark(&mut self, station: StationId, presence: Presence) -> bool {
        let waiting = self.waiting.iter_mut().find(|w| w.station == station);
        waiting.map(|w| w.presence = presence).is_some()
    }

    pub(crate) fn here(&self) -> impl Iterator<Item = StationId> {
        let here = self.waiting.iter().filter(|w| w.presence == Presence::Here);
        here.map(|w| w.station)
    }
}
