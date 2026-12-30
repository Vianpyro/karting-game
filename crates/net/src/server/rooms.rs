use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use authority::{Courses, Lots, Room, Terms};
use protocol::invitation::{EntryRefusal, RoomCode, RoomReply, RoomRequest, Ticket};
use protocol::pairing::{Pass, ServerNumber};
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use tracing::info;

use super::handover::{Departure, MovedRoom};
use super::room::{self, Notice};
use crate::front::frame::Place;

const MAX_ROOMS: usize = 32;
/// Tickets given and not yet used.
const MAX_PASSES: usize = 1_000;
const PASS_LIFE: Duration = Duration::from_secs(30);
const WINDOW: Duration = Duration::from_secs(60);
/// Codes that no room has, from everyone together. Guessing one of 2^40 would take ages.
const WRONG_CODES: u32 = 300;

/// The rooms open now, found by their code.
#[derive(Clone, Debug)]
pub(super) struct Rooms {
    state: Arc<Mutex<State>>,
    public: Arc<str>,
    certificate: Arc<[u8]>,
    courses: Courses,
    number: ServerNumber,
    place: watch::Receiver<Place>,
}

#[derive(Debug)]
struct State {
    rooms: HashMap<RoomCode, mpsc::Sender<Notice>>,
    passes: HashMap<Pass, (RoomCode, Instant)>,
    wrong_since: Instant,
    wrong: u32,
}

impl Rooms {
    /// Stations reach them at `public`, where `certificate` is shown.
    pub(super) fn new(
        public: &str,
        courses: Courses,
        certificate: &[u8],
        number: ServerNumber,
        place: watch::Receiver<Place>,
    ) -> Self {
        Self {
            state: Arc::new(Mutex::new(State {
                rooms: HashMap::new(),
                passes: HashMap::new(),
                wrong_since: Instant::now(),
                wrong: 0,
            })),
            public: public.into(),
            certificate: certificate.into(),
            courses,
            number,
            place,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Those that everyone left are counted until they close.
    pub(super) fn count(&self) -> usize {
        self.lock().rooms.len()
    }

    pub(super) fn invite(&self, request: RoomRequest, now: Instant) -> RoomReply {
        let given = match request {
            RoomRequest::Create => self.create(),
            RoomRequest::Join { code } => self.lock().find(code, now).map(|()| code),
        };
        match given.and_then(|code| self.ticket(code, now)) {
            Ok(ticket) => RoomReply::Ticket(ticket),
            Err(reason) => RoomReply::Refused { reason },
        }
    }

    /// The room this pass opens. It works once.
    pub(super) fn redeem(&self, pass: Pass, now: Instant) -> Option<mpsc::Sender<Notice>> {
        let mut state = self.lock();
        let (code, until) = state.passes.remove(&pass)?;
        (now < until).then(|| state.rooms.get(&code).cloned())?
    }

    fn create(&self) -> Result<RoomCode, EntryRefusal> {
        let code = RoomCode::new(random()?);
        self.open(code, Room::new(&self.courses, lots()?))?;
        Ok(code)
    }

    /// Goes on with the room of a server that leaves. False when there is no place for it.
    pub(super) fn take(&self, moved: &MovedRoom) -> bool {
        // The other server may not have heard the first answer.
        if self.lock().rooms.contains_key(&moved.code) {
            return true;
        }
        let Ok(lots) = lots() else {
            return false;
        };
        let terms = Terms {
            cup: moved.cup.clone(),
            grid: moved.grid,
            governance: moved.governance,
            items: moved.items,
        };
        Room::moved(&self.courses, lots, &terms, &moved.stations)
            .is_some_and(|room| self.open(moved.code, room).is_ok())
    }

    fn open(&self, code: RoomCode, room: Room) -> Result<(), EntryRefusal> {
        let (notices, incoming) = mpsc::channel(room::QUEUE);
        let count = {
            let mut state = self.lock();
            if state.rooms.len() >= MAX_ROOMS || state.rooms.contains_key(&code) {
                return Err(EntryRefusal::Busy);
            }
            state.rooms.insert(code, notices);
            state.rooms.len()
        };
        info!(rooms = count, "a room opened");
        let rooms = self.clone();
        tokio::spawn(async move {
            let departure = Departure::new(code, rooms.place.clone());
            room::run(room, incoming, departure).await;
            let mut state = rooms.lock();
            state.rooms.remove(&code);
            info!(rooms = state.rooms.len(), "a room closed");
        });
        Ok(())
    }

    fn ticket(&self, code: RoomCode, now: Instant) -> Result<Ticket, EntryRefusal> {
        let pass = Pass::from_server(self.number, random()?);
        let mut state = self.lock();
        state.passes.retain(|_, (_, until)| now < *until);
        if state.passes.len() >= MAX_PASSES {
            return Err(EntryRefusal::Busy);
        }
        state.passes.insert(pass, (code, now + PASS_LIFE));
        Ok(Ticket {
            code,
            address: self.public.to_string(),
            certificate: self.certificate.to_vec(),
            pass,
        })
    }
}

impl State {
    fn find(&mut self, code: RoomCode, now: Instant) -> Result<(), EntryRefusal> {
        if now.duration_since(self.wrong_since) >= WINDOW {
            (self.wrong_since, self.wrong) = (now, 0);
        }
        if self.wrong >= WRONG_CODES {
            return Err(EntryRefusal::Busy);
        }
        if self.rooms.contains_key(&code) {
            return Ok(());
        }
        self.wrong += 1;
        Err(EntryRefusal::UnknownRoom)
    }
}

fn lots() -> Result<Lots, EntryRefusal> {
    random().map(|seed| Lots::new(u64::from_le_bytes(seed)))
}

fn random<const N: usize>() -> Result<[u8; N], EntryRefusal> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| EntryRefusal::Busy)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use track::{Catalog, Drafts};

