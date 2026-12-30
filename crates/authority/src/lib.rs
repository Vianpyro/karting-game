//! One room of the server, without its sockets. It alone decides what happens in a race.

mod line;

use input::DriveInput;
use protocol::pairing::StationKey;
use protocol::race::{Inputs, RaceId, State};
use protocol::room::{RaceView, Reach, RoomView, StageView, StationMessage, StationView, Wait};
use session::{NextPlayers, Presence, Racing, Refusal, Session, Stage};
use sim::TICKS_PER_SECOND;

use line::Line;
pub use session::{Course, Courses, DRAW, Lots, StationId, Terms, over_since};

#[derive(Debug)]
pub struct Room {
    session: Session,
    guests: Vec<Guest>,
    race: RaceId,
    /// What each kart was asked during the last tick. A bot drove the others.
    applied: Vec<Option<DriveInput>>,
}

#[derive(Debug)]
struct Guest {
    key: StationKey,
    station: StationId,
    line: Line,
}

impl Room {
    pub fn new(courses: &Courses, lots: Lots) -> Self {
        Self::of(Session::new(courses, lots))
    }

    fn of(session: Session) -> Self {
        Self {
            session,
            guests: Vec::new(),
            race: RaceId::default(),
            applied: Vec::new(),
        }
    }

    /// The room that another server left with the keys of `stations`. None when its cup is unknown
    /// here.
    pub fn moved(
        courses: &Courses,
        lots: Lots,
        terms: &Terms,
        stations: &[StationKey],
    ) -> Option<Self> {
        let (session, expected) = Session::moved(courses, lots, terms, stations.len())?;
        let mut room = Self::of(session);
        let guests = stations.iter().zip(expected);
        room.guests = guests
            .map(|(key, station)| Guest {
                key: *key,
                station,
                line: Line::default(),
            })
            .collect();
        Some(room)
    }

    /// Its stations, those expected back included, in the order of their arrival.
    pub fn stations(&self) -> impl Iterator<Item = StationKey> {
        self.guests.iter().map(|g| g.key)
    }

    pub fn terms(&self) -> Terms {
        self.session.terms()
    }

    /// Of the next race.
    pub fn next(&self) -> &Course {
        self.session.course()
    }

    /// False once only the results are left to see.
    pub fn is_racing(&self) -> bool {
        matches!(self.session.stage(), Stage::Race(racing) if !racing.is_over())
    }

    /// The one that is run, or the last one.
    pub fn race(&self) -> RaceId {
        self.race
    }

    pub fn is_in_lobby(&self) -> bool {
        matches!(self.session.stage(), Stage::Lobby)
    }

    /// A station whose key is known gets its karts back.
    pub fn enter(&mut self, key: StationKey) -> Result<StationId, Refusal> {
        let known = self.guests.iter().find(|g| g.key == key);
        if let Some(station) = known.map(|g| g.station)
            && self.session.come_back(station)
        {
            return Ok(station);
        }
        let station = self.session.join()?;
        self.guests.retain(|g| g.key != key);
        self.guests.push(Guest {
            key,
            station,
            line: Line::default(),
        });
        Ok(station)
    }

    /// The station leaves on purpose. It keeps its karts while a race is on, and is forgotten
    /// otherwise.
    pub fn leave(&mut self, station: StationId) {
        self.session.leave(station);
        self.forget_gone();
    }

    pub fn lose(&mut self, station: StationId) {
        self.session.lose(station);
        self.forget_gone();
    }

    pub fn is_empty(&self) -> bool {
        self.session.is_empty()
    }

    pub fn receive(&mut self, from: StationId, message: StationMessage) -> Result<(), Refusal> {
        match message {
            StationMessage::Players(players) => self.session.bring(from, players)?,
            StationMessage::Grid(size) => self.session.resize(from, size)?,
            StationMessage::Leave => {
                self.session.leave_race(from);
                self.forget_gone();
            }
            StationMessage::Govern(governance) => self.session.govern(from, governance)?,
            StationMessage::Items(items) => self.session.deal(from, items)?,
            StationMessage::Cup(cup) => self.session.move_to(from, &cup)?,
            StationMessage::Start(cup) => {
                self.session.move_to(from, &cup)?;
                self.session.start(from, NextPlayers::Rotate)?;
                self.open_race();
            }
            StationMessage::BackToLobby => {
                self.session.back_to_lobby(from)?;
                self.forget_gone();
            }
        }
        Ok(())
    }

