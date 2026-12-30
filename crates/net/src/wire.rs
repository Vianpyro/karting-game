//! Messages on a reliable QUIC stream: their length in four bytes, then their content.

use protocol::pairing::ServerNumber;
use protocol::race::{decode, encode};
use protocol::room::MAX_MESSAGE;
use quinn::{ConnectionId, RecvStream, SendStream};
use serde::Serialize;
use serde::de::DeserializeOwned;

/// Names the protocol of the rooms during the handshake.
pub(crate) const ALPN: &[u8] = b"karting";
/// The same for the packets of the phones.
pub(crate) const RELAY_ALPN: &[u8] = b"karting-relay";
/// The only name on the certificate of the server.
pub(crate) const NAME: &str = "karting";

/// Every connection has identifiers of this size, so that who reads a packet knows where it ends.
pub(crate) const ID_LENGTH: usize = 8;

/// An identifier that no one can guess, but whose server anyone can read.
pub(crate) fn connection_id(server: ServerNumber) -> ConnectionId {
    let mut id = [0; ID_LENGTH];
    // Without randomness, the handshake that follows fails anyway.
    let _ = getrandom::fill(&mut id);
    server.mark(&mut id);
    ConnectionId::new(&id)
}

/// The reason a station gives when it leaves a room on purpose, as opposed to a connection that
/// is lost.
pub(crate) const LEFT: &[u8] = b"left";

pub(crate) async fn send(stream: &mut SendStream, message: &impl Serialize) -> Option<()> {
    let content = encode(message);
    let length = u32::try_from(content.len()).ok()?;
    stream.write_all(&length.to_le_bytes()).await.ok()?;
    stream.write_all(&content).await.ok()
}

/// None at the end of the stream, or when the other side does not keep to the protocol.
pub(crate) async fn receive<T: DeserializeOwned>(stream: &mut RecvStream) -> Option<T> {
    let mut length = [0; 4];
    stream.read_exact(&mut length).await.ok()?;
    let mut content = vec![0; size(length)?];
    stream.read_exact(&mut content).await.ok()?;
    decode(&content).ok()
}

/// None when the message is larger than any that makes sense.
fn size(length: [u8; 4]) -> Option<usize> {
    let length = usize::try_from(u32::from_le_bytes(length)).ok()?;
    (length <= MAX_MESSAGE).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_huge_message_is_refused_before_it_is_read() {
        let most = MAX_MESSAGE as u32;
        assert_eq!(size(most.to_le_bytes()), Some(MAX_MESSAGE));
        assert_eq!(size((most + 1).to_le_bytes()), None);
        assert_eq!(size([255; 4]), None);
        assert_eq!(size([3, 0, 0, 0]), Some(3));
    }
}
