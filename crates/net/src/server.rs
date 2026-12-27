//! Delivers the phone page, pairs phones with stations, and forwards the packets of those that
//! cannot reach each other.

mod limits;
mod port;
mod quic;
mod relay;
mod room;
mod rooms;
mod stations;

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, FromRequestParts, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, HeaderName, ORIGIN};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use protocol::invitation::{self, RoomRequest};
use protocol::pairing::{MAX_MESSAGE, PairReply, PairRequest, Refusal, StationReply, VERSION};
use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::{Instant, interval, timeout};
use tower_http::services::ServeDir;
use tower_http::set_header::SetResponseHeaderLayer;
use tracing::{info, warn};

use limits::Limits;
use relay::Relay;
use rooms::Rooms;
use stations::Stations;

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
}

/// Where races are played.
#[derive(Debug)]
pub struct Play {
    /// Already bound, like the listener of the page.
    pub socket: UdpSocket,
    /// Where stations reach it, such as `karts.example:53281`.
    pub public: String,
    /// The track file.
    pub track: String,
}

struct Shared {
    origin: String,
    stations: Stations,
    rooms: Rooms,
    relay: Relay,
    limits: Limits,
}

/// Runs until `stop` ends.
pub async fn serve(
    listener: TcpListener,
    config: Config,
    stop: impl Future<Output = ()> + Send + 'static,
) -> std::io::Result<()> {
    let Play {
        socket,
        public,
        track,
    } = config.play;
    let listening = quic::listen(socket)?;
    let rooms = Rooms::new(&public, track, &listening.certificate)?;
    let relay = Relay::new(&public, &listening.certificate);
    tokio::spawn(relay.clone().forward(listening.strays));
    tokio::spawn(quic::accept(
        listening.endpoint,
        listening.socket,
        rooms.clone(),
        relay.clone(),
    ));
    let app = router(config.origin, config.page, rooms, relay)
        .into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(stop)
        .await
}

fn router(origin: String, page: PathBuf, rooms: Rooms, relay: Relay) -> Router {
    let shared = Arc::new(Shared {
        origin,
        rooms,
        stations: Stations::new(relay.clone()),
        relay,
        limits: Limits::default(),
    });
    let header = |name: HeaderName, value: &'static str| {
        SetResponseHeaderLayer::if_not_present(name, HeaderValue::from_static(value))
    };
    Router::new()
        .route(&format!("/station/{VERSION}"), get(open_station))
        .route("/phone", get(open_phone))
        .route(&format!("/room/{}", invitation::VERSION), get(open_room))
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
    let rooms = shared.rooms.count();
    match serde_json::to_string(&Status { rooms }) {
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

async fn open_room(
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
        let request = timeout(PHONE_PATIENCE, receive_request::<RoomRequest>(&mut socket));
        if let Ok(Some(request)) = request.await {
            finish(&mut socket, &shared.rooms.invite(request, Instant::now())).await;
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
            Ok(Some(request)) => shared.stations.pair(request).await,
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
