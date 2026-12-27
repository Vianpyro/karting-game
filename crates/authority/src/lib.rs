//! One room of the server, without its sockets. It alone decides what happens in a race.

mod line;

use std::sync::Arc;

use input::DriveInput;
use protocol::pairing::StationKey;
use protocol::race::{Inputs, RaceId, State};
use protocol::room::{RaceView, RoomView, StageView, StationMessage};
pub use session::StationId;
use session::{NextPlayers, Racing, Refusal, Session, Stage};
use sim::GridSize;
use track::{Track, TrackError};

use line::Line;

#[derive(Debug)]
pub struct Room {
    source: String,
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
    /// `source` is the track file.
    pub fn new(source: &str) -> Result<Self, TrackError> {
        Ok(Self {
            source: source.into(),
            session: Session::new(Arc::new(Track::parse(source)?)),
            guests: Vec::new(),
            race: RaceId::default(),
            applied: Vec::new(),
        })
    }

    /// The room that another server left with `grid` and the keys of `stations`.
    pub fn moved(
        source: &str,
        grid: GridSize,
        stations: &[StationKey],
    ) -> Result<Self, TrackError> {
        let mut room = Self::new(source)?;
        let track = Arc::new(Track::parse(source)?);
        let (session, expected) = Session::moved(track, grid, stations.len());
        room.session = session;
        let guests = stations.iter().zip(expected);
        room.guests = guests
            .map(|(key, station)| Guest {
                key: *key,
                station,
                line: Line::default(),
            })
            .collect();
        Ok(room)
    }

    /// Its stations, those expected back included, in the order of their arrival.
    pub fn stations(&self) -> impl Iterator<Item = StationKey> {
        self.guests.iter().map(|g| g.key)
    }

    pub fn grid(&self) -> GridSize {
        self.session.grid()
    }

    /// False once only the results are left to see.
    pub fn is_racing(&self) -> bool {
        matches!(self.session.stage(), Stage::Race(racing) if !racing.is_over())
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

    pub fn lose(&mut self, station: StationId) {
        self.session.lose(station);
        self.forget_gone();
    }

    pub fn is_empty(&self) -> bool {
        self.session.is_empty()
    }

    pub fn receive(&mut self, from: StationId, message: StationMessage) -> Result<(), Refusal> {
        match message {
            StationMessage::Players(vehicles) => self.session.bring(from, vehicles),
            StationMessage::Grid(size) => self.session.resize(from, size)?,
            StationMessage::Start => {
                self.session.start(from, NextPlayers::Rotate)?;
                self.race.0 = self.race.0.wrapping_add(1);
                self.applied.clear();
                for guest in &mut self.guests {
                    guest.line = Line::default();
                }
                self.forget_gone();
            }
            StationMessage::BackToLobby => {
                self.session.back_to_lobby(from)?;
                self.forget_gone();
            }
        }
        Ok(())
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

    /// Advances the race, if there is one.
    pub fn tick(&mut self) {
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
        let place = |wanted| line_up.iter().position(|(s, _)| *s == wanted);
        Some(RoomView {
            stations: line_up.iter().map(|(_, k)| k.len() as u8).collect(),
            you: place(station)? as u8,
            host: place(self.session.host()?)? as u8,
            grid: self.session.grid(),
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
            track: self.source.clone(),
            grid: racing.race().vehicles().clone(),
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