    fn rooms() -> Rooms {
        let courses = Courses::of(&Catalog::of_the_game(Drafts::Left).unwrap()).unwrap();
        let (number, place) = (ServerNumber::new([1; 2]), Place::Newest { elders: vec![] });
        let place = watch::channel(place).1;
        Rooms::new("karts.example:53281", courses, &[], number, place)
    }

    fn ticket(reply: RoomReply) -> Ticket {
        match reply {
            RoomReply::Ticket(ticket) => ticket,
            RoomReply::Refused { reason } => panic!("{reason:?}"),
        }
    }

    fn refused(reason: EntryRefusal) -> RoomReply {
        RoomReply::Refused { reason }
    }

    #[tokio::test]
    async fn a_pass_opens_its_room_once_and_for_a_short_time() {
        let (rooms, now) = (rooms(), Instant::now());
        let host = ticket(rooms.invite(RoomRequest::Create, now));
        assert_eq!(host.address, "karts.example:53281");
        let join = RoomRequest::Join { code: host.code };
        let friend = ticket(rooms.invite(join, now));
        assert_eq!(friend.code, host.code);
        let last = now + PASS_LIFE - Duration::from_millis(1);
        assert!(rooms.redeem(host.pass, last).is_some());
        assert!(rooms.redeem(host.pass, last).is_none(), "used");
        assert!(rooms.redeem(friend.pass, now + PASS_LIFE).is_none());
        assert!(rooms.redeem(Pass::new([0; 16]), now).is_none());
    }

    #[tokio::test]
    async fn wrong_codes_end_up_refused_for_a_minute() {
        let (rooms, now) = (rooms(), Instant::now());
        let host = ticket(rooms.invite(RoomRequest::Create, now));
        let wrong = RoomRequest::Join {
            code: RoomCode::new([0; 5]),
        };
        for _ in 0..WRONG_CODES {
            assert_eq!(rooms.invite(wrong, now), refused(EntryRefusal::UnknownRoom));
        }
        let right = RoomRequest::Join { code: host.code };
        assert_eq!(rooms.invite(wrong, now), refused(EntryRefusal::Busy));
        assert_eq!(rooms.invite(right, now), refused(EntryRefusal::Busy));
        ticket(rooms.invite(right, now + WINDOW));
    }

    #[tokio::test]
    async fn rooms_and_tickets_are_limited() {
        let (rooms, now) = (rooms(), Instant::now());
        let code = ticket(rooms.invite(RoomRequest::Create, now)).code;
        for _ in 1..MAX_ROOMS {
            ticket(rooms.invite(RoomRequest::Create, now));
        }
        assert_eq!(
            rooms.invite(RoomRequest::Create, now),
            refused(EntryRefusal::Busy)
        );
        let join = RoomRequest::Join { code };
        for _ in MAX_ROOMS..MAX_PASSES {
            ticket(rooms.invite(join, now));
        }
        assert_eq!(rooms.invite(join, now), refused(EntryRefusal::Busy));
        ticket(rooms.invite(join, now + PASS_LIFE));
    }

    #[tokio::test(start_paused = true)]
    async fn a_room_without_a_station_closes() {
        let rooms = rooms();
        let host = ticket(rooms.invite(RoomRequest::Create, Instant::now()));
        let join = RoomRequest::Join { code: host.code };
        tokio::time::sleep(room::EMPTY_LIFE - Duration::from_secs(1)).await;
        ticket(rooms.invite(join, Instant::now()));
        tokio::time::sleep(Duration::from_secs(2)).await;
        let reply = rooms.invite(join, Instant::now());
        assert_eq!(reply, refused(EntryRefusal::UnknownRoom));
    }
}
