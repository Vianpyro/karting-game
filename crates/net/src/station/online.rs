//! A room of the server, as this station sees it. A thread keeps the connection, and opens it
//! again when it is lost.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::future::select_ok;
use futures_util::{SinkExt, StreamExt};
use protocol::invitation::{EntryRefusal, RoomCode, RoomReply, RoomRequest, Ticket, VERSION};
use protocol::pairing::{Pass, StationKey};
use protocol::race::{Inputs, State, decode, encode};
use protocol::room::{Hello, RoomView, ServerMessage, StationMessage};
use quinn::crypto::rustls::QuicClientConfig;
use quinn::{ClientConfig, Connection, Endpoint, TransportConfig, VarInt};
use sim::{Governance, GridSize, Items, Player};
use tokio::sync::{mpsc, watch};
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::{self, Message};
use tracing::{debug, info};
use track::CupId;

use super::{StationError, web_socket};
use crate::wire::{self, ALPN, NAME};

pub(super) const PATIENCE: Duration = Duration::from_secs(5);
const KEEP_ALIVE: Duration = Duration::from_secs(1);
const RETRY: Duration = Duration::from_secs(1);

pub(super) type Failure = Box<dyn std::error::Error + Send + Sync>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    /// Also after the connection was lost.
    Connecting,
    Open {
        code: RoomCode,
        room: RoomView,
    },
    /// For good.
    Refused(EntryRefusal),
}

/// Leaves the room when dropped.
#[derive(Debug)]
pub struct Online {
    shared: Arc<Shared>,
    players: watch::Sender<Vec<Player>>,
    wishes: mpsc::Sender<StationMessage>,
    inputs: watch::Sender<Option<Inputs>>,
}

#[derive(Debug)]
struct Shared {
    state: Mutex<Received>,
}

/// What went through the connection since it was opened, and how fast.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Traffic {
    /// There and back.
    pub ping: Duration,
    pub packets_sent: u64,
    /// Of those sent.
    pub packets_lost: u64,
    pub bytes_sent: u64,
    pub bytes_received: u64,
    pub states_received: u64,
}

#[derive(Debug)]
struct Received {
    link: Link,
    connection: Option<Connection>,
    /// The newest one not yet read.
    state: Option<State>,
}

/// What the game asks the thread.
struct Asked {
    players: watch::Receiver<Vec<Player>>,
    wishes: mpsc::Receiver<StationMessage>,
    inputs: watch::Receiver<Option<Inputs>>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Received> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, link: Link) {
        self.lock().link = link;
    }
}

impl Online {
    /// `server` is its public address. Returns at once, and connects in the background.
    pub fn open(server: &str, entry: RoomRequest) -> Result<Self, StationError> {
        let server = super::address(server)?;
        let mut key = [0; 16];
        getrandom::fill(&mut key).map_err(|_| StationError::Random)?;
        let key = StationKey::new(key);
        let shared = Arc::new(Shared {
            state: Mutex::new(Received {
                link: Link::Connecting,
                connection: None,
                state: None,
            }),
        });
        let (players, players_asked) = watch::channel(Vec::new());
        let (wishes, wishes_asked) = mpsc::channel(8);
        let (inputs, inputs_asked) = watch::channel(None);
        let asked = Asked {
            players: players_asked,
            wishes: wishes_asked,
            inputs: inputs_asked,
        };
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let theirs = shared.clone();
        std::thread::Builder::new()
            .name("room".into())
            .spawn(move || runtime.block_on(stay(&server, entry, key, &theirs, asked)))?;
        Ok(Self {
            shared,
            players,
            wishes,
            inputs,
        })
    }

    pub fn link(&self) -> Link {
        self.shared.lock().link.clone()
    }

    /// None while there is no connection.
    pub fn traffic(&self) -> Option<Traffic> {
        let connection = self.shared.lock().connection.clone()?;
        let stats = connection.stats();
        Some(Traffic {
            ping: stats.path.rtt,
            packets_sent: stats.path.sent_packets,
            packets_lost: stats.path.lost_packets,
            bytes_sent: stats.udp_tx.bytes,
            bytes_received: stats.udp_rx.bytes,
            states_received: stats.frame_rx.datagram,
        })
    }

    /// The newest state, once.
    pub fn take_state(&self) -> Option<State> {
        self.shared.lock().state.take()
    }

    /// What each player of this station drives and says. The server is told again after a cut.
    pub fn bring(&self, players: Vec<Player>) {
        self.players.send_if_modified(|told| {
            let changed = *told != players;
            *told = players;
            changed
        });
    }

