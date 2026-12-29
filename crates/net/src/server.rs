//! Delivers the phone page, pairs phones with stations, and forwards the packets of those that
//! cannot reach each other.

mod behind;
mod handover;
mod limits;
mod port;
mod quic;
mod relay;
mod releases;
mod room;
mod rooms;
mod stations;

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use authority::Courses;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, FromRequestParts, Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, HeaderName, ORIGIN};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use protocol::invitation::{self, EntryRefusal, RoomReply, RoomRequest};
use protocol::pairing::{
    MAX_MESSAGE, PairReply, PairRequest, Refusal, ServerNumber, StationReply, VERSION,
};
use protocol::versions::{self, Versions};
use quinn::{Runtime, TokioRuntime};
use semver::Version;
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, interval, timeout};
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;
use tracing::{info, warn};
use track::Catalog;

use behind::Behind;
use handover::Answer;
use limits::Limits;
use relay::Relay;
use releases::Releases;
use rooms::Rooms;
use stations::Stations;

use crate::front::frame::{Announcement, Place};

/// A phone sends its request as soon as it is connected.
const PHONE_PATIENCE: Duration = Duration::from_secs(10);
/// Web proxies close a connection that stays silent for about a minute.
const PING: Duration = Duration::from_secs(20);
const STATION_SILENCE: Duration = Duration::from_secs(50);

#[derive(Debug)]
pub struct Config {
    /// What the address bar of a phone shows, such as `https://karts.example`.
    pub origin: String,
    /// The built phone page.
    pub page: PathBuf,
    pub play: Play,
    /// Of this program, when it has a number.
    pub version: Option<Version>,
    /// The page that leads to the newest release.
    pub releases: String,
}

/// Where races are played.
#[derive(Debug)]
pub struct Play {
    pub access: Access,
    /// Where stations reach it, such as `karts.example:53281`.
    pub public: String,
    pub catalog: Catalog,
}

/// How packets reach the server.
#[derive(Debug)]
pub enum Access {
    /// On a port of its own, already bound like the listener of the page.
    Port(UdpSocket),
    /// Through the front, whose name or address is given with the port for the servers.
    Front(String),
}

struct Shared {
    origin: String,
    stations: Stations,
    rooms: Rooms,
    relay: Relay,
    limits: Limits,
    version: Option<Version>,
    releases: Releases,
    place: watch::Receiver<Place>,
}

/// Runs until `stop` ends.
pub async fn serve(
    listener: TcpListener,
    config: Config,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let Play {
        access,
        public,
        catalog,
    } = config.play;
    let mut number = [0; 2];
    getrandom::fill(&mut number).map_err(std::io::Error::other)?;
    let number = ServerNumber::new(number);
    let (sender, place) = watch::channel(Place::Newest { elders: Vec::new() });
    let (listening, behind) = match access {
        Access::Port(socket) => {
            let socket = TokioRuntime.wrap_udp_socket(socket)?;
            (quic::listen(socket, number)?, None)
        }
        Access::Front(front) => {
            let socket = tokio::net::UdpSocket::bind("0.0.0.0:0").await?;
            let behind = Arc::new(Behind::new(socket, sender));
            (quic::listen(behind.clone(), number)?, Some((behind, front)))
        }
    };
    let courses = Courses::of(&catalog).map_err(std::io::Error::other)?;
    let rooms = Rooms::new(
        &public,
        courses,
        &listening.certificate,
        number,
        place.clone(),
    );
    let relay = Relay::new(&public, &listening.certificate, number);
    tokio::spawn(relay.clone().forward(listening.strays));
    tokio::spawn(quic::accept(
        listening.endpoint,
        listening.socket,
        rooms.clone(),
        relay.clone(),
    ));
    let shared = Arc::new(Shared {
        origin: config.origin,
        rooms,
        stations: Stations::new(relay.clone()),
        relay,
        limits: Limits::default(),
        version: config.version,
        releases: Releases::new(config.releases).map_err(std::io::Error::other)?,
        place,
    });
    if let Some((behind, front)) = behind {
        let door = TcpListener::bind("0.0.0.0:0").await?;
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        let announcement = Announcement {
            number,
            since: since.map_or(0, |since| since.as_millis() as u64),
            web: listener.local_addr()?.port(),
            door: door.local_addr()?.port(),
        };
        let app = handover::door(shared.clone());
        tokio::spawn(async move { axum::serve(door, app).await });
        tokio::spawn(behind.announce(front, announcement));
    }
    let app = router(config.page, shared).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(stop)
        .await
}

