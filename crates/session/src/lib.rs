//! Who is in a room, who drives which kart, and when a race starts. No connection, no message.

mod audience;
mod lots;
mod rotation;

use std::ops::Range;
use std::sync::Arc;

use sim::{
    Entrant, Event, Grid, GridSize, KartEvent, KartId, Player, Race, Readiness, TICKS_PER_SECOND,
    Tick, Tuning,
};
use thiserror::Error;
use track::{GRID_PLACES, Track};

pub use audience::MAX_VIEWERS;
pub use lots::Lots;
pub use rotation::NextPlayers;

use audience::Audience;
use rotation::Rotation;

/// Of friends. One station can hold every player, so no room needs more.
pub const MAX_STATIONS: usize = GRID_PLACES;

/// The race is over this long after its first finish.
const LAST_CHANCE: i64 = 45 * TICKS_PER_SECOND as i64;

/// In ticks, from the moment everyone is ready to the start.
pub const COUNTDOWN: u32 = 3 * TICKS_PER_SECOND;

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
    #[error("the room does not have this cup")]
    UnknownCup,
    #[error("the room takes no viewer")]
    NoQueue,
    #[error("the room has too many viewers")]
    QueueFull,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Presence {
    Here,
    /// Its karts wait for it until the end of the race.
    Away,
}

/// A friend, who came with the code of the room.
#[derive(Clone, Debug)]
struct Member {
    station: StationId,
    players: Vec<Player>,
    presence: Presence,
}

/// The karts of one station. Their numbers follow each other.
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
    /// The ticks left before the next race, once everyone is ready.
    countdown: Option<u32>,
    lots: Lots,
    /// None until the room takes viewers.
    audience: Option<Audience>,
}

#[derive(Debug)]
pub enum Stage {
    Lobby,
    Race(Box<Racing>),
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
    pub fn new(track: Arc<Track>, lots: Lots) -> Self {
        Self {
            track,
            members: Vec::new(),
            next: 0,
            grid: GridSize::FULL,
            stage: Stage::Lobby,
            countdown: None,
            lots,
            audience: None,
        }
    }

    /// A room that another server had. Its stations are expected, the first one being the host.
    pub fn moved(
        track: Arc<Track>,
        lots: Lots,
        grid: GridSize,
        stations: usize,
    ) -> (Self, Vec<StationId>) {
        let mut session = Self {
            grid,
            ..Self::new(track, lots)
        };
        let expected = (0..stations.min(MAX_STATIONS)).map(|_| {
            let station = session.next_id();
            session.members.push(Member {
                station,
                players: Vec::new(),
                presence: Presence::Away,
            });
            station
        });
        let expected = expected.collect();
        (session, expected)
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
        if self.members.len() >= MAX_STATIONS {
            return Err(Refusal::Full);
        }
        let station = self.next_id();
        self.members.push(Member {
            station,
            players: Vec::new(),
            presence: Presence::Here,
        });
        self.countdown = None;
        Ok(station)
    }

    /// For a viewer, who gets a place when a race starts.
    pub fn join_queue(&mut self) -> Result<StationId, Refusal> {
        let audience = self.audience.as_mut().ok_or(Refusal::NoQueue)?;
        audience.join(StationId(self.next))?;
        Ok(self.next_id())
    }

