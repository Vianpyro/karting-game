//! How a server that leaves gives its rooms to the newest one, and helps it with what is still
//! here. Servers speak over WebSockets on a port of their own, the door.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use authority::Room;
use axum::Router;
use axum::extract::State;
use axum::extract::ws::WebSocketUpgrade;
use axum::routing::get;
use futures_util::{SinkExt, StreamExt};
use protocol::invitation::{self, EntryRefusal, RoomCode, RoomReply, RoomRequest};
use protocol::pairing::{PairRequest, StationKey};
use serde::{Deserialize, Serialize};
use sim::{Governance, GridSize, Items};
use tokio::sync::watch;
use tokio::time::{Instant, timeout};
use tokio_tungstenite::tungstenite::{self, Message};
use tracing::warn;
use track::CupId;

use super::{Shared, finish, limited, receive_request};
use crate::front::frame::Place;

/// Of `MovedRoom`. A server that does not know it gets no room.
const VERSION: u8 = 4;
/// Longer than a station may take to answer a phone.
const PATIENCE: Duration = Duration::from_secs(6);
/// A room keeps its race for 15 minutes at most.
const LAST_CALL: Duration = Duration::from_secs(900);

/// What is left of a room between two races.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct MovedRoom {
    pub(super) code: RoomCode,
    pub(super) cup: CupId,
    pub(super) grid: GridSize,
    pub(super) governance: Governance,
    pub(super) items: Items,
    /// In the order of their arrival.
    pub(super) stations: Vec<StationKey>,
}

/// What the other servers ask.
pub(super) fn door(shared: Arc<Shared>) -> Router {
    let room = async |State(shared): State<Arc<Shared>>, socket: WebSocketUpgrade| {
        limited(socket).on_upgrade(async move |mut socket| {
            let reply = match receive_request(&mut socket).await {
                Some(join @ RoomRequest::Join { .. }) => shared.rooms.invite(join, Instant::now()),
                // A game too old for the newest server, which found nobody else.
                _ => RoomReply::Refused {
                    reason: EntryRefusal::Version,
                },
            };
            finish(&mut socket, &reply).await;
        })
    };
    let phone = async |State(shared): State<Arc<Shared>>, socket: WebSocketUpgrade| {
        limited(socket).on_upgrade(async move |mut socket| {
            if let Some(request) = receive_request::<PairRequest>(&mut socket).await {
                finish(&mut socket, &shared.stations.pair(request).await).await;
            }
        })
    };
    let take = async |State(shared): State<Arc<Shared>>, socket: WebSocketUpgrade| {
        limited(socket).on_upgrade(async move |mut socket| {
            if let Some(room) = receive_request::<MovedRoom>(&mut socket).await {
                finish(&mut socket, &shared.rooms.take(&room)).await;
            }
        })
    };
    Router::new()
        .route(&format!("/room/{}", invitation::VERSION), get(room))
        .route("/phone", get(phone))
        .route(&format!("/take/{VERSION}"), get(take))
        .with_state(shared)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Answer {
    Text(String),
    /// The other server does not know the question.
    NotSpoken,
    OutOfReach,
}

/// Asks the server behind this door.
pub(super) async fn ask(door: SocketAddr, path: &str, request: String) -> Answer {
    let asked = async {
        let (mut socket, _) =
            tokio_tungstenite::connect_async(format!("ws://{door}{path}")).await?;
        socket.send(Message::text(request)).await?;
        while let Some(message) = socket.next().await {
            if let Message::Text(text) = message? {
                return Ok(Answer::Text(text.to_string()));
            }
        }
        Ok(Answer::NotSpoken)
    };
    match timeout(PATIENCE, asked).await {
        Ok(Ok(answer)) => answer,
        Ok(Err(tungstenite::Error::Http(answer))) if answer.status() == 404 => Answer::NotSpoken,
        _ => Answer::OutOfReach,
    }
}

/// Moves one room once another server is the newest.
#[derive(Debug)]
pub(super) struct Departure {
    code: RoomCode,
    place: watch::Receiver<Place>,
    since: Option<Instant>,
}

impl Departure {
    pub(super) fn new(code: RoomCode, place: watch::Receiver<Place>) -> Self {
        Self {
            code,
            place,
            since: None,
        }
    }

    pub(super) fn is_near(&self) -> bool {
        matches!(*self.place.borrow(), Place::Leaving { .. })
    }

    /// Whether the room is over here. Its stations then find it again on the newest server.
    pub(super) async fn has_left(&mut self, room: &Room) -> bool {
        let Place::Leaving { newest } = *self.place.borrow() else {
            self.since = None;
            return false;
        };
        let is_late = self.since.get_or_insert_with(Instant::now).elapsed() >= LAST_CALL;
        if !room.is_in_lobby() && !is_late {
            return false;
        }
        let terms = room.terms();
        let moved = MovedRoom {
            code: self.code,
            cup: terms.cup,
            grid: terms.grid,
            governance: terms.governance,
            items: terms.items,
            stations: room.stations().collect(),
        };
        let Ok(moved) = serde_json::to_string(&moved) else {
            return is_late;
        };
        match ask(newest, &format!("/take/{VERSION}"), moved).await {
            Answer::Text(taken) => taken == "true" || is_late,
            Answer::NotSpoken => {
                warn!("the newest server does not take the rooms of this one");
                true
            }
            Answer::OutOfReach => is_late,
        }
    }
}

#[cfg(test)]
mod tests {
    use authority::{Courses, Lots};
    use track::{Catalog, Drafts};

    use super::*;

    #[tokio::test]
    async fn a_server_that_does_not_know_the_question_is_not_one_in_trouble() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let door = listener.local_addr().unwrap();
        let trouble = get(async || axum::http::StatusCode::BAD_GATEWAY);
        let app = Router::new().route("/trouble", trouble);
        tokio::spawn(async { axum::serve(listener, app).await });
        let ask = async |path| ask(door, path, String::new()).await;
        assert_eq!(ask("/unknown").await, Answer::NotSpoken);
        assert_eq!(ask("/trouble").await, Answer::OutOfReach);
    }

    #[tokio::test(start_paused = true)]
    async fn a_room_closes_after_the_last_call_even_when_nobody_takes_it() {
        let (closed, _) = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| Ok((l.local_addr()?, l)))
            .unwrap();
        let (sender, place) = watch::channel(Place::Newest { elders: vec![] });
        let mut departure = Departure::new(RoomCode::new([1; 5]), place);
        let courses = Courses::of(&Catalog::of_the_game(Drafts::Left).unwrap()).unwrap();
        let room = Room::new(&courses, Lots::new(1));
        assert!(!departure.is_near() && !departure.has_left(&room).await);
        sender.send_replace(Place::Leaving { newest: closed });
        assert!(departure.is_near() && !departure.has_left(&room).await);
        tokio::time::sleep(LAST_CALL).await;
        assert!(departure.has_left(&room).await);
    }
}
