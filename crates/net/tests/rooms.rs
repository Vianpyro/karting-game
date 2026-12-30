//! Stations in a room of a real server, over the loopback interface.
#![allow(clippy::panic, clippy::unwrap_used)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::time::{Duration, Instant};

use input::{DriveInput, Pedal};
use net::station::StationError;
use net::station::online::{Link, Online};
use net::testing::{ORIGIN, connect, play_socket, serve_for, start_server, until};
use prediction::Prediction;
use protocol::invitation::{EntryRefusal, RoomCode, RoomRequest, VERSION};
use protocol::room::{RaceView, RoomView, StageView, Wait};
use sim::{Governance, GridSize, Player, Race, Stance, TICKS_PER_SECOND, Tuning};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UdpSocket};
use tokio::time::sleep;
use track::{Catalog, Drafts, Track};

const GO: DriveInput = DriveInput {
    steer: input::Steer::STRAIGHT,
    pedal: Pedal::Accelerate,
    drift: input::Button::Up,
    item: None,
    driving: input::DrivingMode::Automatic,
};

async fn room(online: &Online, what: &str, wanted: impl Fn(&RoomView) -> bool) -> RoomView {
    let open = until(what, || match online.link() {
        Link::Open { room, .. } if wanted(&room) => Some(room),
        _ => None,
    });
    open.await
}

async fn host(server: &str, players: u8) -> (Online, RoomCode) {
    let online = Online::open(server, RoomRequest::Create).unwrap();
    online.bring(vec![Player::default(); players.into()]);
    room(&online, "the room", |room| {
        room.crews().eq([usize::from(players)])
    })
    .await;
    match online.link() {
        Link::Open { code, .. } => (online, code),
        _ => panic!("the room is open"),
    }
}

fn join(server: &str, code: RoomCode, players: u8) -> Online {
    let online = Online::open(server, RoomRequest::Join { code }).unwrap();
    online.bring(vec![Player::default(); players.into()]);
    online
}

/// The host decides, and starts where the room is.
fn start(host: &Online) {
    let Link::Open { room, .. } = host.link() else {
        panic!("the room is open");
    };
    host.govern(Governance::Host);
    host.start(room.cup);
}

fn race_of(room: &RoomView) -> Option<&RaceView> {
    match &room.stage {
        StageView::Race(race) => Some(race),
        StageView::Lobby => None,
    }
}

fn prediction(room: &RoomView) -> Prediction {
    let view = race_of(room).unwrap();
    let track = Arc::new(Track::parse(&view.track).unwrap());
    let first = usize::from(view.first);
    let race = Race::new(track, view.grid.clone(), Tuning::default(), view.items);
    Prediction::new(view.id, race, first..first + usize::from(view.karts))
}

/// Drives straight on for a while, 60 times per second.
async fn drive(stations: &mut [(&Online, Prediction)], seconds: f32) {
    let mut clock = tokio::time::interval(Duration::from_secs(1) / 60);
    for _ in 0..(seconds * 60.0) as u32 {
        clock.tick().await;
        for (online, prediction) in &mut *stations {
            if let Some(state) = online.take_state() {
                prediction.receive(&state).unwrap();
            }
            for _ in 0..2 {
                prediction.drive(&[Some(GO); 10]);
            }
            if let Some(inputs) = prediction.outgoing() {
                online.drive(inputs);
            }
        }
    }
}

fn distances(prediction: &Prediction) -> Vec<f32> {
    let track = prediction.race().track();
    let places = prediction.race().entrants().places();
    let from = |kart: usize| track.grid()[places[kart]].position;
    let karts = prediction.race().karts().map(|(_, kart)| *kart);
    let moved = karts.enumerate();
    moved
        .map(|(i, kart)| kart.body().position.distance(from(i)))
        .collect()
}

