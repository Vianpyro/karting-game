//! A station without a game, for the test of the deployment.
//!
//! `racer <server> [code]` opens a room, or joins one, with one player. It prints each change of the
//! room, and says every second whether the race goes on. It reads `start` and `lobby`, and leaves
//! when its input ends.

use std::io::BufRead;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use net::station::online::{Link, Online};
use protocol::invitation::RoomRequest;
use protocol::room::StageView;

const TURN: Duration = Duration::from_millis(20);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut arguments = std::env::args().skip(1);
    let server = arguments.next().unwrap_or_default();
    let entry = match arguments.next() {
        Some(code) => RoomRequest::Join {
            code: code.parse()?,
        },
        None => RoomRequest::Create,
    };
    let online = Online::open(&server, entry)?;
    online.bring(vec![sim::Player::default()]);
    let (sender, orders) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                return;
            }
        }
    });
    let (mut told, mut heard) = (String::new(), Instant::now());
    loop {
        match orders.recv_timeout(TURN).as_deref() {
            Ok("start") => {
                if let Link::Open { room, .. } = online.link() {
                    online.start(room.cup);
                }
            }
            Ok("lobby") => online.leave_race(),
            Ok(other) => eprintln!("{other}: unknown"),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
        let now = match online.link() {
            Link::Connecting => "connecting".into(),
            Link::Refused(reason) => format!("refused {reason:?}"),
            Link::Open { code, room } => {
                let stage = match room.stage {
                    StageView::Lobby => "lobby",
                    StageView::Race(_) => "race",
                };
                format!("{stage} {code} {}", room.stations.len())
            }
        };
        if now != told {
            println!("{now}");
            told = now;
        }
        if let Some(state) = online.take_state()
            && heard.elapsed() >= Duration::from_secs(1)
        {
            println!("tick {:?}", state.snapshot.tick());
            heard = Instant::now();
        }
    }
}
