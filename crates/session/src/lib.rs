//! Who is in a room, who drives which kart, and when a race starts. No connection, no message.

mod audience;
mod course;
mod lots;
mod rotation;

use std::mem;
use std::ops::Range;

use sim::{
    Entrant, Event, Governance, Grid, GridSize, Items, KartId, Player, Race, Readiness, Stance,
    TICKS_PER_SECOND, Tick, Tuning,
};
use thiserror::Error;
use track::{CupId, GRID_PLACES};

pub use audience::MAX_VIEWERS;
pub use course::{Course, Courses};
pub use lots::Lots;
pub use rotation::NextPlayers;

use audience::Audience;
use rotation::Rotation;

/// Of friends. One station can hold every player, so no room needs more.
pub const MAX_STATIONS: usize = GRID_PLACES;

/// In ticks. The race is over this long after its first finish.
const LAST_CHANCE: u32 = 45 * TICKS_PER_SECOND;

/// In ticks, from the draw to the start.
pub const DRAW: u32 = 3 * TICKS_PER_SECOND;

/// In ticks, how long those who are ready wait for the others once they are half of the players.
pub const PATIENCE: u32 = 30 * TICKS_PER_SECOND;

/// A station of a room. It is not given again to another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StationId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum Refusal {
    #[error("the room is full")]
    Full,
    #[error("only the first station of the room decides that")]
    NotHost,
    #[error("the players of the room decide that together")]
    Together,
    #[error("the next race is drawn already")]
    Drawn,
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
pub enum Presence {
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

/// What comes before a race.
#[derive(Clone, Debug, Default)]
pub enum Wait {
    #[default]
    Gathering,
    /// At least half of the players are ready. The ticks left to the others.
    Hurrying(u32),
    Drawing(Drawing),
}

/// The next race is known, and nothing changes it any more.
#[derive(Clone, Debug)]
pub struct Drawing {
    /// In ticks.
    pub left: u32,
    /// The number of the player whose vote was drawn. None when nobody had voted.
    pub vote: Option<usize>,
    /// How many play on each station. Whoever comes later waits for the next race.
    crews: Vec<(StationId, usize)>,
}

impl Drawing {
    fn crew(&self, station: StationId) -> usize {
        let crew = self.crews.iter().find(|(known, _)| *known == station);
        crew.map_or(0, |(_, players)| *players)
    }
}

/// What a room keeps from one race to the next, and from one server to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Terms {
    pub cup: CupId,
    /// How many karts race at least. Bots drive those that no player has.
    pub grid: GridSize,
    pub governance: Governance,
    pub items: Items,
}

#[derive(Debug)]
pub struct Session {
    courses: Courses,
    /// Of the next race.
    course: Course,
    /// In order of arrival.
    members: Vec<Member>,
    next: u32,
    /// How many karts race at least. Bots drive those that no player has.
    grid: GridSize,
    governance: Governance,
    items: Items,
    stage: Stage,
    wait: Wait,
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
    course: Course,
    race: Race,
    seats: Vec<Seats>,
}

impl Racing {
    pub fn race(&self) -> &Race {
        &self.race
    }

    pub fn course(&self) -> &Course {
        &self.course
    }

    /// Empty for a station that came after the start, or left the race.
    pub fn karts_of(&self, station: StationId) -> Range<usize> {
        let seats = self.seats.iter().find(|s| s.station == station);
        seats.map_or(0..0, |s| s.karts.clone())
    }

    /// Advances the race by one tick, even once it is over.
    pub fn step(&mut self, input: impl FnMut(KartId) -> input::DriveInput) -> Vec<Event> {
        self.race.step(input)
    }

    /// Nobody waits for the bots, nor for the karts of a station that left.
    pub fn is_over(&self) -> bool {
        let has_player = |kart: &KartId| self.seats.iter().any(|s| s.karts.contains(&kart.index()));
        over_since(&self.race, self.race.grid().karts().filter(has_player)).is_some()
    }
}

/// When the race of these players ended, if it did. Nobody waits for the others.
pub fn over_since(race: &Race, players: impl IntoIterator<Item = KartId>) -> Option<Tick> {
    let finish = |kart| race.kart(kart)?.finished();
    let all = players
        .into_iter()
        .try_fold(Tick::default(), |last, kart| Some(last.max(finish(kart)?)));
    let first = race.karts().filter_map(|(_, kart)| kart.finished()).min();
    let late = first.map(|first| Tick::new(first.count().saturating_add(LAST_CHANCE)));
    let end = all.into_iter().chain(late).min()?;
    (end <= race.tick()).then_some(end)
}

