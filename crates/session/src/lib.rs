//! Who is in a room, who drives which kart, and when a race starts. No connection, no message.

mod audience;
mod rotation;

use std::ops::Range;
use std::sync::Arc;

use sim::{Event, GridSize, KartEvent, KartId, Race, TICKS_PER_SECOND, Tick, Tuning};
use thiserror::Error;
use track::{GRID_PLACES, Track};

pub use audience::MAX_WAITING;
pub use rotation::NextPlayers;

use audience::Audience;
use rotation::{Rotation, rotate};

/// Of friends. One station can hold every player, so no room needs more.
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
    #[error("the room takes no viewer")]
    NoQueue,
    #[error("too many viewers wait")]
    QueueFull,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Presence {
    Here,
    /// Its karts wait for it until the end of the race.
    Away,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    /// Came with the code of the room.
    Friend { players: usize },
    /// Holds one place, for this many races now.
    Viewer { races: u32 },
}

impl Role {
    fn players(self) -> usize {
        match self {
            Self::Friend { players } => players,
            Self::Viewer { .. } => 1,
        }
    }
}

#[derive(Clone, Debug)]
struct Member {
    station: StationId,
    role: Role,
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
    /// In order of arrival, or of call for a viewer.
    members: Vec<Member>,
    next: u32,
    /// How many karts race at least. Bots drive those that no player has.
    grid: GridSize,
    stage: Stage,
    /// None until the room takes viewers.
    audience: Option<Audience>,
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
            audience: None,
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

    /// For a friend, who has the code of the room.
    pub fn join(&mut self) -> Result<StationId, Refusal> {
        let friends = self.members.iter().filter(|m| m.is_friend());
        if friends.count() >= MAX_STATIONS {
            return Err(Refusal::Full);
        }
        let station = self.next_id();
        self.members.push(Member {
            station,
            role: Role::Friend { players: 0 },
            presence: Presence::Here,
        });
        Ok(station)
    }

    /// For a viewer, who gets a place when a race starts.
    pub fn join_queue(&mut self) -> Result<StationId, Refusal> {
        let audience = self.audience.as_ref().ok_or(Refusal::NoQueue)?;
        audience.check_room()?;
        let station = self.next_id();
        if let Some(audience) = &mut self.audience {
            audience.push(station);
        }
        Ok(station)
    }

    /// Only the station that opened it the first time can open it again.
    pub fn open_queue(&mut self, by: StationId) -> Result<(), Refusal> {
        self.check_host(by)?;
        let audience = self.audience.get_or_insert_with(|| Audience::new(by));
        if audience.owner != by {
            return Err(Refusal::NotHost);
        }
        audience.open();
        Ok(())
    }

    /// Refuses new viewers. Those who wait keep their turn.
    pub fn close_queue(&mut self, by: StationId) -> Result<(), Refusal> {
        self.check_host(by)?;
        self.audience.as_mut().ok_or(Refusal::NoQueue)?.close();
        Ok(())
    }

    /// Chooses how many people may race, friends included, from the next race on.
    pub fn open_places(&mut self, by: StationId, places: GridSize) -> Result<(), Refusal> {
        self.check_host(by)?;
        self.audience.as_mut().ok_or(Refusal::NoQueue)?.places = places;
        Ok(())
    }

    /// Takes a viewer out of the room. A bot ends their race.
    pub fn dismiss(&mut self, viewer: StationId) {
        self.members
            .retain(|m| m.station != viewer || m.is_friend());
        if let Some(audience) = &mut self.audience {
            audience.remove(viewer);
        }
        self.close_if_empty();
    }

    /// The viewers who can be called, the next one first.
    pub fn waiting(&self) -> impl Iterator<Item = StationId> {
        self.audience.iter().flat_map(Audience::here)
    }

    /// The station can no longer be reached. The owner of the queue and the viewers are expected
    /// back, and karts are kept if a race is on.
    pub fn lose(&mut self, station: StationId) {
        if let Some(audience) = &mut self.audience {
            audience.mark(station, Presence::Away);
        }
        let expected = self.is_owner(station) || self.now_racing(station) > 0;
        match self.member_mut(station) {
            Some(member) if expected || !member.is_friend() => member.presence = Presence::Away,
            _ => self.members.retain(|m| m.station != station),
        }
        self.close_if_empty();
    }

    /// Whether the station had a place to come back to.
    pub fn come_back(&mut self, station: StationId) -> bool {
        let audience = self.audience.as_mut();
        if audience.is_some_and(|a| a.mark(station, Presence::Here)) {
            return true;
        }
        let member = self.member_mut(station);
        member.map(|m| m.presence = Presence::Here).is_some()
    }

    /// Whether a station is here, or expected back.
    pub fn has(&self, station: StationId) -> bool {
        self.members.iter().any(|m| m.station == station)
            || self.audience.as_ref().is_some_and(|a| a.has(station))
    }