fn router(page: PathBuf, shared: Arc<Shared>) -> Router {
    let header = |name: HeaderName, value: &'static str| {
        SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
    };
    Router::new()
        .route(&format!("/station/{VERSION}"), get(open_station))
        .route("/phone", get(open_phone))
        .route("/room/{version}", get(open_room))
        .route(versions::PATH, get(tell_versions))
        .route("/health", get(|| async { "ok" }))
        .route("/status", get(status))
        .fallback_service(ServeDir::new(page))
        .layer(header(CACHE_CONTROL, "no-cache"))
        .layer(header(
            CONTENT_SECURITY_POLICY,
            "default-src 'self'; img-src 'self' data:; \
             object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        ))
        .layer(header(
            HeaderName::from_static("referrer-policy"),
            "no-referrer",
        ))
        .layer(header(
            HeaderName::from_static("x-content-type-options"),
            "nosniff",
        ))
        .with_state(shared)
}

#[derive(Serialize)]
struct Status {
    rooms: usize,
    /// Those that drive through the server.
    phones: usize,
    /// A newer server is there. This one can stop once it has no room and no phone.
    leaving: bool,
}

/// For who deploys the server, on its own machine. The web proxy names the client of each request.
async fn status(
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
) -> Response {
    if !is_own_machine(peer.ip()) || headers.contains_key("x-real-ip") {
        return StatusCode::NOT_FOUND.into_response();
    }
    let status = Status {
        rooms: shared.rooms.count(),
        phones: shared.relay.phones(Instant::now()),
        leaving: matches!(*shared.place.borrow(), Place::Leaving { .. }),
    };
    match serde_json::to_string(&status) {
        Ok(status) => status.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// A socket of IPv6 may give IPv4 addresses in their mapped form.
fn is_own_machine(peer: IpAddr) -> bool {
    peer.to_canonical().is_loopback()
}

/// The address of the client, given by the web proxy, which is the only way in.
struct Client(IpAddr);

impl FromRequestParts<Arc<Shared>> for Client {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        shared: &Arc<Shared>,
    ) -> Result<Self, StatusCode> {
        let forwarded = parts.headers.get("x-real-ip");
        let forwarded = forwarded.and_then(|ip| ip.to_str().ok()?.parse().ok());
        let direct = parts.extensions.get::<ConnectInfo<SocketAddr>>();
        let address = forwarded
            .or(direct.map(|info| info.0.ip()))
            .ok_or(StatusCode::BAD_REQUEST)?;
        if shared.limits.admit(address, Instant::now()) {
            Ok(Self(address))
        } else {
            warn!(%address, "too many connections");
            Err(StatusCode::TOO_MANY_REQUESTS)
        }
    }
}

async fn open_station(
    Client(address): Client,
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    socket: WebSocketUpgrade,
) -> Response {
    // Only a page has an origin, and no page is a station.
    if headers.contains_key(ORIGIN) {
        warn!(%address, "refused a page posing as a station");
        return StatusCode::FORBIDDEN.into_response();
    }
    limited(socket).on_upgrade(async move |socket| run_station(socket, &shared).await)
}

impl Shared {
    /// The servers that end their races.
    fn elders(&self) -> Vec<SocketAddr> {
        match &*self.place.borrow() {
            Place::Newest { elders } => elders.clone(),
            Place::Leaving { .. } => Vec::new(),
        }
    }

    /// The first answer of an elder that `accept` keeps.
    async fn ask_elders<T: DeserializeOwned>(
        &self,
        path: &str,
        request: &impl Serialize,
        accept: impl Fn(&T) -> bool,
    ) -> Option<T> {
        let request = serde_json::to_string(request).ok()?;
        for elder in self.elders() {
            if let Answer::Text(text) = handover::ask(elder, path, request.clone()).await
                && let Ok(reply) = serde_json::from_str(&text)
                && accept(&reply)
            {
                return Some(reply);
            }
        }
        None
    }

    /// A station that was cut finds its race again, even on an elder.
    async fn invite(&self, request: RoomRequest) -> RoomReply {
        let reply = self.rooms.invite(request, Instant::now());
        let unknown = RoomReply::Refused {
            reason: EntryRefusal::UnknownRoom,
        };
        if reply != unknown {
            return reply;
        }
        let path = format!("/room/{}", invitation::VERSION);
        let found = self.ask_elders(&path, &request, |reply| *reply != unknown);
        found.await.unwrap_or(reply)
    }

    async fn pair(&self, request: PairRequest) -> PairReply {
        let unknown = PairReply::Refused {
            reason: Refusal::UnknownStation,
        };
        let reply = self.stations.pair(request.clone()).await;
        if reply != unknown {
            return reply;
        }
        let found = self.ask_elders("/phone", &request, |reply| *reply != unknown);
        found.await.unwrap_or(reply)
    }
}

/// An elder that gave the room away no longer knows it, and only a newer game can follow it here.
fn is_known_to_elder(reply: &serde_json::Value) -> bool {
    let unknown = RoomReply::Refused {
        reason: EntryRefusal::UnknownRoom,
    };
    serde_json::to_value(unknown).is_ok_and(|unknown| *reply != unknown)
}

/// A game too old for this server ends its race on an elder, whose messages are not read here.
async fn open_old_room(mut socket: WebSocket, shared: &Shared, version: u8) {
    let request = timeout(
        PHONE_PATIENCE,
        receive_request::<serde_json::Value>(&mut socket),
    );
    let Ok(Some(request)) = request.await else {
        return;
    };
    let path = format!("/room/{version}");
    let found = shared.ask_elders(&path, &request, is_known_to_elder);
    let refused = RoomReply::Refused {
        reason: EntryRefusal::Version,
    };
    match found.await {
        Some(reply) => finish(&mut socket, &reply).await,
        None => finish(&mut socket, &refused).await,
    }
}

async fn open_room(
    Client(address): Client,
    Path(version): Path<u8>,
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    socket: WebSocketUpgrade,
) -> Response {
    if headers.contains_key(ORIGIN) {
        warn!(%address, "refused a page posing as a station");
        return StatusCode::FORBIDDEN.into_response();
    }
    if version != invitation::VERSION {
        if shared.elders().is_empty() {
            return StatusCode::NOT_FOUND.into_response();
        }
        return limited(socket)
            .on_upgrade(async move |socket| open_old_room(socket, &shared, version).await);
    }
    limited(socket).on_upgrade(async move |mut socket| {
        let request = timeout(PHONE_PATIENCE, receive_request::<RoomRequest>(&mut socket));
        if let Ok(Some(request)) = request.await {
            finish(&mut socket, &shared.invite(request).await).await;
        }
    })
}

/// Sends the only answer of a connection.
async fn finish(socket: &mut WebSocket, reply: &impl Serialize) {
    if let Ok(text) = serde_json::to_string(reply) {
        let _ = socket.send(Message::text(text)).await;
    }
    let _ = socket.send(Message::Close(None)).await;
}

async fn tell_versions(
    Client(address): Client,
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    socket: WebSocketUpgrade,
) -> Response {
    if headers.contains_key(ORIGIN) {
        warn!(%address, "refused a page posing as a station");
        return StatusCode::FORBIDDEN.into_response();
    }
    limited(socket).on_upgrade(async move |mut socket| {
        let versions = Versions {
            server: shared.version.clone(),
            room: invitation::VERSION,
            latest: shared.releases.latest().await,
        };
        finish(&mut socket, &versions).await;
    })
}

async fn open_phone(
    Client(address): Client,
    State(shared): State<Arc<Shared>>,
    headers: HeaderMap,
    socket: WebSocketUpgrade,
) -> Response {
    let origin = headers.get(ORIGIN).and_then(|o| o.to_str().ok());
    if origin != Some(&shared.origin) {
        warn!(%address, "refused a page from elsewhere");
        return StatusCode::FORBIDDEN.into_response();
    }
    limited(socket).on_upgrade(async move |mut socket| {
        let reply = match timeout(PHONE_PATIENCE, receive_request::<PairRequest>(&mut socket)).await
        {
            Ok(Some(request)) => shared.pair(request).await,
            _ => PairReply::Refused {
                reason: Refusal::Malformed,
            },
        };
        finish(&mut socket, &reply).await;
    })
}

fn limited(socket: WebSocketUpgrade) -> WebSocketUpgrade {
    socket
        .max_message_size(MAX_MESSAGE)
        .max_frame_size(MAX_MESSAGE)
}

async fn receive_request<T: DeserializeOwned>(socket: &mut WebSocket) -> Option<T> {
    loop {
        match socket.recv().await?.ok()? {
            Message::Text(text) => return serde_json::from_str(&text).ok(),
            Message::Ping(_) | Message::Pong(_) => {}
            Message::Binary(_) | Message::Close(_) => return None,
        }
    }
}

async fn run_station(mut socket: WebSocket, shared: &Shared) {
    let (sender, mut notices) = mpsc::channel(16);
    let public = shared.relay.address().await;
    let Some(station) = shared.stations.open(sender, public) else {
        warn!("too many stations");
        return;
    };
    info!(stations = shared.stations.count(), "a station opened");
    let mut ping = interval(PING);
    let mut heard = Instant::now();
    loop {
        let sent = tokio::select! {
            notice = notices.recv() => {
                let Some(text) = notice.and_then(|n| serde_json::to_string(&n).ok()) else {
                    break;
                };
                socket.send(Message::text(text)).await
            }
            _ = ping.tick() => {
                if heard.elapsed() > STATION_SILENCE {
                    break;
                }
                socket.send(Message::Ping(Default::default())).await
            }
            message = socket.recv() => {
                heard = Instant::now();
                match message {
                    Some(Ok(Message::Text(text))) => {
                        let Ok(StationReply { exchange, reply }) = serde_json::from_str(&text) else {
                            break;
                        };
                        station.answer(exchange, reply);
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                    _ => break,
                }
                Ok(())
            }
        };
        if sent.is_err() {
            break;
        }
    }
    drop(station);
    info!(stations = shared.stations.count(), "a station closed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_that_left_an_elder_is_not_found_there() {
        let refused = |reason| serde_json::to_value(RoomReply::Refused { reason }).unwrap();
        assert!(!is_known_to_elder(&refused(EntryRefusal::UnknownRoom)));
        assert!(is_known_to_elder(&refused(EntryRefusal::Busy)));
        assert!(is_known_to_elder(&"of another version".into()));
    }

    #[test]
    fn its_own_machine_is_known_by_every_loopback_address() {
        let own = |address: &str| is_own_machine(address.parse().unwrap());
        assert!(
            ["127.0.0.1", "::1", "::ffff:127.0.0.1"]
                .into_iter()
                .all(own)
        );
        assert!(
            !["192.0.2.1", "2001:db8::1", "::ffff:192.0.2.1"]
                .into_iter()
                .any(own)
        );
    }
}
