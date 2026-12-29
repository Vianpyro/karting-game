//! A station without a game, for the tests of the phone page.
//!
//! `station <server> [relayed]` prints the invitation, then the input of the first phone when it changes.
//! With `relayed`, phones cannot reach it directly.
//! That phone is second in a race of two karts, which it finishes when it brakes.
//! The menu is open until a phone starts a race. What phones ask of it is printed too.

use std::time::Duration;

use input::{Button, Pedal};
use net::station::{Invitation, Phones, Reach, StationError};
use protocol::pairing::{Ask, Line, Menu, Seat, Standings};
use sim::Readiness;

fn main() -> Result<(), StationError> {
    let server = std::env::args().nth(1).unwrap_or_default();
    let mut reach = Reach::default();
    if std::env::args().nth(2).as_deref() == Some("relayed") {
        reach.addresses = Vec::new;
    }
    let phones = Phones::open_on(&server, reach)?;
    let (mut invitation, mut input) = (Invitation::Unavailable, None);
    let mut time = None;
    let mut readiness = Readiness::default();
    let (mut is_racing, mut drift) = (false, Button::Up);
    phones.show(Menu::Open);
    loop {
        let now = phones.invitation();
        if invitation != now {
            if let Invitation::Open(address) = &now {
                println!("{address}");
            }
            invitation = now;
        }
        for (_, ask) in phones.take_asks() {
            println!("{ask:?}");
            match ask {
                Ask::Start => {
                    phones.show(Menu::Closed);
                    is_racing = true;
                    input = None;
                }
                Ask::Ready => readiness = readiness.other(),
                _ => {}
            }
        }
        if let Some(phone) = phones.connected().first() {
            let seat = Seat::Playing {
                number: 1,
                color: [255, 184, 26],
                readiness: (!is_racing || time.is_some()).then_some(readiness),
            };
            phones.seat(*phone, seat);
            let now = (phones.take(*phone), phones.standings(*phone));
            if now.0.is_some_and(|now| now.pedal == Pedal::Brake) {
                time = Some(8_345);
            }
            let held = now.0.map_or(Button::Up, |now| now.drift);
            if std::mem::replace(&mut drift, held) != held && held == Button::Down && time.is_some()
            {
                readiness = readiness.other();
            }
            let line = |number, color, time| Line {
                number,
                color,
                time,
            };
            phones.tell(Standings {
                lines: vec![
                    line(2, [212, 94, 181], Some(8_001)),
                    line(1, [255, 184, 26], time),
                ],
            });
            if input != Some(now) {
                match now {
                    (Some(_), Button::Down) => println!("standings"),
                    (Some(now), Button::Up) => {
                        println!("{:.2} {:?} {:?}", now.steer.get(), now.pedal, now.drift);
                    }
                    (None, _) => println!("silent"),
                }
                input = Some(now);
            }
        } else if input.take().is_some() {
            println!("gone");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
