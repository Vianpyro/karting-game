//! What a station and the server say to each other on the reliable stream of a room.

use serde::{Deserialize, Serialize};
use sim::{Grid, GridSize, Player, Readiness};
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
    /// Those of this station.
    Players(Vec<Player>),
    /// Only the host is listened to, here and below. Bots drive the karts that no player has.
    Grid(GridSize),
    /// Where the next race is.
    Cup(CupId),
    /// Also races again once a race is over.
    Start,
    BackToLobby,
}

/// The room as one station sees it, sent whole at each change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomView {
    /// What the players of each station say, in the order of their numbers.
    pub stations: Vec<Vec<Readiness>>,
    /// Places of `stations`.
    pub you: u8,
    pub host: u8,
    /// The karts of the next race.
    pub grid: GridSize,
    /// Of the next race.
    pub cup: CupId,
    pub stage: StageView,
    /// The seconds left before the next race, once everyone is ready for it.
    pub countdown: Option<u8>,
}

impl RoomView {
    /// How many play on each station.
    pub fn crews(&self) -> impl Iterator<Item = usize> {
        self.stations.iter().map(Vec::len)
    }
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
    /// The first kart of the station, and how many follow. None for one that came too late.
    pub first: u8,
    pub karts: u8,
}
