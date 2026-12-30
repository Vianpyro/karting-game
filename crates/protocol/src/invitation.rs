//! How a station enters a room: its code against a ticket, over HTTPS.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::pairing::Pass;

/// Part of the path a station asks, so that a server refuses a game it no longer speaks to. It
/// covers the messages of the room and of the race too.
pub const VERSION: u8 = 17;

const CODE_BYTES: usize = 5;
const CODE_DIGITS: usize = 8;
/// Without I, L, O and U, which are read as something else.
const DIGITS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// What friends tell each other to play together, such as `K7QP-2M9X`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RoomCode([u8; CODE_BYTES]);

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("a room code has {CODE_DIGITS} letters and digits")]
pub struct RoomCodeError;

impl RoomCode {
    /// How many letters and digits are typed.
    pub const LENGTH: usize = CODE_DIGITS;
    pub const DIGITS: &[u8; 32] = DIGITS;

    /// The digit of a code that this letter stands for, once the case and letters taken for a digit
    /// are forgiven.
    pub fn digit(letter: char) -> Option<char> {
        let letter = match letter.to_ascii_uppercase() {
            'O' => '0',
            'I' | 'L' => '1',
            other => other,
        };
        DIGITS
            .contains(&u8::try_from(letter).ok()?)
            .then_some(letter)
    }

    /// `bytes` come from a cryptographic generator.
    pub const fn new(bytes: [u8; CODE_BYTES]) -> Self {
        Self(bytes)
    }
}

impl fmt::Display for RoomCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let bits = self.0.iter().fold(0, |bits, b| (bits << 8) + u64::from(*b));
        for place in 0..CODE_DIGITS {
            if place == CODE_DIGITS / 2 {
                f.write_str("-")?;
            }
            let digit = bits >> (5 * (CODE_DIGITS - 1 - place)) & 31;
            write!(f, "{}", DIGITS[digit as usize] as char)?;
        }
        Ok(())
    }
}

// Whoever has the code can enter, so a log must not give it away.
impl fmt::Debug for RoomCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RoomCode")
    }
}

impl FromStr for RoomCode {
    type Err = RoomCodeError;

    /// Forgives case, spaces, the dash, and letters taken for a digit.
    fn from_str(text: &str) -> Result<Self, RoomCodeError> {
        let mut bits = 0_u64;
        let mut count = 0;
        for letter in text.chars().filter(|c| *c != '-' && !c.is_whitespace()) {
            let letter = Self::digit(letter);
            let digit = DIGITS.iter().position(|d| Some(char::from(*d)) == letter);
            count += 1;
            if count > CODE_DIGITS {
                return Err(RoomCodeError);
            }
            bits = (bits << 5) + digit.ok_or(RoomCodeError)? as u64;
        }
        if count != CODE_DIGITS {
            return Err(RoomCodeError);
        }
        let [_, _, _, bytes @ ..] = bits.to_be_bytes();
        Ok(Self(bytes))
    }
}

impl TryFrom<String> for RoomCode {
    type Error = RoomCodeError;

    fn try_from(text: String) -> Result<Self, RoomCodeError> {
        text.parse()
    }
}

impl From<RoomCode> for String {
    fn from(code: RoomCode) -> Self {
        code.to_string()
    }
}

/// The only message of a station on this connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum RoomRequest {
    Create,
    Join { code: RoomCode },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum RoomReply {
    Ticket(Ticket),
    Refused { reason: EntryRefusal },
}

/// Opens the door of one room, once and for a short time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ticket {
    pub code: RoomCode,
    /// Name or address, and UDP port.
    pub address: String,
    /// The only certificate to accept there. HTTPS vouches for it.
    pub certificate: Vec<u8>,
    pub pass: Pass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EntryRefusal {
    /// No room has this code, or it was closed.
    UnknownRoom,
    RoomFull,
    /// The server has too many rooms, or too many wrong codes were tried.
    Busy,
    /// The game and the server have different versions.
    Version,
}