    /// Without effect unless this station decides without a vote.
    pub fn start(&self, cup: CupId) {
        let _ = self.wishes.try_send(StationMessage::Start(cup));
    }

    /// Goes out of the race, and stays in the room.
    pub fn leave_race(&self) {
        let _ = self.wishes.try_send(StationMessage::Leave);
    }

    /// Without effect unless this station is the host.
    pub fn deal(&self, items: Items) {
        let _ = self.wishes.try_send(StationMessage::Items(items));
    }

    pub fn govern(&self, governance: Governance) {
        let _ = self.wishes.try_send(StationMessage::Govern(governance));
    }

    /// Without effect for a guest when the host decides.
    pub fn resize(&self, grid: GridSize) {
        let _ = self.wishes.try_send(StationMessage::Grid(grid));
    }

    /// Without effect unless this station decides without a vote.
    pub fn race_on(&self, cup: CupId) {
        let _ = self.wishes.try_send(StationMessage::Cup(cup));
    }

    /// Without effect unless this station decides without a vote.
    pub fn back_to_lobby(&self) {
        let _ = self.wishes.try_send(StationMessage::BackToLobby);
    }

    pub fn drive(&self, inputs: Inputs) {
        self.inputs.send_replace(Some(inputs));
    }
}

async fn stay(
    server: &str,
    mut entry: RoomRequest,
    key: StationKey,
    shared: &Shared,
    mut asked: Asked,
) {
    loop {
        match visit(server, &mut entry, key, shared, &mut asked).await {
            Ok(End::Left) => return,
            Ok(End::Refused(reason)) => return shared.set(Link::Refused(reason)),
            Err(e) => debug!("the room is out of reach: {e}"),
        }
        shared.set(Link::Connecting);
        sleep(RETRY).await;
        // The game may have left in the meantime.
        if asked.players.has_changed().is_err() {
            return;
        }
    }
}

enum End {
    Left,
    Refused(EntryRefusal),
}

/// One connection, from the ticket to the loss.
async fn visit(
    server: &str,
    entry: &mut RoomRequest,
    key: StationKey,
    shared: &Shared,
    asked: &mut Asked,
) -> Result<End, Failure> {
    let ticket = match timeout(PATIENCE, ask(server, *entry)).await?? {
        RoomReply::Ticket(ticket) => ticket,
        RoomReply::Refused { reason } => return Ok(End::Refused(reason)),
    };
    // The same room is found again after a cut, even by the station that created it.
    *entry = RoomRequest::Join { code: ticket.code };
    let (_endpoint, connection) = timeout(
        PATIENCE,
        connect(&ticket.address, &ticket.certificate, ticket.pass, ALPN),
    )
    .await??;
    shared.lock().connection = Some(connection.clone());
    let result = play(&connection, &ticket, key, shared, asked).await;
    shared.lock().connection = None;
    let reason: &[u8] = if matches!(result, Ok(End::Left)) {
        wire::LEFT
    } else {
        &[]
    };
    connection.close(VarInt::from_u32(0), reason);
    if matches!(result, Ok(End::Left)) {
        _endpoint.wait_idle().await;
    }
    result
}

async fn ask(server: &str, entry: RoomRequest) -> Result<RoomReply, Failure> {
    let socket = web_socket(server, &format!("/room/{VERSION}")).await;
    let mut socket = match socket {
        Err(tungstenite::Error::Http(answer)) if answer.status() == 404 => {
            return Ok(RoomReply::Refused {
                reason: EntryRefusal::Version,
            });
        }
        socket => socket?,
    };
    let request = serde_json::to_string(&entry)?;
    socket.send(Message::text(request)).await?;
    while let Some(message) = socket.next().await {
        if let Message::Text(text) = message? {
            return Ok(serde_json::from_str(&text)?);
        }
    }
    Err("the server gave no ticket".into())
}

/// `certificate` is the only one accepted there. `pass` tells which of the servers of this address
/// gave the ticket.
pub(super) async fn connect(
    address: &str,
    certificate: &[u8],
    pass: Pass,
    protocol: &[u8],
) -> Result<(Endpoint, Connection), Failure> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(certificate.to_vec().into())?;
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![protocol.to_vec()];
    let mut transport = TransportConfig::default();
    transport
        .keep_alive_interval(Some(KEEP_ALIVE))
        .max_idle_timeout(PATIENCE.try_into().ok());
    let mut config = ClientConfig::new(Arc::new(QuicClientConfig::try_from(tls)?));
    config.transport_config(Arc::new(transport));
    let server = pass.server();
    config.initial_dst_cid_provider(Arc::new(move || wire::connection_id(server)));

    // Together, since one that stays silent would use up the patience for all.
    let attempts: Vec<_> = tokio::net::lookup_host(address)
        .await?
        .map(|address| Box::pin(connect_to(address, config.clone())))
        .collect();
    if attempts.is_empty() {
        return Err("the address of the server has no host".into());
    }
    Ok(select_ok(attempts).await?.0)
}