    /// Only the station that opened it the first time can open it again.
    pub fn open_queue(&mut self, by: StationId) -> Result<(), Refusal> {
        self.check_host(by)?;
        let audience = self.audience.get_or_insert_with(|| Audience::new(by));
        if audience.owner() != by {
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
        self.audience
            .as_mut()
            .ok_or(Refusal::NoQueue)?
            .open_places(places);
        Ok(())
    }

    /// Takes a viewer out of the room. A bot ends their race.
    pub fn dismiss(&mut self, viewer: StationId) {
        if let Some(audience) = &mut self.audience {
            audience.remove(viewer);
        }
        self.close_if_empty();
    }

    /// The viewers who can be called, the next one first.
    pub fn waiting(&self) -> impl Iterator<Item = StationId> {
        self.audience.iter().flat_map(Audience::waiting)
    }

    /// The station can no longer be reached. The owner of the queue and the viewers are expected
    /// back, and karts are kept if a race is on.
    pub fn lose(&mut self, station: StationId) {
        if let Some(audience) = &mut self.audience {
            audience.mark(station, Presence::Away);
        }
        let expected = self.is_owner(station) || self.is_racing(station);
        match self.member_mut(station) {
            Some(member) if expected => member.presence = Presence::Away,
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
        self.countdown = None;
        let member = self.member_mut(station);
        member.map(|m| m.presence = Presence::Here).is_some()
    }

    /// Whether a station is here, or expected back.
    pub fn has(&self, station: StationId) -> bool {
        self.members.iter().any(|m| m.station == station)
            || self.audience.as_ref().is_some_and(|a| a.has(station))
    }

    /// Who plays on the station of a friend, from the next race on. A viewer is always alone.
    pub fn bring(&mut self, station: StationId, mut players: Vec<Player>) {
        if let Some(member) = self.member_mut(station) {
            players.truncate(GRID_PLACES);
            member.players = players;
        }
    }

    /// Chooses how many karts race, from the next race on.
    pub fn resize(&mut self, by: StationId, grid: GridSize) -> Result<(), Refusal> {
        self.check_host(by)?;
        self.grid = grid;
        Ok(())
    }

    /// Chooses where the next race is.
    pub fn move_to(&mut self, by: StationId, track: Arc<Track>) -> Result<(), Refusal> {
        self.check_host(by)?;
        self.track = track;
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
        self.depart(next)
    }

    /// Advances by one tick what comes before a race, which starts once everyone has been ready for
    /// long enough. An arrival or a change of mind begins it again.
    pub fn count_down(&mut self) {
        self.countdown = match self.countdown {
            _ if self.is_racing_now() || !self.is_everyone_ready() => None,
            None => Some(COUNTDOWN),
            Some(left) if left > 1 => Some(left - 1),
            Some(_) => {
                let _ = self.depart(NextPlayers::Rotate);
                None
            }
        };
    }

    /// The ticks left before the next race, once everyone is ready.
    pub fn countdown(&self) -> Option<u32> {
        self.countdown
    }

    /// What those who have these places say. A viewer holds nobody up.
    pub fn readiness(&self, station: StationId, places: &Range<usize>) -> Vec<Readiness> {
        match self.members.iter().find(|m| m.station == station) {
            Some(member) => {
                let placed = member.players.iter().take(places.len());
                placed.map(|player| player.readiness).collect()
            }
            None => vec![Readiness::Ready; places.len()],
        }
    }

    fn is_everyone_ready(&self) -> bool {
        let mut friends = self
            .here()
            .flat_map(|m| &m.players)
            .take(GRID_PLACES)
            .peekable();
        friends.peek().is_some() && friends.all(|player| player.readiness == Readiness::Ready)
    }

    fn is_racing_now(&self) -> bool {
        matches!(&self.stage, Stage::Race(racing) if !racing.is_over())
    }

    fn depart(&mut self, next: NextPlayers) -> Result<(), Refusal> {
        if self.is_racing_now() {
            return Err(Refusal::Racing);
        }
        self.forget_away();
        let line_up = self.next_line_up(next);
        if line_up.iter().all(|(_, karts)| karts.is_empty()) {
            return Err(Refusal::NoPlayer);
        }
        let grid = Grid::filled(self.entrants(&line_up), self.grid())
            .shuffled(|count| self.lots.below(count));
        let rotation = self.rotation(next);
        self.count_race();
        if let (Some(audience), Some(rotation)) = (&mut self.audience, rotation) {
            audience.turn(rotation);
        }
        let seats = line_up.into_iter();
        self.stage = Stage::Race(Box::new(Racing {
            race: Race::new(self.track.clone(), grid, Tuning::default()),
            seats: seats
                .map(|(station, karts)| Seats { station, karts })
                .collect(),
            first_finish: None,
        }));
        self.countdown = None;
        for player in self.members.iter_mut().flat_map(|m| &mut m.players) {
            player.readiness = Readiness::Preparing;
        }
        Ok(())
    }

    pub fn back_to_lobby(&mut self, by: StationId) -> Result<(), Refusal> {
        self.check_host(by)?;
        self.close_race();
        Ok(())
    }

    /// Goes back to the lobby whatever the host says.
    pub fn close_race(&mut self) {
        self.count_race();
        self.stage = Stage::Lobby;
        self.forget_away();
    }

    /// The owner of the queue, or else the friend who has been here longest. A viewer never
    /// decides.
    pub fn host(&self) -> Option<StationId> {
        let owner = self.here().find(|m| self.is_owner(m.station));
        owner.or_else(|| self.here().next()).map(|m| m.station)
    }

    /// The numbers of those who have a place now. Whoever came first keeps their place when there
    /// are too many, and friends come before viewers.
    pub fn line_up(&self) -> impl Iterator<Item = (StationId, Range<usize>)> {
        let friends = self.here().map(|m| (m.station, m.players.len()));
        let viewers = self.audience.iter().flat_map(Audience::seated);
        number(friends.chain(viewers.map(|s| (s, 1))))
    }

    /// The numbers of the next race. `start` gives exactly these.
    pub fn next_line_up(&self, next: NextPlayers) -> Vec<(StationId, Range<usize>)> {
        let friends = self.here().map(|m| (m.station, m.players.len()));
        let viewers = self.rotation(next).map_or(Vec::new(), |r| r.seated);
        let viewers = viewers.into_iter().map(|s| (s, 1));
        number(friends.chain(viewers)).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.here().next().is_none() && self.audience.as_ref().is_none_or(Audience::is_empty)
    }

    /// Those of the players, who have the first numbers.
    fn entrants(&self, line_up: &[(StationId, Range<usize>)]) -> Vec<Entrant> {
        let of = |(station, karts): &(StationId, Range<usize>)| {
            let member = self.members.iter().find(|m| m.station == *station);
            let players = member.map_or(&[][..], |m| &m.players);
            let places = karts.clone().enumerate();
            places.map(|(n, place)| players.get(n).copied().unwrap_or_default().wish.at(place))
        };
        line_up.iter().flat_map(of).collect()
    }

    fn rotation(&self, next: NextPlayers) -> Option<Rotation> {
        let friends = self.here().map(|m| m.players.len()).sum();
        let audience = self.audience.as_ref()?;
        Some(audience.next(friends, next, |s| self.is_racing(s)))
    }

    fn is_racing(&self, station: StationId) -> bool {
        matches!(&self.stage, Stage::Race(racing) if !racing.karts_of(station).is_empty())
    }

    /// Before the race is left. One that is not over counts for nobody.
    fn count_race(&mut self) {
        if let Stage::Race(racing) = &self.stage
            && racing.is_over()
            && let Some(audience) = &mut self.audience
        {
            audience.count_race(|station| !racing.karts_of(station).is_empty());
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
        if let Some(audience) = &mut self.audience {
            audience.forget_away();
        }
    }

    fn close_if_empty(&mut self) {
        if self.is_empty() {
            self.forget_away();
            self.stage = Stage::Lobby;
        }
    }

    fn owner(&self) -> Option<StationId> {
        self.audience.as_ref().map(Audience::owner)
    }

    fn is_owner(&self, station: StationId) -> bool {
        self.owner() == Some(station)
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
