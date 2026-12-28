//! Where this station plays: a room of its own, or one of the server. The rules are the same.

use std::error::Error;
use std::ops::Range;

use authority::{Room, StationId};
use bevy::prelude::*;
use input::DriveInput;
use net::station::StationError;
use net::station::online::{Link, Online, Traffic};
use prediction::{Prediction, Progress};
use protocol::invitation::{EntryRefusal, RoomCode, RoomRequest};
use protocol::pairing::StationKey;
use protocol::race::RaceId;
use protocol::room::{RaceView, RoomView, StageView, StationMessage};
use sim::{GridSize, Wish};
use track::GRID_PLACES;

use crate::choice::Offer;

/// Nobody else enters the room of a station.
const KEY: StationKey = StationKey::new([0; 16]);

/// The address of the server, when there is one.
#[derive(Clone, Debug, Resource)]
pub struct Server(pub String);

#[derive(Resource)]
pub struct Table {
    home: Home,
    away: Option<Online>,
    /// The last one known, even while the connection is being repaired.
    view: Option<RoomView>,
    /// A race this station went out of, which the server may still announce.
    left: Option<RaceId>,
    /// The track file of the rooms of the server.
    usual: String,
}

struct Home {
    room: Room,
    station: StationId,
    track: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Home,
    Connecting,
    In(RoomCode),
    Refused(EntryRefusal),
}

impl Table {
    pub fn new(offer: &Offer) -> Result<Self, Box<dyn Error>> {
        let home = Home::on(&offer.track().source)?;
        Ok(Self {
            view: home.room.view(home.station),
            home,
            away: None,
            left: None,
            usual: offer.usual().source.clone(),
        })
    }

    /// Races on another track from now on, in the room of this station.
    pub(crate) fn choose(&mut self, track: &str) -> Result<(), Box<dyn Error>> {
        if self.home.track != track {
            let grid = self.home.room.view(self.home.station).map(|view| view.grid);
            self.home = Home::on(track)?;
            if let Some(grid) = grid {
                self.home.tell(StationMessage::Grid(grid));
            }
            self.refresh();
        }
        Ok(())
    }

    /// Goes to a room of the server.
    pub fn go(&mut self, server: &Server, entry: RoomRequest) -> Result<(), StationError> {
        self.away = Some(Online::open(&server.0, entry)?);
        self.view = None;
        self.left = None;
        Ok(())
    }

    pub fn go_home(&mut self) {
        self.away = None;
        self.home.tell(StationMessage::BackToLobby);
        self.refresh();
    }

    pub fn standing(&self) -> Standing {
        match self.away.as_ref().map(Online::link) {
            None => Standing::Home,
            Some(Link::Connecting) => Standing::Connecting,
            Some(Link::Open { code, .. }) => Standing::In(code),
            Some(Link::Refused(reason)) => Standing::Refused(reason),
        }
    }

    /// None without a connection to the server.
    pub(crate) fn traffic(&self) -> Option<Traffic> {
        self.away.as_ref()?.traffic()
    }

    pub fn is_home(&self) -> bool {
        self.away.is_none()
    }

    pub fn view(&self) -> Option<&RoomView> {
        self.view.as_ref()
    }

    pub fn is_host(&self) -> bool {
        self.view.as_ref().is_some_and(|view| view.you == view.host)
    }

    /// The race this station takes part in.
    pub fn race(&self) -> Option<&RaceView> {
        match &self.view.as_ref()?.stage {
            StageView::Race(race) if race.karts > 0 && self.left != Some(race.id) => Some(race),
            _ => None,
        }
    }

    /// The track file of the race, or of the next one.
    pub fn track(&self) -> &str {
        let next = match self.away {
            Some(_) => &self.usual,
            None => &self.home.track,
        };
        self.race().map_or(next, |race| &race.track)
    }

    /// The places of the local players in the race, or in the next one.
    pub fn places(&self) -> Range<usize> {
        if let Some(race) = self.race() {
            let first = usize::from(race.first);
            return first..first + usize::from(race.karts);
        }
        let Some(view) = &self.view else {
            return 0..GRID_PLACES;
        };
        let count = |stations: &[u8]| stations.iter().copied().map(usize::from).sum();
        let you = usize::from(view.you);
        let first: usize = count(view.stations.get(..you).unwrap_or_default());
        let others =
            count(&view.stations) - count(view.stations.get(you..=you).unwrap_or_default());
        first..first + GRID_PLACES.saturating_sub(others)
    }

    /// What each player of this station chose, from the next race on.
    pub fn bring(&mut self, players: Vec<Wish>) {
        match &self.away {
            Some(online) => online.bring(players),
            None => self.home.tell(StationMessage::Players(players)),
        }
    }