async fn connect_to(
    address: SocketAddr,
    config: ClientConfig,
) -> Result<(Endpoint, Connection), Failure> {
    let any: SocketAddr = match address {
        SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let endpoint = Endpoint::client(any)?;
    let connection = endpoint.connect_with(config, address, NAME)?.await?;
    Ok((endpoint, connection))
}

async fn play(
    connection: &Connection,
    ticket: &Ticket,
    key: StationKey,
    shared: &Shared,
    asked: &mut Asked,
) -> Result<End, Failure> {
    let lost = "the connection was lost";
    let (mut sender, mut receiver) = connection.open_bi().await?;
    let hello = Hello {
        pass: ticket.pass,
        key,
    };
    wire::send(&mut sender, &hello).await.ok_or(lost)?;
    info!("connected to the room");
    asked.players.mark_changed();
    let Asked {
        players,
        wishes,
        inputs,
    } = asked;
    let listen = async {
        while let Some(message) = wire::receive(&mut receiver).await {
            match message {
                ServerMessage::Room(room) => {
                    let code = ticket.code;
                    shared.set(Link::Open { code, room });
                }
                ServerMessage::Refused(reason) => return Ok(End::Refused(reason)),
            }
        }
        Err(lost.into())
    };
    let watch = async {
        loop {
            let datagram = connection.read_datagram().await?;
            if let Ok(state) = decode(&datagram) {
                keep_newest(&mut shared.lock().state, state);
            }
        }
    };
    let speak = async {
        loop {
            let wish = tokio::select! {
                changed = players.changed() => match changed {
                    Ok(()) => {
                        players.mark_changed();
                        None
                    }
                    Err(_) => return Ok(End::Left),
                },
                wish = wishes.recv() => match wish {
                    Some(wish) => Some(wish),
                    None => return Ok(End::Left),
                },
            };
            // A start counts on the players that were told before it.
            let told = match players.has_changed() {
                Ok(true) => Some(StationMessage::Players(players.borrow_and_update().clone())),
                Ok(false) => None,
                Err(_) => return Ok(End::Left),
            };
            for message in told.into_iter().chain(wish) {
                wire::send(&mut sender, &message).await.ok_or(lost)?;
            }
        }
    };
    let drive = async {
        while inputs.changed().await.is_ok() {
            let datagram = inputs.borrow_and_update().as_ref().map(encode);
            if let Some(datagram) = datagram {
                connection.send_datagram(datagram.into())?;
            }
        }
        Ok(End::Left)
    };
    tokio::select! {
        end = listen => end,
        end = watch => end,
        end = speak => end,
        end = drive => end,
    }
}

fn keep_newest(kept: &mut Option<State>, state: State) {
    let newer = |old: &State| old.race != state.race || state.snapshot.tick() > old.snapshot.tick();
    if kept.as_ref().is_none_or(newer) {
        *kept = Some(state);
    }
}

#[cfg(test)]
mod tests {
    use protocol::race::RaceId;
    use sim::{GridSize, Race, Tick, Tuning};
    use track::Track;

    use super::*;

    #[test]
    fn the_newest_state_of_the_newest_race_is_kept() {
        let track = Track::parse(include_str!("../../../../tracks/house.toml")).unwrap();
        let grid = GridSize::new(1).unwrap();
        let start = Race::new(
            Arc::new(track),
            grid,
            Tuning::default(),
            sim::Items::PutAway,
        );
        let state = |race, ticks| {
            let mut run = start.clone();
            for _ in 0..ticks {
                run.step(|_| Default::default());
            }
            State {
                race: RaceId(race),
                awaited: Tick::new(ticks),
                snapshot: run.snapshot(),
                inputs: Vec::new(),
            }
        };
        let mut kept = None;
        for (arrived, expected) in [
            (state(1, 4), state(1, 4)),
            (state(1, 3), state(1, 4)),
            (state(1, 5), state(1, 5)),
            (state(2, 1), state(2, 1)),
        ] {
            keep_newest(&mut kept, arrived);
            assert_eq!(kept, Some(expected));
        }
        let same = State {
            awaited: Tick::new(9),
            ..state(2, 1)
        };
        keep_newest(&mut kept, same);
        assert_eq!(kept, Some(state(2, 1)));
    }
}
