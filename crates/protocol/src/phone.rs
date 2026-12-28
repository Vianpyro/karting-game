//! The driving packet a phone sends to its station 60 times per second.

use input::{Acceleration, Button, DriveInput, Pedal, Steer, Throw};
use thiserror::Error;

pub const VERSION: u8 = 2;
/// Without the acceleration, from the page of an older server.
// shortcut: read as automatic, drop it when the version of the pairing goes up.
const OLDER: u8 = 1;
pub const PACKET_LEN: usize = 8;

const STEER_STEPS: i16 = i16::MAX;
const DRIFT_BIT: u8 = 0b100;
const STANDINGS_BIT: u8 = 0b1000;
const MANUAL_BIT: u8 = 0b1_0000;

/// Each packet is complete, so that a lost one is made up for by the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrivePacket {
    pub sequence: Sequence,
    pub steer: Steer,
    pub pedal: Pedal,
    pub acceleration: Acceleration,
    pub drift: Button,
    /// Counts the uses of an item and wraps around. A single press could be lost with its packet.
    pub item_uses: u8,
    pub throw: Throw,
    /// Asks the screen for the standings, and nothing of the kart.
    pub standings: Button,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sequence(pub u16);

impl Sequence {
    /// Compares across the wrap, as long as the two are less than half a turn apart.
    pub fn is_newer_than(self, other: Self) -> bool {
        let ahead = self.0.wrapping_sub(other.0);
        ahead != 0 && ahead < 1 << 15
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PacketError {
    #[error("a driving packet has {PACKET_LEN} bytes, not {0}")]
    Length(usize),
    #[error("this station speaks version {VERSION}, not {0}")]
    Version(u8),
    #[error("steering out of range")]
    Steer,
    #[error("unknown pedal or button bits {0:#010b}")]
    Controls(u8),
    #[error("unknown throw direction {0}")]
    Throw(u8),
}

impl DrivePacket {
    pub fn encode(self) -> [u8; PACKET_LEN] {
        let [seq_low, seq_high] = self.sequence.0.to_le_bytes();
        let steer = (self.steer.get() * f32::from(STEER_STEPS)).round() as i16;
        let [steer_low, steer_high] = steer.to_le_bytes();
        let pedal = match self.pedal {
            Pedal::Coast => 0,
            Pedal::Accelerate => 1,
            Pedal::Brake => 2,
        };
        let bit = |button, bit| match button {
            Button::Up => 0,
            Button::Down => bit,
        };
        let buttons = bit(self.drift, DRIFT_BIT) + bit(self.standings, STANDINGS_BIT);
        let acceleration = match self.acceleration {
            Acceleration::Automatic => 0,
            Acceleration::Manual => MANUAL_BIT,
        };
        let throw = match self.throw {
            Throw::Forward => 0,
            Throw::Backward => 1,
        };
        [
            VERSION,
            seq_low,
            seq_high,
            steer_low,
            steer_high,
            pedal + acceleration + buttons,
            self.item_uses,
            throw,
        ]
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, PacketError> {
        let &[
            version,
            seq_low,
            seq_high,
            steer_low,
            steer_high,
            controls,
            item_uses,
            throw,
        ] = bytes
        else {
            return Err(PacketError::Length(bytes.len()));
        };
        let known = match version {
            VERSION => DRIFT_BIT | STANDINGS_BIT | MANUAL_BIT,
            OLDER => DRIFT_BIT | STANDINGS_BIT,
            other => return Err(PacketError::Version(other)),
        };
        let steer = i16::from_le_bytes([steer_low, steer_high]);
        if steer < -STEER_STEPS {
            return Err(PacketError::Steer);
        }
        let pedal = match controls & !known {
            0 => Pedal::Coast,
            1 => Pedal::Accelerate,
            2 => Pedal::Brake,
            _ => return Err(PacketError::Controls(controls)),
        };
        let button = |bit| {
            if controls & bit == 0 {
                Button::Up
            } else {
                Button::Down
            }
        };
        Ok(Self {
            sequence: Sequence(u16::from_le_bytes([seq_low, seq_high])),
            steer: Steer::new(f32::from(steer) / f32::from(STEER_STEPS)),
            pedal,
            acceleration: if controls & MANUAL_BIT == 0 {
                Acceleration::Automatic
            } else {
                Acceleration::Manual
            },
            drift: button(DRIFT_BIT),
            item_uses,
            throw: match throw {
                0 => Throw::Forward,
                1 => Throw::Backward,
                other => return Err(PacketError::Throw(other)),
            },
            standings: button(STANDINGS_BIT),
        })
    }
}

/// Keeps the newest packet of one phone and turns it into inputs.
#[derive(Debug, Default)]
pub struct PhoneInput {
    link: Link,
}

#[derive(Debug, Default)]
enum Link {
    #[default]
    Silent,
    Driving {
        newest: DrivePacket,
        /// Uses already given to the simulation.
        used: u8,
    },
}

impl PhoneInput {
    /// Packets that arrive late or twice are ignored.
    pub fn receive(&mut self, packet: DrivePacket) {
        match &mut self.link {
            Link::Silent => {
                self.link = Link::Driving {
                    newest: packet,
                    used: packet.item_uses,
                };
            }
            Link::Driving { newest, .. } => {
                if packet.sequence.is_newer_than(newest.sequence) {
                    *newest = packet;
                }
            }
        }
    }

    pub fn standings(&self) -> Button {
        match &self.link {
            Link::Silent => Button::Up,
            Link::Driving { newest, .. } => newest.standings,
        }
    }

    /// The input of the next tick. An item is used on one tick only, however many presses came.
    pub fn take(&mut self) -> DriveInput {
        match &mut self.link {
            Link::Silent => DriveInput::default(),
            Link::Driving { newest, used } => {
                let item = (newest.item_uses != *used).then_some(newest.throw);
                *used = newest.item_uses;
                DriveInput {
                    steer: newest.steer,
                    pedal: newest.pedal,
                    acceleration: newest.acceleration,
                    drift: newest.drift,
                    item,
                }
            }
        }
    }
}