    /// Adds karts to the next race, or removes some. Without effect unless this station decides.
    pub fn resize(&mut self, more: isize) {
        let Some(view) = self.view.as_ref().filter(|_| self.is_host()) else {
            return;
        };
        let karts = view.grid.get().saturating_add_signed(more);
        let Some(grid) = GridSize::new(karts.max(players(view))) else {
            return;
        };
        match &self.away {
            Some(online) => online.resize(grid),
            None => self.home.tell(StationMessage::Grid(grid)),
        }
    }

    /// Without effect unless this station decides, and no race is under way.
    pub fn start(&mut self) {
        match &self.away {
            Some(online) => online.start(),
            None => self.home.tell(StationMessage::Start),
        }
    }

    /// Goes out of the race. The others go on without a station that is not the host.
    pub fn leave_race(&mut self) {
        let Some(race) = self.race().map(|race| race.id) else {
            return;
        };
        match &self.away {
            Some(online) if self.is_host() => {
                online.back_to_lobby();
                self.left = Some(race);
            }
            _ => self.go_home(),
        }
    }

    /// Reads again what the room is.
    pub fn refresh(&mut self) {
        match &self.away {
            None => self.view = self.home.room.view(self.home.station),
            Some(online) => match online.link() {
                Link::Connecting => {}
                Link::Open { room, .. } => self.view = Some(room),
                Link::Refused(_) => self.view = None,
            },
        }
    }

    /// Runs one tick of a race, with what the local players ask.
    pub(crate) fn run(
        &mut self,
        prediction: &mut Prediction,
        players: &[Option<DriveInput>],
    ) -> Progress {
        let Some(online) = &self.away else {
            return self.home.run(prediction, players);
        };
        if let Some(state) = online.take_state()
            && let Err(e) = prediction.receive(&state)
        {
            warn!("the server sent a state that cannot be used: {e}");
        }
        let progress = prediction.drive(players);
        // Every other tick, each datagram repeating what the server may lack.
        if prediction.race().tick().count().is_multiple_of(2)
            && let Some(inputs) = prediction.outgoing()
        {
            online.drive(inputs);
        }
        progress
    }

    /// How fast ticks have to follow each other.
    pub(crate) fn speed(&self, prediction: &Prediction) -> f64 {
        match self.away {
            Some(_) => prediction.speed(),
            None => 1.0,
        }
    }
}

/// Those of every station of the room.
pub(crate) fn players(view: &RoomView) -> usize {
    view.stations.iter().copied().map(usize::from).sum()
}

impl Home {
    fn on(track: &str) -> Result<Self, Box<dyn Error>> {
        let mut room = Room::new(track)?;
        let station = room.enter(KEY)?;
        Ok(Self {
            room,
            station,
            track: track.into(),
        })
    }

    fn tell(&mut self, message: StationMessage) {
        if let Err(refusal) = self.room.receive(self.station, message) {
            debug!("the room refuses: {refusal}");
        }
    }

    /// The room answers within the tick, so nothing is ever corrected.
    fn run(&mut self, prediction: &mut Prediction, players: &[Option<DriveInput>]) -> Progress {
        let progress = prediction.drive(players);
        if let Some(inputs) = prediction.outgoing() {
            self.room.drive(self.station, &inputs);
        }
        self.room.tick();
        if let Some(state) = self.room.state(self.station)
            && let Err(e) = prediction.receive(&state)
        {
            error!("the room lost the race: {e}");
        }
        progress
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::choice::Steps;
    use crate::choice::tests::offer_of;

    #[test]
    fn another_track_keeps_the_grid_and_the_same_one_changes_nothing() {
        let offer = offer_of(1, Steps::OnlyChoices);
        let mut table = Table::new(&offer).unwrap();
        let house = table.track().to_owned();
        table.resize(-4);
        table.refresh();
        let grid = table.view().unwrap().grid;
        assert_eq!(grid.get(), GRID_PLACES - 4);

        // The same road, written in another way.
        let other = format!("# Another one.\n{house}");
        table.choose(&other).unwrap();
        assert_eq!(table.track(), other);
        assert_eq!(table.view().unwrap().grid, grid);

        let wish = Wish {
            vehicle: Some(sim::Vehicle::Tractor),
            ..Wish::default()
        };
        table.bring(vec![wish]);
        table.start();
        table.refresh();
        let race = table.race().unwrap();
        assert_eq!(race.grid.entrants()[0], wish.at(0));
        table.choose(&other).unwrap();
        assert!(table.race().is_some(), "the room was made again");
        assert!(table.choose("not a track").is_err());
    }
}
