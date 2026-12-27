//! The phones of one station. The game reads their newest input, and a thread does the rest.

pub mod online;
mod peers;
mod relay;
mod signalling;

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use input::{Button, DriveInput};
use protocol::pairing::{Menu, PhoneKey, Seat, Standings};
use protocol::phone::{DrivePacket, PhoneInput};
use thiserror::Error;
use tokio::net::TcpStream;
use tokio::sync::{Notify, mpsc, watch};
use tokio_tungstenite::tungstenite::{self, protocol::WebSocketConfig};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

/// Where phones can reach a station.
#[derive(Clone, Debug)]
pub struct Reach {
    /// Asked again for each phone, as the network may change.
    pub addresses: fn() -> Vec<IpAddr>,
    /// The first that is free is used. The firewall must let phones in.
    pub ports: RangeInclusive<u16>,
    /// How long a phone may take to connect.
    pub patience: Duration,
}

impl Default for Reach {
    fn default() -> Self {
        Self {
            addresses: local_addresses,
            ports: 53282..=53285,
            patience: Duration::from_secs(15),
        }
    }
}

pub const MAX_PHONES: usize = 10;
/// Room for an offer of a phone, once written inside another message.
const MAX_NOTICE: usize = 32_768;

/// A phone sends 60 packets per second. After this long without one, it no longer drives.
const SILENCE: Duration = Duration::from_millis(500);

#[derive(Debug, Error)]
pub enum StationError {
    #[error("the address of the server must start with https:// or http://")]
    Address,
    #[error("this computer gives no random number")]
    Random,
    #[error("the thread of the network did not start: {0}")]
    Thread(#[from] std::io::Error),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invitation {
    /// The server cannot be reached for now.
    Unavailable,
    /// The address to show in a QR code.
    Open(String),
}

/// Ends its thread and its connections when dropped.
#[derive(Debug)]
pub struct Phones {
    shared: Arc<Shared>,
}

#[derive(Debug)]
struct Shared {
    state: Mutex<State>,
    /// A seat, the standings or the menu have changed, or the station closes.
    changed: Notify,
}

#[derive(Debug)]
struct State {
    invitation: Invitation,
    /// Only those whose channels are open.
    phones: BTreeMap<PhoneKey, Phone>,
    standings: Arc<Standings>,
    start: Start,
    closing: bool,
}

/// Whether the phones may start a race.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Refused,
    Allowed,
    /// By a phone, and the game does not know yet.
    Asked,
}

impl Start {
    fn menu(self) -> Menu {
        match self {
            Self::Refused => Menu::Closed,
            Self::Allowed | Self::Asked => Menu::Open,
        }
    }
}

#[derive(Debug)]
struct Phone {
    input: PhoneInput,
    heard: Instant,
    seat: Seat,
    road: Road,
}

/// How the input of a phone comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Road {
    Direct,
    /// Through the server, which takes longer.
    Relayed,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn receive(&self, key: PhoneKey, packet: DrivePacket, road: Road, now: Instant) {
        if let Some(phone) = self.lock().phones.get_mut(&key) {
            phone.input.receive(packet);
            phone.heard = now;
            phone.road = road;
        }
    }

    fn ask_start(&self) {
        let mut state = self.lock();
        if state.start == Start::Allowed {
            state.start = Start::Asked;
        }
    }
}

impl Phones {
    /// `server` is its public address. Returns at once, and connects in the background.
    pub fn open(server: &str) -> Result<Self, StationError> {
        Self::open_on(server, Reach::default())
    }

