use std::io;
use std::sync::Arc;
use std::time::Duration;

use protocol::invitation::EntryRefusal;
use protocol::pairing::ServerNumber;
use protocol::race::decode;
use protocol::room::{Hello, ServerMessage, StationMessage};
use quinn::crypto::rustls::{HandshakeData, QuicServerConfig};
use quinn::{
    AsyncUdpSocket, Connection, ConnectionError, ConnectionId, ConnectionIdGenerator, Endpoint,
    EndpointConfig, RecvStream, ServerConfig, TokioRuntime, TransportConfig, VarInt,
};
use rustls::pki_types::PrivatePkcs8KeyDer;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, timeout};
use tracing::warn;

use super::port::{Port, Stray};
use super::relay::Relay;
use super::room::Notice;
use super::rooms::Rooms;
use crate::wire::{self, ALPN, NAME, RELAY_ALPN};

/// Enough for full rooms and for the relay, whose stations are limited too.
const MAX_CONNECTIONS: usize = 384;
pub(super) const HELLO_PATIENCE: Duration = Duration::from_secs(5);
/// A station sends something every second.
const SILENCE: Duration = Duration::from_secs(5);
const SECOND: Duration = Duration::from_secs(1);
/// Per second. A station sends 60.
const DATAGRAMS: u32 = 200;
/// Per second. More than a player who presses every key would send.
const MESSAGES: u32 = 50;

/// Packets of WebRTC that wait to be forwarded.
const STRAYS: usize = 1_024;

pub(super) struct Listening {
    pub(super) endpoint: Endpoint,
    pub(super) certificate: Vec<u8>,
    pub(super) socket: Arc<dyn AsyncUdpSocket>,
    /// What came from the phones.
    pub(super) strays: mpsc::Receiver<Stray>,
}

/// Puts the number of the server in the identifier of each connection, for the front.
struct Identifiers(ServerNumber);

impl ConnectionIdGenerator for Identifiers {
    fn generate_cid(&mut self) -> ConnectionId {
        wire::connection_id(self.0)
    }

    fn cid_len(&self) -> usize {
        wire::ID_LENGTH
    }

    fn cid_lifetime(&self) -> Option<Duration> {
        None
    }
}

pub(super) fn listen(
    socket: Arc<dyn AsyncUdpSocket>,
    number: ServerNumber,
) -> io::Result<Listening> {
    let made = rcgen::generate_simple_self_signed([NAME.to_owned()]).map_err(io::Error::other)?;
    let certificate = made.cert.der().clone();
    let key = PrivatePkcs8KeyDer::from(made.signing_key.serialize_der());
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut tls = rustls::ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .and_then(|b| {
            b.with_no_client_auth()
                .with_single_cert(vec![certificate.clone()], key.into())
        })
        .map_err(io::Error::other)?;
    tls.alpn_protocols = vec![ALPN.to_vec(), RELAY_ALPN.to_vec()];
    let crypto = QuicServerConfig::try_from(tls).map_err(io::Error::other)?;
    let mut transport = TransportConfig::default();
    transport
        .max_idle_timeout(SILENCE.try_into().ok())
        .max_concurrent_bidi_streams(VarInt::from_u32(1))
        .max_concurrent_uni_streams(VarInt::from_u32(0))
        // States are only worth sending while they are fresh.
        .datagram_send_buffer_size(8_192)
        .datagram_receive_buffer_size(Some(32_768));
    let mut config = ServerConfig::with_crypto(Arc::new(crypto));
    config.transport_config(Arc::new(transport));
    let mut settings = EndpointConfig::default();
    // The bit that tells its packets from those of WebRTC has to stay.
    settings.grease_quic_bit(false);
    settings.cid_generator(move || Box::new(Identifiers(number)));
    let (sender, strays) = mpsc::channel(STRAYS);
    let port = Arc::new(Port::new(socket.clone(), sender));
    let endpoint =
        Endpoint::new_with_abstract_socket(settings, Some(config), port, Arc::new(TokioRuntime))?;
    Ok(Listening {
        endpoint,
        certificate: certificate.to_vec(),
        socket,
        strays,
    })
}

pub(super) async fn accept(
    endpoint: Endpoint,
    socket: Arc<dyn AsyncUdpSocket>,
    rooms: Rooms,
    relay: Relay,
) {
    while let Some(incoming) = endpoint.accept().await {
        if !incoming.remote_address_validated() {
            // Whoever forges its address never sees the answer, and costs nothing more.
            let _ = incoming.retry();
        } else if endpoint.open_connections() >= MAX_CONNECTIONS {
            warn!("too many stations");
            incoming.refuse();
        } else {
            let (socket, rooms, relay) = (socket.clone(), rooms.clone(), relay.clone());
            tokio::spawn(async move {
                let connection = timeout(HELLO_PATIENCE, incoming).await.ok()?.ok()?;
                let data = connection.handshake_data()?.downcast::<HandshakeData>();
                if data.ok()?.protocol.as_deref() == Some(RELAY_ALPN) {
                    relay.serve(connection, &*socket).await
                } else {
                    serve(connection, rooms).await
                }
            });
        }
    }
}

