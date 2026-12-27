//! What the front and its servers send each other, one frame in each datagram.

use std::net::{Ipv6Addr, SocketAddr};

use protocol::pairing::ServerNumber;
use protocol::race::{decode, encode};
use serde::{Deserialize, Serialize};

/// How often a server tells the front that it is there.
pub(crate) const ANNOUNCE: std::time::Duration = std::time::Duration::from_secs(1);

const PACKET: u8 = 0;
const NOTE: u8 = 1;
/// The kind, then the address and the port of the client.
pub(crate) const PACKET_HEADER: usize = 1 + 16 + 2;

/// From a server that is ready.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Announcement {
    pub(crate) number: ServerNumber,
    /// When it started, in milliseconds since 1970. The last one gets the new rooms.
    pub(crate) since: u64,
    /// The TCP port of the page.
    pub(crate) web: u16,
    /// The TCP port for the other servers.
    pub(crate) door: u16,
}

/// The answer to an announcement. Addresses are those of the doors.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Place {
    Newest { elders: Vec<SocketAddr> },
    Leaving { newest: SocketAddr },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Frame<'a> {
    /// A packet from a client, or for one.
    Packet {
        client: SocketAddr,
        contents: &'a [u8],
    },
    Note(&'a [u8]),
}

pub(crate) fn packet(client: SocketAddr, contents: &[u8]) -> Vec<u8> {
    let ip = match client {
        SocketAddr::V4(client) => client.ip().to_ipv6_mapped(),
        SocketAddr::V6(client) => *client.ip(),
    };
    let mut frame = Vec::with_capacity(PACKET_HEADER + contents.len());
    frame.push(PACKET);
    frame.extend(ip.octets());
    frame.extend(client.port().to_be_bytes());
    frame.extend(contents);
    frame
}

pub(crate) fn note(content: &impl Serialize) -> Vec<u8> {
    let mut frame = vec![NOTE];
    frame.extend(encode(content));
    frame
}

impl<'a> Frame<'a> {
    pub(crate) fn read(frame: &'a [u8]) -> Option<Self> {
        match frame.split_first()? {
            (&PACKET, rest) => {
                let (ip, rest) = rest.split_first_chunk::<16>()?;
                let (port, contents) = rest.split_first_chunk()?;
                let ip = Ipv6Addr::from(*ip).to_canonical();
                let client = (ip, u16::from_be_bytes(*port)).into();
                Some(Self::Packet { client, contents })
            }
            (&NOTE, rest) => Some(Self::Note(rest)),
            _ => None,
        }
    }
}

/// The server that a QUIC packet is for. A game older than the front gives a random one at first.
pub(crate) fn server_asked(packet: &[u8]) -> Option<ServerNumber> {
    let (first, rest) = packet.split_first()?;
    let is_long = first & 0x80 != 0;
    // A long header has the version and the length of the identifier before it.
    let id = if is_long { rest.get(5..)? } else { rest };
    ServerNumber::read(id)
}

pub(crate) fn announcement(note: &[u8]) -> Option<Announcement> {
    decode(note).ok()
}

pub(crate) fn place(note: &[u8]) -> Option<Place> {
    decode(note).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_keeps_the_client_and_its_packet() {
        for client in ["192.0.2.1:5000", "[2001:db8::1]:5000"] {
            let client = client.parse().unwrap();
            let frame = packet(client, &[64, 1, 2]);
            assert_eq!(frame.len(), PACKET_HEADER + 3);
            let contents = &[64, 1, 2][..];
            assert_eq!(
                Frame::read(&frame),
                Some(Frame::Packet { client, contents })
            );
            assert_eq!(Frame::read(&frame[..PACKET_HEADER - 1]), None);
        }
        assert_eq!(Frame::read(&[NOTE, 5]), Some(Frame::Note(&[5])));
        assert_eq!(Frame::read(&[2, 5]), None);
        assert_eq!(Frame::read(&[]), None);
    }

    #[test]
    fn both_headers_of_quic_name_their_server() {
        let number = ServerNumber::new([7, 9]);
        assert_eq!(server_asked(&[0x40, 7, 9, 0]), Some(number));
        assert_eq!(server_asked(&[0xc0, 0, 0, 0, 1, 8, 7, 9]), Some(number));
        assert_eq!(server_asked(&[0xc0, 0, 0, 0, 1, 8, 7]), None);
        assert_eq!(server_asked(&[0x40, 7]), None);
        assert_eq!(server_asked(&[]), None);
    }
}
