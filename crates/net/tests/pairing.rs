#![allow(clippy::panic, clippy::unwrap_used)]

use sim::Readiness;
use std::time::{Duration, Instant};

use input::{Button, DriveInput, Pedal, Throw};
use net::station::{Invitation, Phones, Reach, Road};
use net::testing::{
    FakePhone, ORIGIN, ask, connect, invitation, loopback, open_far_station, open_station,
    play_socket, reach, serve_for, serve_on, start_server, until,
};
use protocol::pairing::{
    Ask, Line, Menu, PairReply, PairRequest, PhoneKey, Refusal, Seat, Standings, VERSION,
};

const KEY: PhoneKey = PhoneKey::new([7; 16]);

#[tokio::test]
async fn a_phone_drives_until_it_falls_silent() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    assert!(phones.connected().is_empty());

    let mut phone = FakePhone::join(&server, token, KEY).await;
    phone.open().await;
    until("the phone", || (phones.connected() == [KEY]).then_some(())).await;
    assert_eq!(
        phones.take(KEY),
        Some(DriveInput::default()),
        "nothing sent yet"
    );

    phone.send(1, 0);
    phone.run(Duration::from_millis(100)).await;
    let input = phones.take(KEY).unwrap();
    assert_eq!((input.steer.get(), input.pedal), (1.0, Pedal::Accelerate));
    assert_eq!((input.drift, input.item), (Button::Down, None));
    assert_eq!(phones.standings(KEY), Button::Down);
    phone.send(2, 1);
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(phones.take(KEY).unwrap().item, Some(Throw::Backward));

    phone.run(Duration::from_millis(500)).await;
    assert_eq!(phones.take(KEY), None, "silent for too long");
    assert_eq!(phones.standings(KEY), Button::Up);
    assert_eq!(phones.connected(), [KEY], "but still there");
}

#[tokio::test]
async fn a_phone_that_cannot_reach_the_station_drives_through_the_server() {
    let server = start_server().await;
    let (phones, token) = open_far_station(&server).await;
    let mut phone = FakePhone::join(&server, token, KEY).await;
    phone.open().await;
    phone.send(1, 0);
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(phones.take(KEY).unwrap().pedal, Pedal::Accelerate);
    assert_eq!(phones.road(KEY), Some(Road::Relayed));
    phones.tell(Standings {
        lines: vec![
            Line {
                number: 10,
                color: [255; 3],
                time: Some(u32::MAX),
            };
            10
        ],
    });
    phone.run(Duration::from_millis(200)).await;
    assert_eq!(phone.standings.last().unwrap().lines.len(), 10);
    assert_eq!(phone.seats, [Seat::Waiting]);
}

#[tokio::test]
async fn a_phone_beside_the_station_does_not_go_through_the_server() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    // Long enough for the relay to open.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let mut phone = FakePhone::join(&server, token, KEY).await;
    phone.open().await;
    phone.run(Duration::from_secs(1)).await;
    phone.send(1, 0);
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(phones.road(KEY), Some(Road::Direct));
    assert_eq!(phones.road(PhoneKey::new([1; 16])), None);
}

#[tokio::test]
async fn a_phone_is_shown_each_change_of_its_seat() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    let mut phone = FakePhone::join(&server, token, KEY).await;
    phone.open().await;
    phone.run(Duration::from_millis(100)).await;
    let playing = Seat::Playing {
        number: 3,
        color: [200, 100, 50],
        readiness: Some(Readiness::Ready),
    };
    phones.seat(KEY, playing);
    phones.seat(KEY, playing);
    phone.run(Duration::from_millis(100)).await;
    phones.seat(KEY, Seat::Waiting);
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(phone.seats, [Seat::Waiting, playing, Seat::Waiting]);
}

#[tokio::test]
async fn a_phone_is_told_each_change_of_the_standings() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    let line = |number, time| Line {
        number,
        color: [200, 100, 50],
        time,
    };
    let racing = Standings {
        lines: vec![line(2, None), line(1, None)],
    };
    let finished = Standings {
        lines: vec![line(1, Some(8_345)), line(2, None)],
    };
    phones.tell(racing.clone());
    let mut phone = FakePhone::join(&server, token, KEY).await;
    phone.open().await;
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(
        phone.standings.last(),
        Some(&racing),
        "it came during the race"
    );
    phones.tell(racing.clone());
    phone.run(Duration::from_millis(100)).await;
    phones.tell(finished.clone());
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(phone.standings, [racing, finished]);
    assert_eq!(phone.seats, [Seat::Waiting]);
}

