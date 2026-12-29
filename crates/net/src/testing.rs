//! A server, a station and phones in one process, over real sockets of the loopback interface.

#![allow(clippy::panic, clippy::unwrap_used)]

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use input::{Acceleration, Button, Pedal, Steer, Throw};
use protocol::pairing::{
    Ask, Menu, PairReply, PairRequest, PhoneKey, Refusal, Seat, Standings, Token,
};
use protocol::phone::{DrivePacket, Sequence};
use semver::Version;
use str0m::change::SdpAnswer;
use str0m::channel::{ChannelConfig, ChannelId, Reliability};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::oneshot;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::{self, Message};
use track::{Catalog, Drafts};

use crate::front::Front;
use crate::server::{Access, Config, Play, serve};
use crate::station::{Invitation, Phones, Reach};

pub const ORIGIN: &str = "https://karts.example";
pub const SERVER_VERSION: Version = Version::new(4, 5, 6);

pub async fn start_server() -> String {
    let (server, stop) = serve_on("127.0.0.1:0".parse().unwrap());
    // It then runs until the test ends.
    std::mem::forget(stop);
    server
}

/// A server with its own runtime, like the real program. It stops when the sender is dropped.
pub fn serve_on(address: SocketAddr) -> (String, oneshot::Sender<()>) {
    let (play, public) = play_socket();
    serve_for(address, play, public)
}

/// A socket of the loopback interface and its address. It stays bound, so no other test takes it.
pub fn play_socket() -> (std::net::UdpSocket, SocketAddr) {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let address = socket.local_addr().unwrap();
    (socket, address)
}

/// Races are played on `play`, and stations are told `public`.
pub fn serve_for(
    address: SocketAddr,
    play: std::net::UdpSocket,
    public: SocketAddr,
) -> (String, oneshot::Sender<()>) {
    serve_with(address, Access::Port(play), public)
}

pub fn serve_with(
    address: SocketAddr,
    access: Access,
    public: SocketAddr,
) -> (String, oneshot::Sender<()>) {
    let listener = std::net::TcpListener::bind(address).unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let config = Config {
        origin: ORIGIN.into(),
        page: concat!(env!("CARGO_MANIFEST_DIR"), "/tests/page").into(),
        play: Play {
            access,
            public: public.to_string(),
            catalog: Catalog::of_the_game(Drafts::Left).unwrap(),
        },
        version: Some(SERVER_VERSION),
        // Nobody is there, and no test may ask GitHub.
        releases: "http://127.0.0.1:9".into(),
    };
    let (stop, stopped) = oneshot::channel::<()>();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    std::thread::spawn(move || {
        runtime.block_on(async {
            let listener = TcpListener::from_std(listener).unwrap();
            let stopped = async { drop(stopped.await) };
            serve(listener, config, stopped).await.unwrap();
        });
    });
    (format!("http://{address}"), stop)
}

/// The front of several servers, on its own thread.
pub struct FakeFront {
    /// What a game is given.
    pub server: String,
    play: SocketAddr,
    servers: SocketAddr,
    _stop: oneshot::Sender<()>,
}

impl FakeFront {
    pub fn open() -> Self {
        let web = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        web.set_nonblocking(true).unwrap();
        let server = format!("http://{}", web.local_addr().unwrap());
        let (play_socket, play) = play_socket();
        let (servers_socket, servers) = self::play_socket();
        let (stop, stopped) = oneshot::channel::<()>();
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let udp = |socket: std::net::UdpSocket| {
                    socket.set_nonblocking(true).unwrap();
                    UdpSocket::from_std(socket).unwrap()
                };
                let front = Front {
                    web: TcpListener::from_std(web).unwrap(),
                    play: udp(play_socket),
                    servers: udp(servers_socket),
                };
                front.run(async { drop(stopped.await) }).await;
            });
        });
        Self {
            server,
            play,
            servers,
            _stop: stop,
        }
    }

    /// Starts a server behind it. It is the newest once `is_leaving` is true for the others.
    /// The address is its own, without the front.
    pub fn add(&self) -> String {
        let access = Access::Front(self.servers.to_string());
        let (server, stop) = serve_with("127.0.0.1:0".parse().unwrap(), access, self.play);
        std::mem::forget(stop);
        server
    }
}

