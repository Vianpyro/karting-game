use std::time::Duration;

use authority::Room;
use protocol::invitation::EntryRefusal;
use protocol::pairing::StationKey;
use protocol::race::{Inputs, encode};
use protocol::room::{RoomView, ServerMessage, StationMessage};
use quinn::{Connection, VarInt};
use session::StationId;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{Instant, MissedTickBehavior, interval};
use tracing::debug;
use track::CupId;

use super::handover::Departure;

/// Two datagrams of each station.
pub(super) const QUEUE: usize = 64;
/// How long a room waits for someone.
pub(super) const EMPTY_LIFE: Duration = Duration::from_secs(600);
/// How often a room checks whether it has to end.
const CHECK: Duration = Duration::from_secs(1);
const TICK: Duration = Duration::from_nanos(1_000_000_000 / sim::TICKS_PER_SECOND as u64);

#[derive(Debug)]
pub(super) enum Notice {
    Enter {
        key: StationKey,
        connection: Connection,
        messages: mpsc::Sender<ServerMessage>,
        reply: oneshot::Sender<Result<StationId, EntryRefusal>>,
    },
    Message {
        station: StationId,
        message: StationMessage,
    },
    Inputs {
        station: StationId,
        inputs: Inputs,
    },
    /// A connection ended. Its station may already be back on another.
    Lost(usize),
    /// A station left the room on purpose, and the room forgets it.
    Left(usize),
}

struct Guest {
    station: StationId,
    connection: Connection,
    messages: mpsc::Sender<ServerMessage>,
    told: Option<RoomView>,
}

/// Ends when nobody has been there for a while, or when the room has moved to another server.
pub(super) async fn run(
    mut room: Room,
    mut notices: mpsc::Receiver<Notice>,
    mut departure: Departure,
) {
    let mut guests: Vec<Guest> = Vec::new();
    let mut empty_since = Instant::now();
    let mut check = interval(CHECK);
    check.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut clock = interval(TICK);
    clock.set_missed_tick_behavior(MissedTickBehavior::Burst);
    let mut even = false;
    loop {
        tokio::select! {
            notice = notices.recv() => {
                let Some(notice) = notice else {
                    return;
                };
                let was_empty = guests.is_empty();
                receive(&mut room, &mut guests, notice, departure.is_near());
                if was_empty {
                    clock.reset_immediately();
                } else if guests.is_empty() {
                    empty_since = Instant::now();
                }
            }
            _ = clock.tick(), if !guests.is_empty() => {
                let before = room.wait();
                room.tick();
                if room.wait() != before {
                    // The next race is for the newest server, where the lobby goes at once.
                    if departure.is_near() {
                        room.close_race();
                    }
                    tell(&room, &mut guests);
                }
                even = !even;
                if even {
                    send_states(&room, &guests);
                }
            }
            _ = check.tick() => {
                if guests.is_empty() && empty_since.elapsed() >= EMPTY_LIFE {
                    return;
                }
                if departure.has_left(&room).await {
                    for guest in guests {
                        guest.connection.close(VarInt::from_u32(0), &[]);
                    }
                    return;
                }
            }
        }
    }
}

fn send_states(room: &Room, guests: &[Guest]) {
    for guest in guests {
        if let Some(state) = room.state(guest.station) {
            // A lost state is replaced by the next one.
            let _ = guest.connection.send_datagram(encode(&state).into());
        }
    }
}

fn receive(room: &mut Room, guests: &mut Vec<Guest>, notice: Notice, is_leaving: bool) {
    match notice {
        Notice::Inputs { station, inputs } => {
            room.drive(station, &inputs);
            return;
        }
        Notice::Enter {
            key,
            connection,
            messages,
            reply,
        } => {
            let entered = room.enter(key).map_err(|_| EntryRefusal::RoomFull);
            if let Ok(station) = entered {
                if let Some(old) = guests.iter().position(|g| g.station == station) {
                    let old = guests.remove(old);
                    old.connection.close(VarInt::from_u32(0), &[]);
                }
                guests.push(Guest {
                    station,
                    connection,
                    messages,
                    told: None,
                });
            }
            let _ = reply.send(entered);
        }
        Notice::Message { station, message } => {
            let message = match message {
                StationMessage::Start(cup) => started(cup, is_leaving, room.is_racing()),
                message => message,
            };
            if let Err(refusal) = room.receive(station, message) {
                debug!(%refusal, "a station asked for what it may not");
            }
        }
        Notice::Lost(connection) => {
            let lost = |g: &Guest| g.connection.stable_id() == connection;
            if let Some(place) = guests.iter().position(lost) {
                room.lose(guests.remove(place).station);
            }
        }
        Notice::Left(connection) => {
            let left = |g: &Guest| g.connection.stable_id() == connection;
            if let Some(place) = guests.iter().position(left) {
                room.leave(guests.remove(place).station);
            }
        }
    }
    tell(room, guests);
}

/// What a start asks for. The next race is for the newest server, where the lobby goes at once.
fn started(cup: CupId, is_leaving: bool, is_racing: bool) -> StationMessage {
    if is_leaving && !is_racing {
        StationMessage::BackToLobby
    } else {
        StationMessage::Start(cup)
    }
}

/// Sends the room to every station that sees it otherwise.
fn tell(room: &Room, guests: &mut [Guest]) {
    for guest in guests {
        let view = room.view(guest.station);
        if guest.told != view
            && let Some(view) = view
        {
            let message = ServerMessage::Room(view.clone());
            guest.told = Some(view);
            if guest.messages.try_send(message).is_err() {
                guest.connection.close(VarInt::from_u32(0), &[]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use track::{Catalog, Drafts};

    use super::*;

    #[test]
    fn no_race_starts_on_a_server_that_leaves() {
        let catalog = Catalog::of_the_game(Drafts::Left).unwrap();
        let cup = &catalog.first().id;
        let asked = |is_leaving, is_racing| started(cup.clone(), is_leaving, is_racing);
        let start = StationMessage::Start(cup.clone());
        assert_eq!(asked(false, false), start);
        assert_eq!(asked(true, false), StationMessage::BackToLobby);
        // Refused by the room, since a race is on.
        assert_eq!(asked(true, true), start);
    }
}