#[tokio::test]
async fn a_phone_asks_what_the_menu_allows() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    let mut phone = FakePhone::join(&server, token, KEY).await;
    phone.open().await;
    phone.run(Duration::from_millis(100)).await;
    phone.ask(Ask::Press);
    phone.run(Duration::from_millis(100)).await;
    phones.show(Menu::Open);
    assert_eq!(phones.take_asks(), [], "asked while it was closed");

    phone.run(Duration::from_millis(100)).await;
    let asks = [Ask::Down, Ask::Start, Ask::Down];
    for ask in asks {
        phone.ask(ask);
    }
    phone.run(Duration::from_millis(100)).await;
    phones.show(Menu::Open);
    assert_eq!(phones.take_asks(), asks.map(|ask| (KEY, ask)));
    assert_eq!(phones.take_asks(), [], "asked once");

    phone.ask(Ask::Start);
    phone.run(Duration::from_millis(100)).await;
    phones.show(Menu::Guest);
    assert_eq!(phones.take_asks(), [], "asked of the menu before");
    for ask in [Ask::Start, Ask::Back] {
        phone.ask(ask);
    }
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(phones.take_asks(), [(KEY, Ask::Back)], "a guest");

    for _ in 0..3 {
        (0..100).for_each(|_| phone.ask(Ask::Page));
        phone.run(Duration::from_millis(100)).await;
    }
    let count = phones.take_asks().len();
    assert!(count < 300, "{count} are kept for a game that is late");
    phones.show(Menu::Closed);
    phone.run(Duration::from_millis(100)).await;
    assert_eq!(
        phone.menus,
        [Menu::Closed, Menu::Open, Menu::Guest, Menu::Closed]
    );
    assert_eq!(phone.seats, [Seat::Waiting]);
}

#[tokio::test]
async fn a_phone_is_heard_the_first_time() {
    let server = start_server().await;
    let (_phones, token) = open_station(&server).await;
    // A slow computer may repeat itself before the answer, but not each time.
    let mut hellos = Vec::new();
    for key in 0..3 {
        let mut phone = FakePhone::join(&server, token, PhoneKey::new([key; 16])).await;
        phone.open().await;
        hellos.push(phone.hellos);
    }
    assert!(hellos.contains(&1), "{hellos:?}");
}

#[tokio::test]
async fn a_phone_that_returns_takes_its_place_back() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    let mut first = FakePhone::join(&server, token, KEY).await;
    first.open().await;
    let mut second = FakePhone::join(&server, token, KEY).await;
    second.open().await;
    second.send(1, 0);
    second.run(Duration::from_millis(100)).await;
    assert_eq!(phones.connected(), [KEY]);
    assert_eq!(phones.take(KEY).unwrap().pedal, Pedal::Accelerate);
}

#[tokio::test]
async fn a_phone_that_leaves_is_gone() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    let mut phone = FakePhone::join(&server, token, KEY).await;
    phone.open().await;
    phone.run(Duration::from_millis(1500)).await;
    assert_eq!(phones.connected(), [KEY], "patience is only for opening");
    phone.leave().await;
    until("the phone to leave", || {
        phones.connected().is_empty().then_some(())
    })
    .await;
}

#[tokio::test]
async fn a_phone_that_vanishes_is_gone_after_a_while() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    let mut phone = FakePhone::join(&server, token, KEY).await;
    phone.open().await;
    until("the phone", || (phones.connected() == [KEY]).then_some(())).await;
    drop(phone);
    let vanished = Instant::now();
    while !phones.connected().is_empty() {
        assert!(vanished.elapsed() < Duration::from_secs(20));
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(vanished.elapsed() > Duration::from_secs(3), "a short cut");
}

