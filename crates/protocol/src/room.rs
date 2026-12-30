//! What a station and the server say to each other on the reliable stream of a room.

use serde::{Deserialize, Serialize};
use sim::{Governance, Grid, GridSize, Items, Player};
use track::CupId;

use crate::invitation::EntryRefusal;
use crate::pairing::{Pass, StationKey};
use crate::race::RaceId;

/// The largest message of the stream. A track file is the bulk of it.
pub const MAX_MESSAGE: usize = 65_536;

/// The first message of a station.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub pass: Pass,
    pub key: StationKey,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMessage {
    Room(RoomView),
    /// The connection ends after it.
    Refused(EntryRefusal),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StationMessage {
    /// Those of this station, with their votes.
    Players(Vec<Player>),
    /// Bots drive the karts that no player has.
    Grid(GridSize),
    /// Goes out of the race, which goes on without this station.
    Leave,
    /// Only the host is listened to.
    Govern(Governance),
    /// The same, for the next races.
    Items(Items),
    /// Where the next race is. Without a vote, here and below: only whoever plays alone is listened
    /// to, or the host who decides.
    Cup(CupId),
    /// Starts there. Also races again once a race is over.
    Start(CupId),
    BackToLobby,
}

/// The room as one station sees it, sent whole at each change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomView {
    /// Every station of the room, in the order of the stations.
    pub stations: Vec<StationView>,
    /// Places of `stations`.
    pub you: u8,
    pub host: u8,
    /// The karts of the next race.
    pub grid: GridSize,
    /// Of the next race. A vote may still change it, until it is drawn.
    pub cup: CupId,
    pub governance: Governance,
    /// Of the next races.
    pub items: Items,
    pub stage: StageView,
    pub wait: Wait,
}

/// What comes before the next race.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Wait {
    #[default]
    Gathering,
    /// The seconds left to those who are not ready.
    Hurrying(u8),
    /// The race is drawn, and nothing changes it any more.
    Drawing {
        seconds: u8,
        /// The number of the player whose vote was drawn, if anyone voted.
        vote: Option<u8>,
    },
}

impl Wait {
    pub fn seconds(self) -> Option<u8> {
        match self {
            Self::Gathering => None,
            Self::Hurrying(seconds) | Self::Drawing { seconds, .. } => Some(seconds),
        }
    }
}

impl RoomView {
    /// How many play on each station, a station that is away having no place in the next race.
    pub fn present(&self) -> impl Iterator<Item = &StationView> {
        self.stations
            .iter()
            .filter(|station| station.reach == Reach::Here)
    }

    pub fn crews(&self) -> impl Iterator<Item = usize> {
        self.stations.iter().map(|station| match station.reach {
            Reach::Here => station.players.len(),
            Reach::Away => 0,
        })
    }
}

/// A station of the room, with those who play on it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StationView {
    /// Their players, with their votes. An away station keeps what it said last.
    pub players: Vec<Player>,
    pub reach: Reach,
}

/// Whether a station is connected. One that is not stays in the room until the next race.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reach {
    Here,
    Away,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StageView {
    Lobby,
    Race(RaceView),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaceView {
    pub id: RaceId,
    /// The track file.
    pub track: String,
    pub grid: Grid,
    pub items: Items,
    /// The first kart of the station, and how many follow. None for one that came too late.
    pub first: u8,
    pub karts: u8,
}