#[tokio::test]
async fn a_television_and_two_computers_race_together() {
    let server = start_server().await;
    let (tv, code) = host(&server, 3).await;
    let first = join(&server, code, 1);
    room(&first, "the first computer", |r| r.crews().eq([3, 1])).await;
    let second = join(&server, code, 2);
    let lobby = room(&second, "the second computer", |r| r.crews().eq([3, 1, 2])).await;
    assert_eq!((lobby.you, lobby.host), (2, 0));

    start(&first);
    sleep(Duration::from_millis(200)).await;
    assert!(race_of(&room(&first, "the room", |_| true).await).is_none());
    start(&tv);
    let mut stations = Vec::new();
    for (online, karts) in [(&tv, 0..3), (&first, 3..4), (&second, 4..6)] {
        let room = room(online, "the race", |r| race_of(r).is_some()).await;
        let prediction = prediction(&room);
        assert_eq!(prediction.karts(), karts);
        stations.push((online, prediction));
    }
    drive(&mut stations, 4.5).await;
    for (_, prediction) in &stations {
        let moved = distances(prediction);
        assert!(moved.iter().all(|m| *m > 3.0), "{moved:?}");
    }
    let traffic = first.traffic().unwrap();
    let ping = traffic.ping.as_millis();
    assert!(ping < 1000 && traffic.states_received > 60, "{traffic:?}");
    assert!(traffic.packets_sent > 60 && traffic.bytes_received > traffic.states_received);

    tv.back_to_lobby();
    room(&second, "the lobby", |r| race_of(r).is_none()).await;
    drop(tv);
    let left = room(&first, "the television to leave", |r| r.crews().eq([1, 2])).await;
    assert_eq!((left.you, left.host), (0, 0));
}

// The server lets a bot drive for a player whom it does not hear, so their kart moves anyway.
#[tokio::test]
async fn the_server_hears_the_players_at_the_pace_of_the_race() {
    let server = start_server().await;
    let (online, _) = host(&server, 1).await;
    let began = Instant::now();
    start(&online);
    let race = room(&online, "the race", |r| race_of(r).is_some()).await;
    drive(&mut [(&online, prediction(&race))], 1.0).await;
    let state = until("a state", || online.take_state()).await;
    let most = began.elapsed().as_secs_f32() * TICKS_PER_SECOND as f32 + 1.0;
    let tick = state.snapshot.tick().count();
    assert!(tick as f32 <= most, "tick {tick} instead of {most}");
    assert_eq!(state.inputs[0], Some(GO).into());
}

/// The first byte that the server sent through the relay.
static ANSWER: AtomicU8 = AtomicU8::new(0);

/// Carries datagrams between one station and the server, until it is cut.
async fn relay(front: UdpSocket, to: SocketAddr, open: Arc<AtomicBool>) {
    let back = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut station = None;
    let (mut up, mut down) = ([0; 2048], [0; 2048]);
    loop {
        tokio::select! {
            Ok((length, from)) = front.recv_from(&mut up) => {
                station = Some(from);
                if open.load(Ordering::Relaxed) {
                    back.send_to(&up[..length], to).await.unwrap();
                }
            }
            Ok((length, _)) = back.recv_from(&mut down) => {
                let _ = ANSWER.compare_exchange(0, down[0], Ordering::Relaxed, Ordering::Relaxed);
                if let Some(station) = station && open.load(Ordering::Relaxed) {
                    front.send_to(&down[..length], station).await.unwrap();
                }
            }
        }
    }
}

