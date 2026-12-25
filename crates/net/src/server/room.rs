use std::time::Duration;

use authority::Room;
use protocol::invitation::EntryRefusal;
use protocol::pairing::StationKey;
use protocol::race::{Inputs, encode};
use protocol::room::{RoomView, ServerMessage, StationMessage};
use quinn::{Connection, VarInt};
use session::StationId;
use tokio::sync::{mpsc, oneshot};
use tokio::time::{MissedTickBehavior, interval, timeout};
use tracing::debug;

/// Two datagrams of each station.
pub(super) const QUEUE: usize = 64;
/// How long a room waits for someone.
pub(super) const EMPTY_LIFE: Duration = Duration::from_secs(600);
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
}

struct Guest {
    station: StationId,
    connection: Connection,
    messages: mpsc::Sender<ServerMessage>,
    told: Option<RoomView>,
}

/// Ends when nobody has been there for a while.
pub(super) async fn run(mut room: Room, mut notices: mpsc::Receiver<Notice>) {
    let mut guests: Vec<Guest> = Vec::new();
    while let Ok(Some(notice)) = timeout(EMPTY_LIFE, notices.recv()).await {
        receive(&mut room, &mut guests, notice);
        let mut clock = interval(TICK);
        clock.set_missed_tick_behavior(MissedTickBehavior::Burst);
        let mut even = false;
        while !guests.is_empty() {
            tokio::select! {
                notice = notices.recv() => match notice {
                    Some(notice) => receive(&mut room, &mut guests, notice),
                    None => return,
                },
                _ = clock.tick() => {
                    room.tick();
                    even = !even;
                    if even {
                        send_states(&room, &guests);
                    }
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

fn receive(room: &mut Room, guests: &mut Vec<Guest>, notice: Notice) {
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
    }
    tell(room, guests);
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
