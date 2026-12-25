//! Who is in a room, who drives which kart, and when a race starts. No connection, no message.

use std::ops::Range;
use std::sync::Arc;

use sim::{Event, GridSize, KartEvent, KartId, Race, TICKS_PER_SECOND, Tick, Tuning};
use thiserror::Error;
use track::{GRID_PLACES, Track};

/// One station can hold every player, so no room needs more.
pub const MAX_STATIONS: usize = GRID_PLACES;

/// The race is over this long after its first finish.
const LAST_CHANCE: i64 = 45 * TICKS_PER_SECOND as i64;

/// A station of a room. It is not given again to another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StationId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum Refusal {
    #[error("the room is full")]
    Full,
    #[error("only the first station of the room decides that")]
    NotHost,
    #[error("nobody plays yet")]
    NoPlayer,
    #[error("the race is not over")]
    Racing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Presence {
    Here,
    /// Its karts wait for it until the end of the race.
    Away,
}

#[derive(Clone, Debug)]
struct Member {
    station: StationId,
    wanted: usize,
    presence: Presence,
}

/// The karts of one station. They follow each other on the grid.
#[derive(Clone, Debug)]
struct Seats {
    station: StationId,
    karts: Range<usize>,
}

#[derive(Debug)]
pub struct Session {
    track: Arc<Track>,
    /// In order of arrival.
    members: Vec<Member>,
    next: u32,
    /// How many karts race at least. Bots drive those that no player has.
    grid: GridSize,
    stage: Stage,
}

#[derive(Debug)]
pub enum Stage {
    Lobby,
    Race(Racing),
}

#[derive(Debug)]
pub struct Racing {
    race: Race,
    seats: Vec<Seats>,
    first_finish: Option<Tick>,
}

impl Racing {
    pub fn race(&self) -> &Race {
        &self.race
    }

    /// Empty for a station that came after the start.
    pub fn karts_of(&self, station: StationId) -> Range<usize> {
        let seats = self.seats.iter().find(|s| s.station == station);
        seats.map_or(0..0, |s| s.karts.clone())
    }

    /// Advances the race by one tick, even once it is over.
    pub fn step(&mut self, input: impl FnMut(KartId) -> input::DriveInput) -> Vec<Event> {
        let events = self.race.step(input);
        let finish = |e: &Event| matches!(e, Event::Kart(_, KartEvent::Finished));
        if self.first_finish.is_none() && events.iter().any(finish) {
            self.first_finish = Some(self.race.tick());
        }
        events
    }

    /// Nobody waits for the bots.
    pub fn is_over(&self) -> bool {
        let players = self.seats.last().map_or(0, |s| s.karts.end);
        let mut karts = self.race.karts().take(players);
        karts.all(|(_, kart)| kart.finished().is_some())
            || self
                .first_finish
                .is_some_and(|at| self.race.tick().since(at) >= LAST_CHANCE)
    }
}

impl Session {
    pub fn new(track: Arc<Track>) -> Self {
        Self {
            track,
            members: Vec::new(),
            next: 0,
            grid: GridSize::FULL,
            stage: Stage::Lobby,
        }
    }

    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    pub fn racing_mut(&mut self) -> Option<&mut Racing> {
        match &mut self.stage {
            Stage::Lobby => None,
            Stage::Race(racing) => Some(racing),
        }
    }

    pub fn join(&mut self) -> Result<StationId, Refusal> {
        if self.members.len() >= MAX_STATIONS {
            return Err(Refusal::Full);
        }
        let station = StationId(self.next);
        self.next += 1;
        self.members.push(Member {
            station,
            wanted: 0,
            presence: Presence::Here,
        });
        Ok(station)
    }

    /// The station can no longer be reached. Its karts are kept for it if a race is on.
    pub fn lose(&mut self, station: StationId) {
        if self
            .racing_mut()
            .is_some_and(|r| !r.karts_of(station).is_empty())
        {
            if let Some(member) = self.member_mut(station) {
                member.presence = Presence::Away;
            }
        } else {
            self.members.retain(|m| m.station != station);
        }
        if self.is_empty() {
            self.members.clear();
            self.stage = Stage::Lobby;
        }
    }

    /// Whether the station had a place to come back to.
    pub fn come_back(&mut self, station: StationId) -> bool {
        let member = self.member_mut(station);
        member.map(|m| m.presence = Presence::Here).is_some()
    }

    /// Whether a station is here, or expected back.
    pub fn has(&self, station: StationId) -> bool {
        self.members.iter().any(|m| m.station == station)
    }

    /// How many players this station has. It counts from the next race.
    pub fn bring(&mut self, station: StationId, players: usize) {
        if let Some(member) = self.member_mut(station) {
            member.wanted = players.min(GRID_PLACES);
        }
    }

    /// Chooses how many karts race, from the next race on.
    pub fn resize(&mut self, by: StationId, grid: GridSize) -> Result<(), Refusal> {
        self.check_host(by)?;
        self.grid = grid;
        Ok(())
    }

    /// The karts of the next race. There are never fewer than players.
    pub fn grid(&self) -> GridSize {
        let players = self.line_up().last().map_or(0, |(_, karts)| karts.end);
        GridSize::new(players.max(self.grid.get())).unwrap_or(GridSize::FULL)
    }

    /// Starts a race with everyone who is there, or another one once it is over.
    pub fn start(&mut self, by: StationId) -> Result<(), Refusal> {
        self.check_host(by)?;
        if self.racing_mut().is_some_and(|racing| !racing.is_over()) {
            return Err(Refusal::Racing);
        }
        self.forget_away();
        let seats: Vec<_> = self
            .line_up()
            .map(|(station, karts)| Seats { station, karts })
            .collect();
        if seats.iter().all(|s| s.karts.is_empty()) {
            return Err(Refusal::NoPlayer);
        }
        self.stage = Stage::Race(Racing {
            race: Race::new(self.track.clone(), self.grid(), Tuning::default()),
            seats,
            first_finish: None,
        });
        Ok(())
    }

    pub fn back_to_lobby(&mut self, by: StationId) -> Result<(), Refusal> {
        self.check_host(by)?;
        self.stage = Stage::Lobby;
        self.forget_away();
        Ok(())
    }

    /// The station that has been here longest.
    pub fn host(&self) -> Option<StationId> {
        self.here().next().map(|m| m.station)
    }

    /// The numbers its players have, or will have in the next race. Whoever came first keeps their
    /// place when there are too many.
    pub fn line_up(&self) -> impl Iterator<Item = (StationId, Range<usize>)> {
        self.here().scan(0, |taken, member| {
            let first = *taken;
            *taken = (first + member.wanted).min(GRID_PLACES);
            Some((member.station, first..*taken))
        })
    }

    pub fn is_empty(&self) -> bool {
        self.here().next().is_none()
    }

    fn here(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.presence == Presence::Here)
    }

    fn member_mut(&mut self, station: StationId) -> Option<&mut Member> {
        self.members.iter_mut().find(|m| m.station == station)
    }

    fn check_host(&self, station: StationId) -> Result<(), Refusal> {
        if self.host() == Some(station) {
            Ok(())
        } else {
            Err(Refusal::NotHost)
        }
    }

    fn forget_away(&mut self) {
        self.members.retain(|m| m.presence == Presence::Here);
    }
}
