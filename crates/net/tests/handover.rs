//! A new server replaces another behind the front, over the loopback interface.
#![allow(clippy::panic, clippy::unwrap_used)]

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use input::Pedal;
use net::station::online::{Link, Online};
use net::testing::{FakeFront, FakePhone, connect, open_far_station, open_station, until};
use protocol::invitation::{EntryRefusal, RoomCode, RoomReply, RoomRequest, VERSION};
use protocol::pairing::PhoneKey;
use protocol::room::{RoomView, StageView};
use sim::{Governance, GridSize, Player, Stance};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;

const KEY: PhoneKey = PhoneKey::new([7; 16]);

/// None when nobody answers.
async fn get(server: &str, path: &str) -> Option<String> {
    let address = server.strip_prefix("http://").unwrap();
    let mut socket = TcpStream::connect(address).await.ok()?;
    let request = format!("GET {path} HTTP/1.1\r\nhost: {address}\r\nconnection: close\r\n\r\n");
    socket.write_all(request.as_bytes()).await.ok()?;
    let mut answer = String::new();
    socket.read_to_string(&mut answer).await.ok()?;
    Some(answer.split_once("\r\n\r\n")?.1.into())
}

async fn status(server: &str) -> serde_json::Value {
    serde_json::from_str(&get(server, "/status").await.unwrap()).unwrap()
}

