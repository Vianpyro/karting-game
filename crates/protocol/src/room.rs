//! What a station and the server say to each other on the reliable stream of a room.

use serde::{Deserialize, Serialize};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StationMessage {
    /// How many people play on this station.
    Players(u8),
    /// Only the host is listened to, here and below. Also races again once a race is over.
    Start,
    BackToLobby,
}

/// The room as one station sees it, sent whole at each change.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomView {
    /// The players of each station, in the order of their numbers.
    pub stations: Vec<u8>,
    /// Places of `stations`.
    pub you: u8,
    pub host: u8,
    pub stage: StageView,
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
    pub grid: u8,
    /// The first kart of the station, and how many follow. None for one that came too late.
    pub first: u8,
    pub karts: u8,
}
