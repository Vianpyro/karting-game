//! Packets of a phone and a station that cannot reach each other, which the server forwards. It
//! reads only what says where they go.

use std::net::SocketAddr;

use serde::{Deserialize, Serialize};

use crate::pairing::Pass;

const BINDING_REQUEST: [u8; 2] = [0, 1];
const MAGIC_COOKIE: [u8; 4] = [0x21, 0x12, 0xa4, 0x42];
const USERNAME: u16 = 6;

/// Lets a station receive the packets of its phones, for as long as its phones can be paired.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelayTicket {
    /// Name or address, and UDP port.
    pub address: String,
    /// What the server finds behind that name, for the phones.
    pub public: Option<SocketAddr>,
    /// The only certificate to accept there. HTTPS vouches for it.
    pub certificate: Vec<u8>,
    pub pass: Pass,
}

/// One packet, between the server and a station.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Relayed {
    /// Where it comes from, or goes.
    pub phone: SocketAddr,
    pub contents: Vec<u8>,
}

/// Tells a packet of WebRTC from one of QUIC on the same port, as RFC 9443 does.
pub fn is_webrtc(packet: &[u8]) -> bool {
    packet.first().is_some_and(|first| *first < 64)
}

/// Tells a check of the road, in STUN, from what travels on it.
pub fn is_check(packet: &[u8]) -> bool {
    packet.first().is_some_and(|first| *first < 4)
}

/// The session of the station that a STUN request asks for.
pub fn session_asked(packet: &[u8]) -> Option<&str> {
    let (header, mut attributes) = packet.split_at_checked(20)?;
    if header[..2] != BINDING_REQUEST || header[4..8] != MAGIC_COOKIE {
        return None;
    }
    loop {
        let (&[a, b, c, d], rest) = attributes.split_first_chunk()?;
        let length = usize::from(u16::from_be_bytes([c, d]));
        if u16::from_be_bytes([a, b]) == USERNAME {
            let name = std::str::from_utf8(rest.get(..length)?).ok()?;
            return name.split_once(':').map(|(session, _)| session);
        }
        attributes = rest.get(length.next_multiple_of(4)..)?;
    }
}

/// The session that the answer of a station describes.
pub fn session_described(sdp: &str) -> Option<&str> {
    let mut lines = sdp.lines();
    lines.find_map(|line| line.strip_prefix("a=ice-ufrag:"))
}