pub fn loopback() -> Vec<IpAddr> {
    vec![Ipv4Addr::LOCALHOST.into()]
}

/// Any free port, since tests run side by side.
pub fn reach(addresses: fn() -> Vec<IpAddr>) -> Reach {
    Reach {
        addresses,
        ports: 0..=0,
        patience: Duration::from_secs(1),
    }
}

pub async fn until<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    for _ in 0..500 {
        if let Some(value) = ready() {
            return value;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("waited too long for {what}");
}

pub async fn open_station(server: &str) -> (Phones, Token) {
    let phones = Phones::open_on(server, reach(loopback)).unwrap();
    let token = invitation(&phones, server).await;
    (phones, token)
}

/// Its phones have only the relay, which is open when this returns.
pub async fn open_far_station(server: &str) -> (Phones, Token) {
    let phones = Phones::open_on(server, reach(Vec::new)).unwrap();
    let token = invitation(&phones, server).await;
    let request = PairRequest {
        token,
        phone: PhoneKey::new([0; 16]),
        offer: String::new(),
    };
    let text = serde_json::to_string(&request).unwrap();
    let closed = PairReply::Refused {
        reason: Refusal::Unreachable,
    };
    while ask(server, text.clone()).await == closed {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (phones, token)
}

pub async fn invitation(phones: &Phones, server: &str) -> Token {
    let open = until("the invitation", || match phones.invitation() {
        Invitation::Open(address) => Some(address),
        Invitation::Unavailable => None,
    });
    let address = open.await;
    let token = address.strip_prefix(&format!("{server}/#")).unwrap();
    token.parse().unwrap()
}

pub type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub async fn connect(
    server: &str,
    path: &str,
    headers: &[(&'static str, &str)],
) -> Result<Socket, u16> {
    let address = format!("{}{path}", server.replacen("http", "ws", 1));
    let mut request = address.into_client_request().unwrap();
    for (name, value) in headers {
        request.headers_mut().insert(*name, value.parse().unwrap());
    }
    match tokio_tungstenite::connect_async(request).await {
        Ok((socket, _)) => Ok(socket),
        Err(tungstenite::Error::Http(response)) => Err(response.status().as_u16()),
        Err(e) => panic!("{e}"),
    }
}

pub async fn ask(server: &str, text: String) -> PairReply {
    let mut socket = connect(server, "/phone", &[("origin", ORIGIN)])
        .await
        .unwrap();
    socket.send(Message::text(text)).await.unwrap();
    let Some(Ok(Message::Text(reply))) = socket.next().await else {
        panic!("a phone always gets a reply");
    };
    assert!(matches!(socket.next().await, Some(Ok(Message::Close(_)))));
    serde_json::from_str(&reply).unwrap()
}

/// What the page does in a browser.
pub struct FakePhone {
    rtc: Rtc,
    socket: UdpSocket,
    drive: ChannelId,
    told: ChannelId,
    menu: ChannelId,
    pub open: bool,
    pub hellos: usize,
    pub seats: Vec<Seat>,
    pub standings: Vec<Standings>,
    pub menus: Vec<Menu>,
}

/// The message that starts the encryption, sent again after a second without an answer.
fn is_client_hello(datagram: &[u8]) -> bool {
    datagram.first() == Some(&22) && datagram.get(13) == Some(&1)
}

impl FakePhone {
    pub async fn join(server: &str, token: Token, key: PhoneKey) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut rtc = Rtc::new(Instant::now());
        rtc.add_local_candidate(Candidate::host(socket.local_addr().unwrap(), "udp").unwrap());
        let mut change = rtc.sdp_api();
        let drive = change.add_channel_with_config(ChannelConfig {
            label: "drive".into(),
            ordered: false,
            reliability: Reliability::MaxRetransmits { retransmits: 0 },
            ..ChannelConfig::default()
        });
        change.add_channel("seat".into());
        let told = change.add_channel("standings".into());
        let menu = change.add_channel("menu".into());
        let (offer, pending) = change.apply().unwrap();
        // The page hides the addresses of the phone in the same way.
        let offer: String = offer
            .to_sdp_string()
            .split_inclusive('\n')
            .filter(|line| !line.starts_with("a=candidate"))
            .collect();
        let request = PairRequest {
            token,
            phone: key,
            offer,
        };
        let PairReply::Answer { sdp, .. } =
            ask(server, serde_json::to_string(&request).unwrap()).await
        else {
            panic!("the station answers");
        };
        let answer = SdpAnswer::from_sdp_string(&sdp).unwrap();
        rtc.sdp_api().accept_answer(pending, answer).unwrap();
        Self {
            rtc,
            socket,
            drive,
            told,
            menu,
            open: false,
            hellos: 0,
            seats: Vec::new(),
            standings: Vec::new(),
            menus: Vec::new(),
        }
    }

    /// Lets the connection live for a while.
    pub async fn run(&mut self, duration: Duration) {
        let end = Instant::now() + duration;
        let mut buffer = [0; 2000];
        while Instant::now() < end {
            let wake = loop {
                match self.rtc.poll_output().unwrap() {
                    Output::Timeout(at) => break at.min(end),
                    Output::Transmit(datagram) => {
                        self.hellos += usize::from(is_client_hello(&datagram.contents));
                        let to = datagram.destination;
                        self.socket.send_to(&datagram.contents, to).await.unwrap();
                    }
                    Output::Event(Event::ChannelOpen(id, _)) => self.open |= id == self.drive,
                    Output::Event(Event::ChannelData(message)) if message.id == self.told => {
                        let standings = serde_json::from_slice(&message.data).unwrap();
                        self.standings.push(standings);
                    }
                    Output::Event(Event::ChannelData(message)) if message.id == self.menu => {
                        self.menus
                            .push(serde_json::from_slice(&message.data).unwrap());
                    }
                    Output::Event(Event::ChannelData(message)) => {
                        self.seats
                            .push(serde_json::from_slice(&message.data).unwrap());
                    }
                    Output::Event(_) => {}
                }
            };
            let to: SocketAddr = self.socket.local_addr().unwrap();
            let received = self.socket.recv_from(&mut buffer);
            let input = match tokio::time::timeout_at(wake.into(), received).await {
                Ok(received) => {
                    let (size, source) = received.unwrap();
                    let receive = Receive {
                        proto: Protocol::Udp,
                        source,
                        destination: to,
                        contents: buffer[..size].try_into().unwrap(),
                    };
                    Input::Receive(Instant::now(), receive)
                }
                Err(_) => Input::Timeout(Instant::now()),
            };
            self.rtc.handle_input(input).unwrap();
        }
    }

    pub async fn open(&mut self) {
        for _ in 0..100 {
            self.run(Duration::from_millis(50)).await;
            if self.open {
                return;
            }
        }
        panic!("the channel does not open");
    }

    /// The page is closed.
    pub async fn leave(mut self) {
        self.rtc.close().unwrap();
        self.run(Duration::from_millis(100)).await;
    }

    pub fn ask(&mut self, ask: Ask) {
        let mut channel = self.rtc.channel(self.menu).unwrap();
        let text = serde_json::to_vec(&ask).unwrap();
        assert!(channel.write(false, &text).unwrap());
    }

    pub fn send(&mut self, sequence: u16, item_uses: u8) {
        let packet = DrivePacket {
            sequence: Sequence(sequence),
            steer: Steer::new(1.0),
            pedal: Pedal::Accelerate,
            acceleration: Acceleration::Automatic,
            drift: Button::Down,
            item_uses,
            throw: Throw::Backward,
            standings: Button::Down,
        };
        let mut channel = self.rtc.channel(self.drive).unwrap();
        assert!(channel.write(true, &packet.encode()).unwrap());
    }
}