impl Session {
    /// On the first cup, until another one is chosen or drawn.
    pub fn new(courses: &Courses, lots: Lots) -> Self {
        Self {
            courses: courses.clone(),
            course: courses.first().clone(),
            members: Vec::new(),
            next: 0,
            grid: GridSize::FULL,
            governance: Governance::default(),
            items: Items::default(),
            stage: Stage::Lobby,
            wait: Wait::Gathering,
            lots,
            audience: None,
        }
    }

    /// A room that another server had. Its stations are expected, the first one being the host.
    /// None when its cup is unknown here.
    pub fn moved(
        courses: &Courses,
        lots: Lots,
        terms: &Terms,
        stations: usize,
    ) -> Option<(Self, Vec<StationId>)> {
        let mut session = Self {
            course: courses.find(&terms.cup)?.clone(),
            grid: terms.grid,
            governance: terms.governance,
            items: terms.items,
            ..Self::new(courses, lots)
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
        Some((session, expected))
    }

    pub fn terms(&self) -> Terms {
        Terms {
            cup: self.course.cup.clone(),
            grid: self.grid(),
            governance: self.governance,
            items: self.items,
        }
    }

    /// Of the next race.
    pub fn course(&self) -> &Course {
        &self.course
    }

    pub fn governance(&self) -> Governance {
        self.governance
    }

    pub fn items(&self) -> Items {
        self.items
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
        if self.members.len() >= MAX_STATIONS && !self.is_racing_now() {
            self.forget_away();
        }
        if self.members.len() >= MAX_STATIONS {
            return Err(Refusal::Full);
        }
        let station = self.next_id();
        self.members.push(Member {
            station,
            players: Vec::new(),
            presence: Presence::Here,
        });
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

    /// The station leaves on purpose. It keeps its karts while a race is on, and is forgotten
    /// otherwise.
    pub fn leave(&mut self, station: StationId) {
        if let Some(audience) = &mut self.audience {
            audience.mark(station, Presence::Away);
        }
        let expected = self.is_owner(station) || self.is_racing(station) || self.is_drawn(station);
        match self.member_mut(station) {
            Some(member) if expected => member.presence = Presence::Away,
            _ => self.members.retain(|m| m.station != station),
        }
        self.close_if_empty();
    }

    /// The station can no longer be reached. It stays listed away until the next race, and its
    /// karts are kept if a race is on.
    pub fn lose(&mut self, station: StationId) {
        if let Some(audience) = &mut self.audience {
            audience.mark(station, Presence::Away);
        }
        if let Some(member) = self.member_mut(station) {
            member.presence = Presence::Away;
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

    /// Who plays on the station of a friend, from the next race on, and what they say. A viewer is
    /// always alone.
    pub fn bring(&mut self, station: StationId, mut players: Vec<Player>) -> Result<(), Refusal> {
        players.truncate(GRID_PLACES);
        let mut votes = players.iter().filter_map(|player| player.stance.vote());
        if votes.any(|cup| self.courses.find(cup).is_none()) {
            return Err(Refusal::UnknownCup);
        }
        let is_drawn = matches!(self.wait, Wait::Drawing(_));
        if let Some(member) = self.member_mut(station) {
            if is_drawn {
                for (new, old) in players.iter_mut().zip(&member.players) {
                    new.stance = old.stance.clone();
                }
            }
            member.players = players;
        }
        Ok(())
    }

    /// Chooses how many karts race, from the next race on.
    pub fn resize(&mut self, by: StationId, grid: GridSize) -> Result<(), Refusal> {
        self.check_undrawn()?;
        if self.governance == Governance::Host || !self.here().any(|m| m.station == by) {
            self.check_host(by)?;
        }
        self.grid = grid;
        Ok(())
    }

    /// Chooses where the next race is, without a vote.
    pub fn move_to(&mut self, by: StationId, cup: &CupId) -> Result<(), Refusal> {
        self.check_alone(by)?;
        self.course = self.courses.find(cup).ok_or(Refusal::UnknownCup)?.clone();
        Ok(())
    }

    /// Chooses who decides.
    pub fn govern(&mut self, by: StationId, governance: Governance) -> Result<(), Refusal> {
        self.check_undrawn()?;
        self.check_host(by)?;
        self.governance = governance;
        Ok(())
    }

    /// Chooses whether the next races have items.
    pub fn deal(&mut self, by: StationId, items: Items) -> Result<(), Refusal> {
        self.check_undrawn()?;
        self.check_host(by)?;
        self.items = items;
        Ok(())
    }

    /// The karts of the next race. There are never fewer than players.
    pub fn grid(&self) -> GridSize {
        // Both kinds of start seat as many people.
        let line_up = self.next_line_up(NextPlayers::Rotate);
        let players = line_up.last().map_or(0, |(_, karts)| karts.end);
        GridSize::new(players.max(self.grid.get())).unwrap_or(GridSize::FULL)
    }

    /// Starts a race with everyone who is there, or another one once it is over, without a vote.
    pub fn start(&mut self, by: StationId, next: NextPlayers) -> Result<(), Refusal> {
        self.check_alone(by)?;
        self.depart(next)
    }

    /// Advances by one tick what comes before a race, and says whether one starts.
    pub fn count_down(&mut self) -> bool {
        self.wait = match mem::take(&mut self.wait) {
            Wait::Drawing(drawing) if drawing.left > 1 => Wait::Drawing(Drawing {
                left: drawing.left - 1,
                ..drawing
            }),
            Wait::Drawing(drawing) => {
                if !self.here().any(|m| drawing.crew(m.station) > 0) {
                    return false;
                }
                self.wait = Wait::Drawing(drawing);
                let departed = self.depart(NextPlayers::Rotate);
                self.wait = Wait::Gathering;
                return departed.is_ok();
            }
            wait => self.gather(&wait),
        };
        false
    }

    pub fn wait(&self) -> &Wait {
        &self.wait
    }

    fn gather(&mut self, before: &Wait) -> Wait {
        if self.governance == Governance::Host || self.is_racing_now() {
            return Wait::Gathering;
        }
        let players = self.here().flat_map(|m| &m.players).take(GRID_PLACES);
        let stances: Vec<_> = players.map(|player| &player.stance).collect();
        let ready = stances
            .iter()
            .filter(|stance| stance.readiness() == Readiness::Ready)
            .count();
        if ready == 0 || 2 * ready < stances.len() {
            return Wait::Gathering;
        }
        match before {
            _ if ready == stances.len() => {}
            Wait::Hurrying(left) if *left > 1 => return Wait::Hurrying(left - 1),
            Wait::Hurrying(_) => {}
            Wait::Gathering | Wait::Drawing(_) => return Wait::Hurrying(PATIENCE),
        }
        let votes = stances.iter().enumerate();
        let votes: Vec<_> = votes
            .filter_map(|(number, stance)| Some((number, stance.vote()?.clone())))
            .collect();
        self.draw(&votes)
    }

    /// Each vote has the same odds. Without any vote, each cup has.
    fn draw(&mut self, votes: &[(usize, CupId)]) -> Wait {
        let vote = votes.get(self.lots.below(votes.len()));
        let course = match vote {
            Some((_, cup)) => self.courses.find(cup),
            None => {
                let cups = self.courses.all().count();
                self.courses.all().nth(self.lots.below(cups))
            }
        };
        if let Some(course) = course {
            self.course = course.clone();
        }
        Wait::Drawing(Drawing {
            left: DRAW,
            vote: vote.map(|(number, _)| *number),
            crews: self.here().map(|m| (m.station, m.players.len())).collect(),
        })
    }

    /// Those who have these places. A viewer holds nobody up.
    pub fn players(&self, station: StationId, places: &Range<usize>) -> Vec<Player> {
        let Some(member) = self.members.iter().find(|m| m.station == station) else {
            let viewer = Player {
                stance: Stance::Ready,
                ..Player::default()
            };
            return vec![viewer; places.len()];
        };
        let mut players = member.players.clone();
        // Someone may have come or left since the draw.
        players.resize(places.len(), Player::default());
        players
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
            course: self.course.clone(),
            race: Race::new(
                self.course.track.clone(),
                grid,
                Tuning::default(),
                self.items,
            ),
            seats: seats
                .map(|(station, karts)| Seats { station, karts })
                .collect(),
        }));
        self.wait = Wait::Gathering;
        for player in self.members.iter_mut().flat_map(|m| &mut m.players) {
            player.stance = Stance::Preparing;
        }
        Ok(())
    }

    /// Bots drive the karts of this station to the end. The race ends once nobody is left in it.
    pub fn leave_race(&mut self, station: StationId) {
        let Stage::Race(racing) = &mut self.stage else {
            return;
        };
        racing.seats.retain(|seats| seats.station != station);
        if racing.seats.iter().all(|seats| seats.karts.is_empty()) {
            self.close_race();
        }
    }

    /// Ends the race for everyone.
    pub fn back_to_lobby(&mut self, by: StationId) -> Result<(), Refusal> {
        self.check_alone(by)?;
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
        let friends = self.friends();
        let viewers = self.audience.iter().flat_map(Audience::seated);
        number(friends.chain(viewers.map(|s| (s, 1))))
    }

    /// The numbers of the next race. `start` gives exactly these.
    pub fn next_line_up(&self, next: NextPlayers) -> Vec<(StationId, Range<usize>)> {
        let friends = self.friends();
        let viewers = self.rotation(next).map_or(Vec::new(), |r| r.seated);
        let viewers = viewers.into_iter().map(|s| (s, 1));
        number(friends.chain(viewers)).collect()
    }

    /// Everyone in the room, in its order: the friends, here or away, then the viewers who have a
    /// place.
    pub fn listing(&self) -> Vec<(StationId, Presence)> {
        let friends = self
            .members
            .iter()
            .map(|m| (m.station, self.presence_of(m)));
        let viewers = self.audience.iter().flat_map(Audience::seated);
        friends
            .chain(viewers.map(|station| (station, Presence::Here)))
            .collect()
    }

    /// What an away friend said last. They take no place in the next race.
    pub fn kept_players(&self, station: StationId) -> Vec<Player> {
        let member = self.members.iter().find(|m| m.station == station);
        member.map_or_else(Vec::new, |m| m.players.clone())
    }

    fn presence_of(&self, member: &Member) -> Presence {
        match member.presence {
            Presence::Here => Presence::Here,
            Presence::Away if self.is_drawn(member.station) => Presence::Here,
            Presence::Away => Presence::Away,
        }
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
            places.map(|(n, place)| {
                players
                    .get(n)
                    .map_or_else(Default::default, |p| p.wish)
                    .at(place)
            })
        };
        line_up.iter().flat_map(of).collect()
    }