    /// How many players a friend has. It counts from the next race. A viewer is always alone.
    pub fn bring(&mut self, station: StationId, count: usize) {
        if let Some(member) = self.member_mut(station)
            && let Role::Friend { players } = &mut member.role
        {
            *players = count.min(GRID_PLACES);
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
        // Both kinds of start seat as many people.
        let line_up = self.next_line_up(NextPlayers::Rotate);
        let players = line_up.last().map_or(0, |(_, karts)| karts.end);
        GridSize::new(players.max(self.grid.get())).unwrap_or(GridSize::FULL)
    }

    /// Starts a race with everyone who is there, or another one once it is over.
    pub fn start(&mut self, by: StationId, next: NextPlayers) -> Result<(), Refusal> {
        self.check_host(by)?;
        if self.racing_mut().is_some_and(|racing| !racing.is_over()) {
            return Err(Refusal::Racing);
        }
        self.forget_away();
        let line_up = self.next_line_up(next);
        if line_up.iter().all(|(_, karts)| karts.is_empty()) {
            return Err(Refusal::NoPlayer);
        }
        let (grid, rotation) = (self.grid(), self.rotation(next));
        self.count_race();
        self.seat(rotation);
        let seats = line_up.into_iter();
        self.stage = Stage::Race(Racing {
            race: Race::new(self.track.clone(), grid, Tuning::default()),
            seats: seats
                .map(|(station, karts)| Seats { station, karts })
                .collect(),
            first_finish: None,
        });
        Ok(())
    }

    pub fn back_to_lobby(&mut self, by: StationId) -> Result<(), Refusal> {
        self.check_host(by)?;
        self.count_race();
        self.stage = Stage::Lobby;
        self.forget_away();
        Ok(())
    }

    /// The owner of the queue, or else the friend who has been here longest. A viewer never
    /// decides.
    pub fn host(&self) -> Option<StationId> {
        let owner = self.friends().find(|m| self.is_owner(m.station));
        owner.or_else(|| self.friends().next()).map(|m| m.station)
    }

    /// The numbers of those who have a place now. Whoever came first keeps their place when there
    /// are too many, and friends come before viewers.
    pub fn line_up(&self) -> impl Iterator<Item = (StationId, Range<usize>)> {
        let viewers = self.here().filter(|m| !m.is_friend());
        let members = self.friends().chain(viewers);
        number(members.map(|m| (m.station, m.role.players())))
    }

    /// The numbers of the next race. `start` gives exactly these.
    pub fn next_line_up(&self, next: NextPlayers) -> Vec<(StationId, Range<usize>)> {
        let friends = self.friends().map(|m| (m.station, m.role.players()));
        let viewers = self.rotation(next).seated.into_iter().map(|s| (s, 1));
        number(friends.chain(viewers)).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.here().next().is_none() && self.waiting().next().is_none()
    }

    fn rotation(&self, next: NextPlayers) -> Rotation {
        let friends: usize = self.friends().map(|m| m.role.players()).sum();
        let places = self.audience.as_ref().map_or(0, |a| a.places.get());
        let seated: Vec<_> = self
            .here()
            .filter_map(|m| match m.role {
                Role::Friend { .. } => None,
                Role::Viewer { races } => Some((m.station, races + self.now_racing(m.station))),
            })
            .collect();
        let waiting: Vec<_> = self.waiting().collect();
        rotate(&seated, &waiting, places.saturating_sub(friends), next)
    }

    /// How many races the one under way will add to this station.
    fn now_racing(&self, station: StationId) -> u32 {
        match &self.stage {
            Stage::Race(racing) if !racing.karts_of(station).is_empty() => 1,
            _ => 0,
        }
    }

    /// Before the race is left. One that is not over counts for nobody.
    fn count_race(&mut self) {
        let Stage::Race(racing) = &self.stage else {
            return;
        };
        if !racing.is_over() {
            return;
        }
        for member in &mut self.members {
            if let Role::Viewer { races } = &mut member.role
                && !racing.karts_of(member.station).is_empty()
            {
                *races += 1;
            }
        }
    }

    fn seat(&mut self, Rotation { seated, leaving }: Rotation) {
        let Some(audience) = &mut self.audience else {
            return;
        };
        self.members.retain(|m| !leaving.contains(&m.station));
        for station in leaving {
            audience.push(station);
        }
        for station in seated {
            if audience.has(station) {
                audience.remove(station);
                self.members.push(Member {
                    station,
                    role: Role::Viewer { races: 0 },
                    presence: Presence::Here,
                });
            }
        }
    }

    fn next_id(&mut self) -> StationId {
        let station = StationId(self.next);
        self.next += 1;
        station
    }

    fn here(&self) -> impl Iterator<Item = &Member> {
        self.members.iter().filter(|m| m.presence == Presence::Here)
    }

    fn friends(&self) -> impl Iterator<Item = &Member> {
        self.here().filter(|m| m.is_friend())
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
        let owner = self.owner();
        self.members
            .retain(|m| m.presence == Presence::Here || Some(m.station) == owner);
    }

    fn close_if_empty(&mut self) {
        if self.is_empty() {
            self.forget_away();
            self.stage = Stage::Lobby;
        }
    }

    fn owner(&self) -> Option<StationId> {
        self.audience.as_ref().map(|a| a.owner)
    }

    fn is_owner(&self, station: StationId) -> bool {
        self.owner() == Some(station)
    }
}

impl Member {
    fn is_friend(&self) -> bool {
        matches!(self.role, Role::Friend { .. })
    }
}

/// Gives each station its karts, up to a full grid.
fn number(
    players: impl Iterator<Item = (StationId, usize)>,
) -> impl Iterator<Item = (StationId, Range<usize>)> {
    players.scan(0, |taken, (station, count)| {
        let first = *taken;
        *taken = (first + count).min(GRID_PLACES);
        Some((station, first..*taken))
    })
}