    pub fn open_on(server: &str, reach: Reach) -> Result<Self, StationError> {
        let server = address(server)?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                invitation: Invitation::Unavailable,
                phones: BTreeMap::new(),
                standings: Arc::default(),
                start: Start::Refused,
                closing: false,
            }),
            changed: Notify::new(),
        });
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let theirs = shared.clone();
        std::thread::Builder::new()
            .name("phones".into())
            .spawn(move || {
                runtime.block_on(async {
                    let (offers, incoming) = mpsc::channel(MAX_PHONES);
                    let (received, datagrams) = mpsc::channel(256);
                    let (tickets, given) = watch::channel(None);
                    let (opened, relay) = watch::channel(None);
                    let roads = peers::Roads::new(reach, relay, received.clone());
                    tokio::select! {
                        () = signalling::run(&server, &theirs, offers, tickets) => {}
                        () = relay::run(given, opened, received) => {}
                        () = peers::run(&theirs, incoming, datagrams, roads) => {}
                    }
                });
            })?;
        Ok(Self { shared })
    }

    pub fn invitation(&self) -> Invitation {
        self.shared.lock().invitation.clone()
    }

    /// The phones connected now, in a stable order.
    pub fn connected(&self) -> Vec<PhoneKey> {
        self.shared.lock().phones.keys().copied().collect()
    }

    /// None when the phone is not there.
    pub fn road(&self, phone: PhoneKey) -> Option<Road> {
        self.shared
            .lock()
            .phones
            .get(&phone)
            .map(|phone| phone.road)
    }

    /// The input of the next tick, if the phone is there and not silent.
    pub fn take(&self, phone: PhoneKey) -> Option<DriveInput> {
        let mut state = self.shared.lock();
        let phone = state.phones.get_mut(&phone)?;
        (phone.heard.elapsed() < SILENCE).then(|| phone.input.take())
    }

    /// Whether this phone asks for the standings. A silent one does not.
    pub fn standings(&self, phone: PhoneKey) -> Button {
        let state = self.shared.lock();
        let phone = state.phones.get(&phone);
        let heard = phone.filter(|phone| phone.heard.elapsed() < SILENCE);
        heard.map_or(Button::Up, |phone| phone.input.standings())
    }

    /// Shows a phone its place.
    pub fn seat(&self, phone: PhoneKey, seat: Seat) {
        if let Some(phone) = self.shared.lock().phones.get_mut(&phone)
            && phone.seat != seat
        {
            phone.seat = seat;
            self.shared.changed.notify_one();
        }
    }

    /// Shows the race to every phone, those that come later included.
    pub fn tell(&self, standings: Standings) {
        let mut state = self.shared.lock();
        if *state.standings != standings {
            state.standings = Arc::new(standings);
            self.shared.changed.notify_one();
        }
    }

    /// Tells every phone whether it may start a race. What was asked of a menu is lost with it.
    pub fn show(&self, menu: Menu) {
        let mut state = self.shared.lock();
        if state.start.menu() != menu {
            state.start = match menu {
                Menu::Closed => Start::Refused,
                Menu::Open => Start::Allowed,
            };
            self.shared.changed.notify_one();
        }
    }

    /// Whether a phone asked for a race since the last call.
    pub fn take_start(&self) -> bool {
        let start = &mut self.shared.lock().start;
        let is_asked = *start == Start::Asked;
        if is_asked {
            *start = Start::Allowed;
        }
        is_asked
    }
}

impl Drop for Phones {
    fn drop(&mut self) {
        self.shared.lock().closing = true;
        self.shared.changed.notify_one();
    }
}

fn address(server: &str) -> Result<String, StationError> {
    let server = server.trim_end_matches('/');
    if server.starts_with("https://") || server.starts_with("http://") {
        Ok(server.into())
    } else {
        Err(StationError::Address)
    }
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

async fn web_socket(server: &str, path: &str) -> Result<Socket, tungstenite::Error> {
    // Fails only if one is already installed.
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    // https becomes wss, and http becomes ws.
    let address = format!("{}{path}", server.replacen("http", "ws", 1));
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_NOTICE))
        .max_frame_size(Some(MAX_NOTICE));
    let connect = tokio_tungstenite::connect_async_with_config(address, Some(config), true);
    Ok(connect.await?.0)
}

/// Where a phone of the same network can reach this computer.
fn local_addresses() -> Vec<IpAddr> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    interfaces
        .into_iter()
        .filter(|i| i.is_oper_up() && !i.is_loopback())
        .map(|i| i.ip())
        .filter(|ip| matches!(ip, IpAddr::V4(ip) if ip.is_private()))
        .collect()
}
