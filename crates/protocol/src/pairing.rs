//! The few messages that connect a phone to a station through the server.

use std::fmt;
use std::net::SocketAddr;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sim::Readiness;
use thiserror::Error;

use crate::relay::RelayTicket;

/// Part of the path a station connects to, so that a server refuses a game it no longer speaks to.
pub const VERSION: u8 = 3;

/// The largest message either side accepts. A session description is about 1 kB.
pub const MAX_MESSAGE: usize = 16_384;

const SECRET_BYTES: usize = 16;

#[derive(Debug, Error, PartialEq, Eq)]
#[error("a secret has {} hexadecimal digits", 2 * SECRET_BYTES)]
pub struct SecretError;

macro_rules! secret {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(try_from = "String", into = "String")]
        pub struct $name([u8; SECRET_BYTES]);

        impl $name {
            /// `bytes` come from a cryptographic generator.
            pub const fn new(bytes: [u8; SECRET_BYTES]) -> Self {
                Self(bytes)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
            }
        }

        // A log must not give a secret away.
        impl fmt::Debug for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(stringify!($name))
            }
        }

        impl FromStr for $name {
            type Err = SecretError;

            fn from_str(text: &str) -> Result<Self, SecretError> {
                let digit = |byte: u8| (byte as char).to_digit(16).ok_or(SecretError);
                let mut bytes = [0; SECRET_BYTES];
                if text.len() != 2 * SECRET_BYTES {
                    return Err(SecretError);
                }
                for (byte, pair) in bytes.iter_mut().zip(text.as_bytes().chunks(2)) {
                    *byte = (digit(pair[0])? * 16 + digit(pair[1])?) as u8;
                }
                Ok(Self(bytes))
            }
        }

        impl TryFrom<String> for $name {
            type Error = SecretError;

            fn try_from(text: String) -> Result<Self, SecretError> {
                text.parse()
            }
        }

        impl From<$name> for String {
            fn from(secret: $name) -> Self {
                secret.to_string()
            }
        }
    };
}

secret!(
    /// Shown in the QR code of a station. Whoever has it can offer a phone to that station.
    #[cfg_attr(test, derive(ts_rs::TS), ts(export, type = "string"))]
    Token
);
secret!(
    /// Chosen by a phone and kept by it, so that it finds its kart again after a cut.
    #[cfg_attr(test, derive(ts_rs::TS), ts(export, type = "string"))]
    PhoneKey
);
secret!(
    /// Chosen by a running copy of the game, so that it finds its karts again after a cut.
    StationKey
);
secret!(
    /// Lets one station into one room, once.
    Pass
);

const NUMBER_BYTES: usize = 2;

/// Tells apart the servers that run at the same time behind one address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ServerNumber([u8; NUMBER_BYTES]);

impl ServerNumber {
    pub const fn new(bytes: [u8; NUMBER_BYTES]) -> Self {
        Self(bytes)
    }

    /// The server that `bytes` start with, in a pass or in the identifier of a connection.
    pub fn read(bytes: &[u8]) -> Option<Self> {
        bytes.first_chunk().copied().map(Self)
    }

    /// Writes itself at the start of `bytes`.
    pub fn mark(self, bytes: &mut [u8]) {
        for (byte, mine) in bytes.iter_mut().zip(self.0) {
            *byte = mine;
        }
    }
}

impl Pass {
    /// `bytes` come from a cryptographic generator. The pass tells which server gave it.
    pub fn from_server(number: ServerNumber, mut bytes: [u8; SECRET_BYTES]) -> Self {
        number.mark(&mut bytes);
        Self(bytes)
    }

    pub fn server(&self) -> ServerNumber {
        let [first, second, ..] = self.0;
        ServerNumber([first, second])
    }
}

/// The only message of a phone to the server.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(deny_unknown_fields)]
pub struct PairRequest {
    pub token: Token,
    pub phone: PhoneKey,
    /// A WebRTC session description.
    pub offer: String,
}

/// What the phone gets back, before the server closes the connection.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum PairReply {
    Answer {
        sdp: String,
        /// The relay as seen from the Internet. The description holds the address the station uses,
        /// which may only work on its network.
        relay: Option<SocketAddr>,
    },
    Refused {
        reason: Refusal,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Refusal {
    /// The game was closed, or shows a new code.
    UnknownStation,
    StationFull,
    /// The station has no address that a phone could reach, and no relay.
    Unreachable,
    /// The station is connected but did not answer in time.
    Silent,
    Malformed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum ServerToStation {
    Welcome {
        token: Token,
        relay: RelayTicket,
    },
    Offer {
        exchange: u32,
        phone: PhoneKey,
        sdp: String,
    },
}

/// The reply to the offer of the same number.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StationReply {
    pub exchange: u32,
    pub reply: PairReply,
}

/// Sent by a station to each of its phones, on the reliable channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum Seat {
    Playing {
        /// Shown on the screen beside the kart, from 1 to 10.
        number: u8,
        /// Red, green and blue of the kart.
        color: [u8; 3],
        /// None when it is not the time to say it. An older game does not have it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[cfg_attr(test, ts(optional, type = "\"preparing\" | \"ready\""))]
        readiness: Option<Readiness>,
    },
    /// The race has started without this phone, or the grid is full.
    Waiting,
}

/// What the menu of a screen lets its phones do, sent to them on a channel of its own. An older page
/// does not open it, and an older game ignores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Menu {
    /// A race is on.
    Closed,
    /// Another screen starts the race. Phones reach everything else.
    Guest,
    /// Any phone of the screen may start the race.
    Open,
}

/// What a phone asks of an open menu, on the same channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub enum Ask {
    Start,
    Left,
    Right,
    Up,
    Down,
    Press,
    Back,
    /// The next page of what is seen.
    Page,
    /// This player is ready, or takes it back.
    Ready,
}

impl Menu {
    pub fn allows(self, ask: Ask) -> bool {
        match self {
            Self::Closed => false,
            Self::Guest => ask != Ask::Start,
            Self::Open => true,
        }
    }
}

/// The race on the screen of a station, sent to its phones on a channel of their own. An older page
/// does not open it. Without a race there are no lines.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(deny_unknown_fields)]
pub struct Standings {
    /// From first to last.
    pub lines: Vec<Line>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(deny_unknown_fields)]
pub struct Line {
    pub number: u8,
    pub color: [u8; 3],
    /// In hundredths of a second, once this kart has finished.
    pub time: Option<u32>,
}