    fn open_race(&mut self) {
        self.race.0 = self.race.0.wrapping_add(1);
        self.applied.clear();
        for guest in &mut self.guests {
            guest.line = Line::default();
        }
        self.forget_gone();
    }

    /// Goes back to the lobby whatever the players say.
    pub fn close_race(&mut self) {
        if !self.is_in_lobby() {
            self.session.close_race();
            self.forget_gone();
        }
    }

    /// What comes before the next race.
    pub fn wait(&self) -> Wait {
        let seconds = |ticks: u32| ticks.div_ceil(TICKS_PER_SECOND) as u8;
        match self.session.wait() {
            session::Wait::Gathering => Wait::Gathering,
            session::Wait::Hurrying(left) => Wait::Hurrying(seconds(*left)),
            session::Wait::Drawing(drawing) => Wait::Drawing {
                seconds: seconds(drawing.left),
                vote: drawing.vote.map(|number| number as u8),
            },
        }
    }

    /// Inputs for another race, for other karts or from too far ahead are ignored.
    pub fn drive(&mut self, from: StationId, inputs: &Inputs) {
        let Stage::Race(racing) = self.session.stage() else {
            return;
        };
        let players = racing.karts_of(from).len();
        if inputs.race != self.race || inputs.rows.iter().any(|row| row.len() != players) {
            return;
        }
        if let Some(guest) = self.guests.iter_mut().find(|g| g.station == from) {
            guest.line.receive(inputs, racing.race().tick());
        }
    }

    /// Advances the race, if there is one, and what comes before the next one.
    pub fn tick(&mut self) {
        self.advance();
        if self.session.count_down() {
            self.open_race();
        }
    }

    fn advance(&mut self) {
        let Some(racing) = self.session.racing_mut() else {
            return;
        };
        let race = racing.race();
        let now = race.tick();
        self.applied.clear();
        self.applied.resize(race.grid().get(), None);
        for guest in &mut self.guests {
            let karts = racing.karts_of(guest.station);
            let asked = guest.line.take(now);
            for (kart, input) in self.applied[karts].iter_mut().zip(asked) {
                *kart = *input;
            }
        }
        let inputs = bots::complete(racing.race(), &self.applied);
        racing.step(|kart| inputs[kart.index()]);
    }

    /// What to send a station now.
    pub fn state(&self, station: StationId) -> Option<State> {
        let Stage::Race(racing) = self.session.stage() else {
            return None;
        };
        let guest = self.guests.iter().find(|g| g.station == station)?;
        Some(State {
            race: self.race,
            awaited: guest.line.awaited(),
            snapshot: racing.race().snapshot(),
            inputs: self.applied.iter().copied().map(Into::into).collect(),
        })
    }

    /// None for a station that is not in the room.
    pub fn view(&self, station: StationId) -> Option<RoomView> {
        let line_up: Vec<_> = self.session.line_up().collect();
        let listing = self.session.listing();
        let place = |wanted| listing.iter().position(|(s, _)| *s == wanted);
        let stations = listing.iter().map(|&(station, presence)| match presence {
            Presence::Here => {
                let places = line_up.iter().find(|(s, _)| *s == station);
                let places = places.map_or(0..0, |(_, places)| places.clone());
                StationView {
                    players: self.session.players(station, &places),
                    reach: Reach::Here,
                }
            }
            Presence::Away => StationView {
                players: self.session.kept_players(station),
                reach: Reach::Away,
            },
        });
        Some(RoomView {
            stations: stations.collect(),

            you: place(station)? as u8,
            host: place(self.session.host()?)? as u8,
            grid: self.session.grid(),
            cup: self.next().cup().clone(),
            governance: self.session.governance(),
            items: self.session.items(),
            wait: self.wait(),
            stage: match self.session.stage() {
                Stage::Lobby => StageView::Lobby,
                Stage::Race(racing) => StageView::Race(self.race_view(racing, station)),
            },
        })
    }

    fn race_view(&self, racing: &Racing, station: StationId) -> RaceView {
        let karts = racing.karts_of(station);
        RaceView {
            id: self.race,
            track: racing.course().source().into(),
            grid: racing.race().entrants().clone(),
            items: racing.race().items(),
            first: karts.start as u8,
            karts: karts.len() as u8,
        }
    }

    fn forget_gone(&mut self) {
        let Self {
            session, guests, ..
        } = self;
        guests.retain(|g| session.has(g.station));
    }
}