async fn serve(connection: Connection, rooms: Rooms) -> Option<()> {
    let entry = async {
        let (sender, mut receiver) = connection.accept_bi().await.ok()?;
        let hello: Hello = wire::receive(&mut receiver).await?;
        Some((sender, receiver, hello))
    };
    let (mut sender, receiver, hello) = timeout(HELLO_PATIENCE, entry).await.ok()??;
    let (messages, mut outgoing) = mpsc::channel(16);
    // Its room may just have moved to another server. Without an answer, the station asks for a
    // new ticket, and is then told whether the room still exists.
    let room = rooms.redeem(hello.pass, Instant::now())?;
    let station = match enter(&room, hello, &connection, messages).await? {
        Ok(station) => station,
        Err(reason) => {
            wire::send(&mut sender, &ServerMessage::Refused(reason)).await?;
            sender.finish().ok()?;
            let _ = timeout(HELLO_PATIENCE, sender.stopped()).await;
            return None;
        }
    };
    let from = connection.stable_id();
    tokio::select! {
        _ = async {
            while let Some(message) = outgoing.recv().await {
                wire::send(&mut sender, &message).await?;
            }
            Some(())
        } => {}
        _ = listen_to(receiver, &room, station) => {}
        _ = take_datagrams(&connection, &room, station) => {}
    }
    let left = connection.close_reason().is_some_and(|reason| {
        matches!(reason, ConnectionError::ApplicationClosed(close) if close.reason == wire::LEFT)
    });
    connection.close(VarInt::from_u32(0), &[]);
    let notice = if left {
        Notice::Left(from)
    } else {
        Notice::Lost(from)
    };
    room.send(notice).await.ok()
}

/// None when the room ends meanwhile.
async fn enter(
    room: &mpsc::Sender<Notice>,
    hello: Hello,
    connection: &Connection,
    messages: mpsc::Sender<ServerMessage>,
) -> Option<Result<session::StationId, EntryRefusal>> {
    let (reply, answer) = oneshot::channel();
    let enter = Notice::Enter {
        key: hello.key,
        connection: connection.clone(),
        messages,
        reply,
    };
    room.send(enter).await.ok()?;
    answer.await.ok()
}

async fn listen_to(
    mut stream: RecvStream,
    room: &mpsc::Sender<Notice>,
    station: session::StationId,
) -> Option<()> {
    let mut rate = Rate::new(MESSAGES);
    loop {
        let message: StationMessage = wire::receive(&mut stream).await?;
        if !rate.admit(Instant::now()) {
            warn!("a station sent too many messages");
            return None;
        }
        room.send(Notice::Message { station, message }).await.ok()?;
    }
}

async fn take_datagrams(
    connection: &Connection,
    room: &mpsc::Sender<Notice>,
    station: session::StationId,
) -> Option<()> {
    let mut rate = Rate::new(DATAGRAMS);
    loop {
        let datagram = connection.read_datagram().await.ok()?;
        if !rate.admit(Instant::now()) {
            continue;
        }
        if let Ok(inputs) = decode(&datagram) {
            // A full queue means a late server, and the next datagram repeats these inputs.
            let _ = room.try_send(Notice::Inputs { station, inputs });
        }
    }
}

#[derive(Debug)]
pub(super) struct Rate {
    most: u32,
    since: Instant,
    count: u32,
}

impl Rate {
    pub(super) fn new(most: u32) -> Self {
        Self {
            most,
            since: Instant::now(),
            count: 0,
        }
    }

    pub(super) fn admit(&mut self, now: Instant) -> bool {
        if now.duration_since(self.since) >= SECOND {
            (self.since, self.count) = (now, 0);
        }
        self.count += 1;
        self.count <= self.most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_connection_keeps_an_identifier_that_names_its_server() {
        let number = ServerNumber::new([7, 9]);
        let mut identifiers = Identifiers(number);
        let id = identifiers.generate_cid();
        assert_eq!(id.len(), identifiers.cid_len());
        assert_eq!(ServerNumber::read(&id), Some(number));
        assert_ne!(id, identifiers.generate_cid());
        assert_eq!(identifiers.cid_lifetime(), None);
    }

    #[test]
    fn a_rate_starts_again_each_second() {
        let mut rate = Rate::new(2);
        let now = rate.since;
        assert_eq!([(); 3].map(|()| rate.admit(now)), [true, true, false]);
        assert!(!rate.admit(now + SECOND / 2));
        assert!(rate.admit(now + SECOND));
    }
}