/// Waits until the server itself says so.
async fn told(server: &str, what: &str, wanted: impl Fn(&serde_json::Value) -> bool) {
    for _ in 0..100 {
        if wanted(&status(server).await) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("waited too long for {what}");
}

/// The first server, once the front gives it the visitors.
async fn first(front: &FakeFront) -> String {
    let server = front.add();
    while get(&front.server, "/health").await.as_deref() != Some("ok") {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    server
}

async fn replace(front: &FakeFront, old: &str) -> String {
    let new = front.add();
    told(old, "the old server to leave", |s| s["leaving"] == true).await;
    // The new one learns of the old one with its next announcement.
    tokio::time::sleep(Duration::from_millis(1_500)).await;
    new
}

async fn room(online: &Online, what: &str, wanted: impl Fn(&RoomView) -> bool) -> RoomView {
    let open = until(what, || match online.link() {
        Link::Open { room, .. } if wanted(&room) => Some(room),
        _ => None,
    });
    open.await
}

fn enter(server: &str, entry: RoomRequest, players: u8) -> Online {
    let online = Online::open(server, entry).unwrap();
    online.bring(vec![Player::default(); players.into()]);
    online
}

fn code(online: &Online) -> RoomCode {
    match online.link() {
        Link::Open { code, .. } => code,
        link => panic!("the room is open, not {link:?}"),
    }
}

/// Until then, what a station asks may go to the server that the room has left.
async fn cut(station: &Online) {
    let lost = || (station.link() == Link::Connecting).then_some(());
    until("the station to lose the old server", lost).await;
}

/// The host decides, and starts where the room is, once back in it.
async fn start(host: &Online) {
    let lobby = room(host, "the host in the lobby", |r| !is_race(r)).await;
    host.govern(Governance::Host);
    host.start(lobby.cup);
}

fn is_race(room: &RoomView) -> bool {
    matches!(room.stage, StageView::Race(_))
}

#[tokio::test]
async fn a_waiting_room_moves_with_its_code_and_its_host() {
    let front = FakeFront::open();
    let old = first(&front).await;
    let host = enter(&front.server, RoomRequest::Create, 1);
    room(&host, "the room", |r| r.crews().eq([1])).await;
    let join = RoomRequest::Join { code: code(&host) };
    let friend = enter(&front.server, join, 2);
    host.resize(GridSize::new(4).unwrap());
    host.govern(Governance::Host);
    let kept = |r: &RoomView| r.grid.get() == 4 && r.governance == Governance::Host;
    room(&friend, "the grid", kept).await;

    let moved = async { tokio::join!(cut(&host), cut(&friend)) };
    let (new, _) = tokio::join!(replace(&front, &old), moved);
    told(&old, "the room to leave", |s| s["rooms"] == 0).await;
    assert_eq!(status(&new).await["rooms"], 1);
    let view = room(&friend, "both", |r| r.crews().eq([1, 2])).await;
    assert_eq!((view.host, view.you), (0, 1));
    assert!(kept(&view));
    assert_eq!(
        RoomRequest::Join {
            code: code(&friend)
        },
        join
    );
    start(&host).await;
    room(&friend, "the race", is_race).await;
    let late = enter(&front.server, join, 1);
    room(&late, "the new server", |r| r.stations.len() == 3).await;
}

#[tokio::test]
async fn a_race_ends_where_it_started() {
    let front = FakeFront::open();
    let old = first(&front).await;
    let host = enter(&front.server, RoomRequest::Create, 1);
    room(&host, "the room", |r| r.crews().eq([1])).await;
    start(&host).await;
    room(&host, "the race", is_race).await;
    let join = RoomRequest::Join { code: code(&host) };

    let new = replace(&front, &old).await;
    let other = enter(&front.server, RoomRequest::Create, 1);
    room(&other, "another room", |r| r.crews().eq([1])).await;
    assert_eq!(status(&new).await["rooms"], 1, "it is on the new server");
    let late = enter(&front.server, join, 1);
    let seen = room(&late, "the race of the old server", is_race).await;
    assert_eq!(seen.stations.len(), 2);
    host.take_state();
    until("the race to go on", || host.take_state()).await;
    assert_eq!(status(&old).await["rooms"], 1);

    host.back_to_lobby();
    tokio::join!(cut(&host), cut(&late));
    told(&old, "the room to leave", |s| s["rooms"] == 0).await;
    room(&late, "the lobby", |r| !is_race(r) && r.crews().eq([1, 1])).await;
    start(&host).await;
    room(&late, "the next race", is_race).await;
    assert_eq!(status(&new).await["rooms"], 2);
}

#[tokio::test]
async fn a_room_that_moves_starts_its_race_on_the_new_server() {
    let front = FakeFront::open();
    let old = first(&front).await;
    let host = enter(&front.server, RoomRequest::Create, 1);
    room(&host, "the room", |r| r.crews().eq([1])).await;
    let new = replace(&front, &old).await;
    host.bring(vec![Player {
        stance: Stance::Ready,
        ..Player::default()
    }]);
    room(&host, "the race", is_race).await;
    assert_eq!(status(&old).await["rooms"], 0);
    assert_eq!(status(&new).await["rooms"], 1);
}

#[tokio::test]
async fn a_phone_finds_the_station_that_an_old_server_knows() {
    let front = FakeFront::open();
    let old = first(&front).await;
    let (near, near_token) = open_station(&front.server).await;
    let (far, far_token) = open_far_station(&front.server).await;
    replace(&front, &old).await;
    for (phones, token) in [(&near, near_token), (&far, far_token)] {
        let mut phone = FakePhone::join(&front.server, token, KEY).await;
        phone.open().await;
        phone.send(1, 0);
        phone.run(Duration::from_millis(100)).await;
        assert_eq!(phones.take(KEY).unwrap().pedal, Pedal::Accelerate);
    }
    told(&old, "the relayed phone", |s| s["phones"] == 1).await;
}

#[tokio::test]
async fn a_game_of_another_version_is_refused_by_all_servers() {
    let front = FakeFront::open();
    let old = first(&front).await;
    let path = format!("/room/{}", VERSION + 1);
    assert_eq!(connect(&front.server, &path, &[]).await.err(), Some(404));
    replace(&front, &old).await;
    let mut socket = connect(&front.server, &path, &[]).await.unwrap();
    socket.send(Message::text("{}")).await.unwrap();
    let Some(Ok(Message::Text(reply))) = socket.next().await else {
        panic!("a game always gets a reply");
    };
    let refused = RoomReply::Refused {
        reason: EntryRefusal::Version,
    };
    assert_eq!(serde_json::from_str::<RoomReply>(&reply).unwrap(), refused);
}
