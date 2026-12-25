//! A station without a game, for the tests of the phone page.
//!
//! `station <server>` prints the invitation, then the input of the first phone when it changes.

use std::time::Duration;

use net::station::{Invitation, Phones, StationError};
use protocol::pairing::Seat;

fn main() -> Result<(), StationError> {
    let server = std::env::args().nth(1).unwrap_or_default();
    let phones = Phones::open(&server)?;
    let (mut invitation, mut input) = (Invitation::Unavailable, None);
    loop {
        let now = phones.invitation();
        if invitation != now {
            if let Invitation::Open(address) = &now {
                println!("{address}");
            }
            invitation = now;
        }
        if let Some(phone) = phones.connected().first() {
            let seat = Seat::Playing {
                number: 1,
                color: [255, 184, 26],
            };
            phones.seat(*phone, seat);
            let now = phones.take(*phone);
            if input != Some(now) {
                match now {
                    Some(now) => println!("{:.2} {:?} {:?}", now.steer.get(), now.pedal, now.drift),
                    None => println!("silent"),
                }
                input = Some(now);
            }
        } else if input.take().is_some() {
            println!("gone");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