#[tokio::test]
async fn a_station_finds_its_karts_again_after_a_cut() {
    let (play, address) = play_socket();
    let front = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let public = front.local_addr().unwrap();
    let open = Arc::new(AtomicBool::new(true));
    tokio::spawn(relay(front, address, open.clone()));
    let (server, _stop) = serve_for("127.0.0.1:0".parse().unwrap(), play, public);
    let (online, _) = host(&server, 1).await;
    let retry = ANSWER.load(Ordering::Relaxed) >> 4;
    assert_eq!(retry, 0b1111, "an address is checked before anything else");
    online.bring(vec![Player::default(); 2]);
    room(&online, "the second player", |r| r.crews().eq([2])).await;
    start(&online);
    let before = room(&online, "the race", |r| race_of(r).is_some()).await;

    open.store(false, Ordering::Relaxed);
    let lost = async {
        while online.link() != Link::Connecting {
            sleep(Duration::from_millis(50)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(8), lost)
        .await
        .unwrap();
    assert_eq!(online.traffic(), None);
    open.store(true, Ordering::Relaxed);
    let back = async {
        loop {
            if let Link::Open { room, .. } = online.link()
                && room.stations == before.stations
            {
                return;
            }
            sleep(Duration::from_millis(50)).await;
        }
    };
    // The server counts no player until the station has told how many it has.
    tokio::time::timeout(Duration::from_secs(15), back)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_race_is_drawn_and_starts_by_itself_once_everyone_is_ready() {
    let server = start_server().await;
    let catalog = Catalog::of_the_game(Drafts::Left).unwrap();
    let cup = catalog.cups().nth(1).unwrap();
    let (first, code) = host(&server, 1).await;
    let second = join(&server, code, 1);
    room(&second, "both players", |room| room.crews().eq([1, 1])).await;
    let says = |stance| {
        vec![Player {
            stance,
            ..Player::default()
        }]
    };
    let vote = Stance::Voted(cup.id.clone());
    second.bring(says(vote.clone()));
    let hurried = |room: &RoomView| room.wait == Wait::Hurrying(30);
    let seen = room(&first, "the vote", hurried).await;
    assert_eq!(players_of(&seen), [says(Stance::Preparing), says(vote)]);
    first.bring(says(Stance::Ready));
    for seconds in [3, 2, 1] {
        let vote = Some(1);
        let drawn = Wait::Drawing { seconds, vote };
        let seen = room(&first, "the draw", |room| room.wait == drawn).await;
        assert_eq!(seen.cup, cup.id);
    }
    let started = room(&second, "the race", |room| race_of(room).is_some()).await;
    assert_eq!(
        players_of(&started),
        [says(Stance::Preparing), says(Stance::Preparing)]
    );
    assert_eq!(race_of(&started).unwrap().track, cup.first().source);

    first.leave_race();
    let left = |room: &RoomView| race_of(room).is_some_and(|race| race.karts == 0);
    room(&first, "the way out", left).await;
    let still = room(&second, "the race", |room| race_of(room).is_some()).await;
    assert_eq!(race_of(&still).unwrap().karts, 1);
    second.leave_race();
    room(&first, "the lobby", |room| race_of(room).is_none()).await;
}

#[tokio::test]
async fn everyone_chooses_the_size_of_the_grid_unless_the_host_decides() {
    let server = start_server().await;
    let (first, code) = host(&server, 1).await;
    let second = join(&server, code, 1);
    room(&second, "both players", |room| room.crews().eq([1, 1])).await;
    second.resize(GridSize::new(6).unwrap());
    room(&first, "a grid of anyone", |room| room.grid.get() == 6).await;
    first.resize(GridSize::FULL);
    first.govern(Governance::Host);
    let led = |room: &RoomView| room.grid == GridSize::FULL && room.governance == Governance::Host;
    room(&second, "the host to decide", led).await;
    second.resize(GridSize::new(3).unwrap());
    first.resize(GridSize::new(4).unwrap());
    let seen = room(&second, "another grid", |room| room.grid != GridSize::FULL).await;
    assert_eq!(seen.grid.get(), 4);
    first.deal(sim::Items::PutAway);
    let is_away = |room: &RoomView| room.items == sim::Items::PutAway;
    room(&second, "a race without items", is_away).await;
}

#[tokio::test]
async fn an_eleventh_station_is_refused() {
    let server = start_server().await;
    let (tv, code) = host(&server, 1).await;
    let others: Vec<_> = (0..9).map(|_| join(&server, code, 0)).collect();
    room(&tv, "nine others", |r| r.stations.len() == 10).await;
    let late = join(&server, code, 1);
    until("the refusal", || {
        (late.link() == Link::Refused(EntryRefusal::RoomFull)).then_some(())
    })
    .await;
    drop(others);
    room(&tv, "them to leave", |r| r.crews().eq([1])).await;
}

#[tokio::test]
async fn a_wrong_code_or_an_old_server_is_final() {
    let server = start_server().await;
    let lost = join(&server, RoomCode::new([1; 5]), 1);
    until("the refusal", || {
        (lost.link() == Link::Refused(EntryRefusal::UnknownRoom)).then_some(())
    })
    .await;

    let (old, _listener) = answered_by("404 Not Found").await;
    until("the refusal", || {
        (old.link() == Link::Refused(EntryRefusal::Version)).then_some(())
    })
    .await;
    let nowhere = Online::open("karts.example", RoomRequest::Create);
    assert!(matches!(nowhere, Err(StationError::Address)));
}

/// A station whose first request gets this HTTP status. The listener still takes the next ones.
async fn answered_by(status: &str) -> (Online, tokio::net::TcpListener) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let server = format!("http://{}", listener.local_addr().unwrap());
    let online = Online::open(&server, RoomRequest::Create).unwrap();
    let (mut socket, _) = listener.accept().await.unwrap();
    let _ = socket.read(&mut [0; 1024]).await.unwrap();
    let answer = format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\n\r\n");
    socket.write_all(answer.as_bytes()).await.unwrap();
    (online, listener)
}

#[tokio::test]
async fn a_server_that_restarts_is_asked_again() {
    let (online, listener) = answered_by("502 Bad Gateway").await;
    let again = tokio::time::timeout(Duration::from_secs(5), listener.accept()).await;
    assert!(again.is_ok());
    assert_eq!(online.link(), Link::Connecting);
}

#[tokio::test]
async fn a_page_cannot_ask_for_a_room() {
    let server = start_server().await;
    let answer = connect(&server, &format!("/room/{VERSION}"), &[("origin", ORIGIN)]).await;
    assert_eq!(answer.err(), Some(403));
}

#[tokio::test]
async fn a_flood_does_not_disturb_a_race() {
    let (socket, play) = play_socket();
    let (server, _stop) = serve_for("127.0.0.1:0".parse().unwrap(), socket, play);
    let (online, _) = host(&server, 1).await;
    start(&online);
    let start = room(&online, "the race", |r| race_of(r).is_some()).await;
    // About 10 Mbit/s of nonsense.
    let flood = tokio::spawn(async move {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut clock = tokio::time::interval(Duration::from_millis(1));
        let mut seed = 0_u32;
        loop {
            seed = seed.wrapping_add(1);
            clock.tick().await;
            let bytes: Vec<_> = (0..1200_u32)
                .map(|i| (seed.wrapping_mul(2_654_435_761) ^ i.wrapping_mul(40_503)) as u8)
                .collect();
            let _ = socket.send_to(&bytes, play).await;
        }
    });
    let mut stations = [(&online, prediction(&start))];
    drive(&mut stations, 5.0).await;
    flood.abort();
    let moved = distances(&stations[0].1);
    assert!(moved[0] > 10.0, "{moved:?}");
    assert!(matches!(online.link(), Link::Open { .. }));
}

/// None when the server does not say.
async fn open_rooms(server: &str, headers: &str) -> Option<u64> {
    let address = server.strip_prefix("http://").unwrap();
    let mut socket = TcpStream::connect(address).await.unwrap();
    let request =
        format!("GET /status HTTP/1.1\r\nhost: {address}\r\nconnection: close\r\n{headers}\r\n");
    socket.write_all(request.as_bytes()).await.unwrap();
    let mut answer = String::new();
    socket.read_to_string(&mut answer).await.unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let status: serde_json::Value = match head.split(' ').nth(1) {
        Some("200") => serde_json::from_str(body).unwrap(),
        Some("404") => return None,
        _ => panic!("the server answers otherwise"),
    };
    status["rooms"].as_u64()
}

#[tokio::test]
async fn only_its_own_machine_learns_how_many_rooms_are_open() {
    let server = start_server().await;
    assert_eq!(open_rooms(&server, "").await, Some(0));
    let (first, _) = host(&server, 1).await;
    let _second = host(&server, 1).await;
    drop(first);
    let open = open_rooms(&server, "").await;
    assert_eq!(open, Some(2), "a room waits for its players");
    let proxied = open_rooms(&server, "x-real-ip: 192.0.2.1\r\n").await;
    assert_eq!(proxied, None);
}

#[tokio::test]
async fn a_whole_room_races_on_the_cup_of_its_host() {
    let server = start_server().await;
    let catalog = Catalog::of_the_game(Drafts::Left).unwrap();
    let cup = catalog.cups().nth(1).unwrap();
    let online = Online::open(&server, RoomRequest::Create).unwrap();
    // Before the server has answered, as the menu does.
    online.race_on(cup.id.clone());
    online.bring(vec![Player::default()]);
    room(&online, "the cup", |room| room.cup == cup.id).await;
    let Link::Open { code, .. } = online.link() else {
        panic!("the room is open");
    };
    let guest = join(&server, code, 1);
    room(&guest, "the cup", |room| room.cup == cup.id).await;
    room(&online, "the guest", |room| room.crews().eq([1, 1])).await;
    guest.race_on(catalog.first().id.clone());
    start(&online);
    let started = room(&guest, "the race", |r| race_of(r).is_some()).await;
    assert_eq!(race_of(&started).unwrap().track, cup.first().source);
}

fn players_of(view: &RoomView) -> Vec<Vec<Player>> {
    view.stations
        .iter()
        .map(|station| station.players.clone())
        .collect()
}
