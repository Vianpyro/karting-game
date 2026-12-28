//! What a station and the server send each other 60 times per second while racing. A lost datagram
//! is made up for by the next one.

use input::{Acceleration, Button, DriveInput, Pedal, Steer, Throw};
use serde::{Deserialize, Serialize};
use sim::{Snapshot, Tick};
use thiserror::Error;

/// The largest datagram either side sends. QUIC guarantees room for 1200 bytes with its headers.
pub const MAX_DATAGRAM: usize = 1_100;

/// How many ticks a station may be ahead of the last state it received, a quarter of a second.
pub const MAX_LEAD: usize = 30;

const STEER_STEPS: f32 = i16::MAX as f32;
const DRIFT_BIT: u8 = 0b100;
const ITEM_BITS: u8 = 0b1_1000;
const MANUAL_BIT: u8 = 0b10_0000;
/// Takes the place of the pedal, where no input has this value.
const NOBODY: u8 = 0b11;

/// Tells a race from the previous one in the same room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaceId(pub u32);

/// What a kart is asked, in three bytes, or that nobody drives it. Ten players repeat 30 ticks of
/// them in one datagram.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "[u8; 3]", into = "[u8; 3]")]
pub struct WireInput([u8; 3]);

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("these bytes are not an input")]
pub struct WireInputError;

impl From<Option<DriveInput>> for WireInput {
    fn from(input: Option<DriveInput>) -> Self {
        let Some(input) = input else {
            return Self([0, 0, NOBODY]);
        };
        let steer = (input.steer.get() * STEER_STEPS).round() as i16;
        let [low, high] = steer.to_le_bytes();
        let pedal = match input.pedal {
            Pedal::Coast => 0,
            Pedal::Accelerate => 1,
            Pedal::Brake => 2,
        };
        let drift = match input.drift {
            Button::Up => 0,
            Button::Down => DRIFT_BIT,
        };
        let item = match input.item {
            None => 0,
            Some(Throw::Forward) => 0b0_1000,
            Some(Throw::Backward) => 0b1_0000,
        };
        let acceleration = match input.acceleration {
            Acceleration::Automatic => 0,
            Acceleration::Manual => MANUAL_BIT,
        };
        Self([low, high, pedal + acceleration + drift + item])
    }
}

impl From<WireInput> for Option<DriveInput> {
    fn from(WireInput([low, high, controls]): WireInput) -> Self {
        if controls & NOBODY == NOBODY {
            return None;
        }
        Some(DriveInput {
            steer: Steer::new(f32::from(i16::from_le_bytes([low, high])) / STEER_STEPS),
            pedal: match controls & 0b11 {
                1 => Pedal::Accelerate,
                2 => Pedal::Brake,
                _ => Pedal::Coast,
            },
            acceleration: if controls & MANUAL_BIT == 0 {
                Acceleration::Automatic
            } else {
                Acceleration::Manual
            },
            drift: if controls & DRIFT_BIT == 0 {
                Button::Up
            } else {
                Button::Down
            },
            item: match controls & ITEM_BITS {
                0b0_1000 => Some(Throw::Forward),
                0b1_0000 => Some(Throw::Backward),
                _ => None,
            },
        })
    }
}

impl TryFrom<[u8; 3]> for WireInput {
    type Error = WireInputError;

    fn try_from(bytes: [u8; 3]) -> Result<Self, WireInputError> {
        let input = Self(bytes);
        // Only the bytes that writing an input gives are accepted.
        if Self::from(Option::<DriveInput>::from(input)) == input {
            Ok(input)
        } else {
            Err(WireInputError)
        }
    }
}

impl From<WireInput> for [u8; 3] {
    fn from(input: WireInput) -> Self {
        input.0
    }
}

/// From a station: what its players asked for, at each tick the server may still need.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inputs {
    pub race: RaceId,
    /// The tick of the first row.
    pub first: Tick,
    /// One row per tick, with one input per player of the station. A bot replaces a player whose
    /// device is silent.
    pub rows: Vec<Vec<WireInput>>,
}

/// From the server: the race as it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct State {
    pub race: RaceId,
    /// The first tick for which the server has nothing from this station.
    pub awaited: Tick,
    pub snapshot: Snapshot,
    /// What each kart was last asked for. A bot drives the others.
    pub inputs: Vec<WireInput>,
}

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("this is not a message of this version of the game")]
pub struct DecodeError;

pub fn encode(message: &impl Serialize) -> Vec<u8> {
    // Writing to memory cannot fail, and these types have no sequence of unknown length.
    postcard::to_stdvec(message).unwrap_or_default()
}

pub fn decode<'a, T: Deserialize<'a>>(bytes: &'a [u8]) -> Result<T, DecodeError> {
    match postcard::take_from_bytes(bytes) {
        Ok((message, [])) => Ok(message),
        _ => Err(DecodeError),
    }
}