    fn rotation(&self, next: NextPlayers) -> Option<Rotation> {
        let friends = self.friends().map(|(_, players)| players).sum();
        let audience = self.audience.as_ref()?;
        Some(audience.next(friends, next, |s| self.is_racing(s)))
    }

    /// How many play on the station of each friend. The draw settles it for the next race.
    fn friends(&self) -> impl Iterator<Item = (StationId, usize)> {
        self.members.iter().filter_map(|member| {
            let is_here = member.presence == Presence::Here;
            let players = match &self.wait {
                Wait::Drawing(drawing) => drawing.crew(member.station),
                Wait::Gathering | Wait::Hurrying(_) => member.players.len(),
            };
            (is_here || self.is_drawn(member.station)).then_some((member.station, players))
        })
    }

    /// Whether the station has karts in the race that was drawn.
    fn is_drawn(&self, station: StationId) -> bool {
        matches!(&self.wait, Wait::Drawing(drawing) if drawing.crew(station) > 0)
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

    fn check_undrawn(&self) -> Result<(), Refusal> {
        match self.wait {
            Wait::Drawing(_) => Err(Refusal::Drawn),
            Wait::Gathering | Wait::Hurrying(_) => Ok(()),
        }
    }

    /// Whether this station decides without a vote. Whoever plays alone in a room does.
    fn check_alone(&self, station: StationId) -> Result<(), Refusal> {
        self.check_undrawn()?;
        let mut crews = self.here().filter(|m| !m.players.is_empty());
        match (self.governance, crews.next(), crews.next()) {
            (Governance::Host, ..) | (Governance::Together, None, _) => self.check_host(station),
            (Governance::Together, Some(only), None)
                if only.players.len() == 1 && only.station == station =>
            {
                Ok(())
            }
            (Governance::Together, Some(_), _) => Err(Refusal::Together),
        }
    }

    fn forget_away(&mut self) {
        let owner = self.owner();
        let wait = mem::take(&mut self.wait);
        let is_drawn =
            |m: &Member| matches!(&wait, Wait::Drawing(drawing) if drawing.crew(m.station) > 0);
        self.members
            .retain(|m| m.presence == Presence::Here || Some(m.station) == owner || is_drawn(m));
        self.wait = wait;
        if let Some(audience) = &mut self.audience {
            audience.forget_away();
        }
    }

    fn close_if_empty(&mut self) {
        if self.is_empty() {
            self.wait = Wait::Gathering;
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
