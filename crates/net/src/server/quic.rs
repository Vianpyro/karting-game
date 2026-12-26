use std::io;
use std::net::UdpSocket;
use std::sync::Arc;
use std::time::Duration;

use protocol::invitation::EntryRefusal;
use protocol::race::decode;
use protocol::room::{Hello, ServerMessage, StationMessage};
use quinn::crypto::rustls::QuicServerConfig;
use quinn::{
    Connection, Endpoint, EndpointConfig, Incoming, RecvStream, ServerConfig, TokioRuntime,
    TransportConfig, VarInt,
};
use rustls::pki_types::PrivatePkcs8KeyDer;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, timeout};
use tracing::warn;

use super::room::Notice;
use super::rooms::Rooms;
use crate::wire::{self, ALPN, NAME};

/// Enough for full rooms, whose number is limited too.
const MAX_CONNECTIONS: usize = 320;
const HELLO_PATIENCE: Duration = Duration::from_secs(5);
/// A station sends something every second.
const SILENCE: Duration = Duration::from_secs(5);
const SECOND: Duration = Duration::from_secs(1);
/// Per second. A station sends 60.
const DATAGRAMS: u32 = 200;
/// Per second. More than a player who presses every key would send.
const MESSAGES: u32 = 50;

pub(super) fn listen(socket: UdpSocket) -> io::Result<(Endpoint, Vec<u8>)> {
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
    tls.alpn_protocols = vec![ALPN.to_vec()];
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
    let runtime = Arc::new(TokioRuntime);
    let endpoint = Endpoint::new(EndpointConfig::default(), Some(config), socket, runtime)?;
    Ok((endpoint, certificate.to_vec()))
}

pub(super) async fn accept(endpoint: Endpoint, rooms: Rooms) {
    while let Some(incoming) = endpoint.accept().await {
        if !incoming.remote_address_validated() {
            // Whoever forges its address never sees the answer, and costs nothing more.
            let _ = incoming.retry();
        } else if endpoint.open_connections() >= MAX_CONNECTIONS {
            warn!("too many stations");
            incoming.refuse();
        } else {
            tokio::spawn(serve(incoming, rooms.clone()));
        }
    }
}

async fn serve(incoming: Incoming, rooms: Rooms) -> Option<()> {
    let entry = async {
        let connection = incoming.await.ok()?;
        let (sender, mut receiver) = connection.accept_bi().await.ok()?;
        let hello: Hello = wire::receive(&mut receiver).await?;
        Some((connection, sender, receiver, hello))
    };
    let (connection, mut sender, receiver, hello) = timeout(HELLO_PATIENCE, entry).await.ok()??;
    let (messages, mut outgoing) = mpsc::channel(16);
    let room = rooms.redeem(hello.pass, Instant::now());
    let entered = match &room {
        Some(room) => enter(room, hello, &connection, messages).await,
        None => Err(EntryRefusal::UnknownRoom),
    };
    let (room, station) = match (room, entered) {
        (Some(room), Ok(station)) => (room, station),
        (_, Err(reason)) => {
            wire::send(&mut sender, &ServerMessage::Refused(reason)).await?;
            sender.finish().ok()?;
            let _ = timeout(HELLO_PATIENCE, sender.stopped()).await;
            return None;
        }
        (None, Ok(_)) => return None,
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
    connection.close(VarInt::from_u32(0), &[]);
    room.send(Notice::Lost(from)).await.ok()
}

async fn enter(
    room: &mpsc::Sender<Notice>,
    hello: Hello,
    connection: &Connection,
    messages: mpsc::Sender<ServerMessage>,
) -> Result<session::StationId, EntryRefusal> {
    let (reply, answer) = oneshot::channel();
    let enter = Notice::Enter {
        key: hello.key,
        connection: connection.clone(),
        messages,
        reply,
    };
    let sent = room.send(enter).await;
    sent.map_err(|_| EntryRefusal::UnknownRoom)?;
    answer.await.map_err(|_| EntryRefusal::UnknownRoom)?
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

struct Rate {
    most: u32,
    since: Instant,
    count: u32,
}

impl Rate {
    fn new(most: u32) -> Self {
        Self {
            most,
            since: Instant::now(),
            count: 0,
        }
    }

    fn admit(&mut self, now: Instant) -> bool {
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
    fn a_rate_starts_again_each_second() {
        let mut rate = Rate::new(2);
        let now = rate.since;
        assert_eq!([(); 3].map(|()| rate.admit(now)), [true, true, false]);
        assert!(!rate.admit(now + SECOND / 2));
        assert!(rate.admit(now + SECOND));
    }
}