#[tokio::test]
async fn phones_that_never_connect_give_their_place_back() {
    let server = start_server().await;
    // Longer than ten phones take to ask, even on a slow machine.
    let patience = Duration::from_secs(5);
    let reach = Reach {
        patience,
        ..reach(loopback)
    };
    let phones = Phones::open_on(&server, reach).unwrap();
    let token = invitation(&phones, &server).await;
    for i in 0..10 {
        FakePhone::join(&server, token, PhoneKey::new([i; 16])).await;
    }
    let request = PairRequest {
        token,
        phone: PhoneKey::new([11; 16]),
        offer: String::new(),
    };
    let text = serde_json::to_string(&request).unwrap();
    let refused = |reason| PairReply::Refused { reason };
    assert_eq!(
        ask(&server, text.clone()).await,
        refused(Refusal::StationFull)
    );
    tokio::time::sleep(patience + Duration::from_millis(500)).await;
    assert_eq!(ask(&server, text).await, refused(Refusal::Malformed));
}

#[tokio::test]
async fn a_station_finds_its_server_again() {
    let (server, stop) = serve_on("127.0.0.1:0".parse().unwrap());
    let (phones, token) = open_station(&server).await;
    drop(stop);
    until("the server to be missed", || {
        (phones.invitation() == Invitation::Unavailable).then_some(())
    })
    .await;
    let address = server.strip_prefix("http://").unwrap().parse().unwrap();
    let (_, _stop) = serve_on(address);
    assert_ne!(invitation(&phones, &server).await, token);
}

#[tokio::test]
async fn a_station_that_closes_is_forgotten() {
    let server = start_server().await;
    let (phones, token) = open_station(&server).await;
    drop(phones);
    let request = PairRequest {
        token,
        phone: KEY,
        offer: String::new(),
    };
    let text = serde_json::to_string(&request).unwrap();
    for _ in 0..100 {
        let reply = ask(&server, text.clone()).await;
        let unknown = PairReply::Refused {
            reason: Refusal::UnknownStation,
        };
        if reply == unknown {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("the token still works");
}

#[tokio::test]
async fn senseless_requests_get_a_reason() {
    let server = start_server().await;
    let (_phones, token) = open_station(&server).await;
    let malformed = PairReply::Refused {
        reason: Refusal::Malformed,
    };
    assert_eq!(ask(&server, "{}".into()).await, malformed);
    let request = PairRequest {
        token,
        phone: KEY,
        offer: "not a description".into(),
    };
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(ask(&server, text).await, malformed);
}

#[tokio::test]
async fn a_station_without_a_network_says_so() {
    let (play, _) = play_socket();
    let (closed, nowhere) = play_socket();
    drop(closed);
    let (server, _stop) = serve_for("127.0.0.1:0".parse().unwrap(), play, nowhere);
    let phones = Phones::open_on(&server, reach(Vec::new)).unwrap();
    let request = PairRequest {
        token: invitation(&phones, &server).await,
        phone: KEY,
        offer: String::new(),
    };
    let unreachable = PairReply::Refused {
        reason: Refusal::Unreachable,
    };
    let text = serde_json::to_string(&request).unwrap();
    assert_eq!(ask(&server, text).await, unreachable);
}

#[tokio::test]
async fn only_the_page_is_a_phone_and_no_page_is_a_station() {
    let server = start_server().await;
    let status = async |path, headers: &[_]| connect(&server, path, headers).await.err();
    assert_eq!(status("/phone", &[]).await, Some(403));
    let station = format!("/station/{VERSION}");
    let elsewhere = [("origin", "https://elsewhere.example")];
    assert_eq!(status("/phone", &elsewhere).await, Some(403));
    assert_eq!(status(&station, &[("origin", ORIGIN)]).await, Some(403));
    assert_eq!(status("/station/0", &[]).await, Some(404));
}

#[tokio::test]
async fn connections_are_limited_per_address_given_by_the_proxy() {
    let server = start_server().await;
    let from = |ip| [("origin", "https://elsewhere.example"), ("x-real-ip", ip)];
    for _ in 0..60 {
        let refused = connect(&server, "/phone", &from("203.0.113.1")).await.err();
        assert_eq!(refused, Some(403));
    }
    let busy = connect(&server, "/phone", &from("203.0.113.1")).await.err();
    assert_eq!(busy, Some(429));
    let other = connect(&server, "/phone", &from("203.0.113.2")).await.err();
    assert_eq!(other, Some(403));
}

#[test]
fn a_station_needs_a_web_address() {
    assert!(Phones::open("karts.example").is_err());
    assert!(Phones::open("ftp://karts.example").is_err());
}
