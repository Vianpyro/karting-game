//! Forwards the packets of phones that cannot reach their station. They stay encrypted, and the
//! server only knows which session each sender belongs to.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use protocol::pairing::{Pass, ServerNumber, Token};
use protocol::race::{decode, encode};
use protocol::relay::{RelayTicket, Relayed, is_check, session_asked, session_described};
use quinn::udp::Transmit;
use quinn::{AsyncUdpSocket, Connection, VarInt};
use tokio::net::lookup_host;
use tokio::sync::mpsc;
use tokio::time::{Instant, timeout};
use tracing::info;

use super::port::Stray;
use super::quic::{HELLO_PATIENCE, Rate};
use crate::wire;

/// Per second, from one address. A phone sends 60 and a few checks.
const PACKETS: u32 = 200;
/// Per second, from a station to all its phones.
const ANSWERS: u32 = 2_000;
/// Those that a station described last. Phones that come back describe a new one.
const SESSIONS: usize = 32;
/// The longest name that ICE allows.
const LONGEST_SESSION: usize = 256;
/// Addresses that write to one station. A phone may have several.
const SENDERS: usize = 40;
const LOOKUP_PATIENCE: Duration = Duration::from_secs(2);
/// A phone checks its connection every few seconds.
const SILENCE: Duration = Duration::from_secs(30);

#[derive(Clone, Debug)]
pub(super) struct Relay {
    state: Arc<Mutex<State>>,
    public: Arc<str>,
    certificate: Arc<[u8]>,
    number: ServerNumber,
}

#[derive(Debug, Default)]
struct State {
    stations: HashMap<Token, Station>,
    sessions: HashMap<String, Token>,
    phones: HashMap<SocketAddr, Sender>,
}

#[derive(Debug)]
struct Station {
    pass: Pass,
    connection: Option<Connection>,
    /// The oldest first.
    sessions: VecDeque<String>,
}

#[derive(Debug)]
struct Sender {
    station: Token,
    /// The address of this computer it writes to, which has to answer.
    to: Option<IpAddr>,
    heard: Instant,
    /// The last time it sent more than a check of the road.
    driven: Option<Instant>,
    rate: Rate,
}

impl Relay {
    pub(super) fn new(public: &str, certificate: &[u8], number: ServerNumber) -> Self {
        Self {
            state: Arc::default(),
            public: public.into(),
            certificate: certificate.into(),
            number,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asked for each station, since the address of a home changes. The port is bound to IPv4.
    pub(super) async fn address(&self) -> Option<SocketAddr> {
        let found = timeout(LOOKUP_PATIENCE, lookup_host(&*self.public)).await;
        found.ok()?.ok()?.find(SocketAddr::is_ipv4)
    }

    /// None when no pass can be drawn.
    pub(super) fn open(&self, station: Token, public: Option<SocketAddr>) -> Option<RelayTicket> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).ok()?;
        let pass = Pass::from_server(self.number, bytes);
        let entry = Station {
            pass,
            connection: None,
            sessions: VecDeque::new(),
        };
        self.lock().stations.insert(station, entry);
        Some(RelayTicket {
            address: self.public.to_string(),
            public,
            certificate: self.certificate.to_vec(),
            pass,
        })
    }

    /// Those that depend on the relay. A phone on the direct road also checks this one.
    pub(super) fn phones(&self, now: Instant) -> usize {
        let state = self.lock();
        let driven = state.phones.values().filter_map(|phone| phone.driven);
        driven
            .filter(|at| now.duration_since(*at) < SILENCE)
            .count()
    }

    pub(super) fn close(&self, station: Token) {
        let mut state = self.lock();
        let closed = state.stations.remove(&station);
        state.sessions.retain(|_, of| *of != station);
        state.phones.retain(|_, phone| phone.station != station);
        drop(state);
        if let Some(connection) = closed.and_then(|station| station.connection) {
            connection.close(VarInt::from_u32(0), &[]);
        }
    }

    /// Lets in the phone that this answer is for.
    pub(super) fn expect(&self, station: Token, answer: &str) {
        let Some(session) = session_described(answer).filter(|s| s.len() <= LONGEST_SESSION) else {
            return;
        };
        let state = &mut *self.lock();
        let Some(entry) = state.stations.get_mut(&station) else {
            return;
        };
        // A station cannot take the phones of another.
        if state.sessions.contains_key(session) {
            return;
        }
        if entry.sessions.len() >= SESSIONS
            && let Some(oldest) = entry.sessions.pop_front()
        {
            state.sessions.remove(&oldest);
        }
        entry.sessions.push_back(session.into());
        state.sessions.insert(session.into(), station);
    }

    /// Takes the packets of the phones to their stations.
    pub(super) async fn forward(self, mut strays: mpsc::Receiver<Stray>) {
        while let Some(stray) = strays.recv().await {
            let mut state = self.lock();
            let Some(station) = state.station_of(&stray, Instant::now()) else {
                continue;
            };
            let connection = state.stations.get(&station);
            let Some(connection) = connection.and_then(|s| s.connection.clone()) else {
                continue;
            };
            drop(state);
            let packet = Relayed {
                phone: stray.from,
                contents: stray.contents,
            };
            // Lost if it is too large or the station has left, like any datagram.
            let _ = connection.send_datagram(encode(&packet).into());
        }
    }

    /// Takes the packets of one station to its phones, until it leaves.
    pub(super) async fn serve(
        &self,
        connection: Connection,
        socket: &dyn AsyncUdpSocket,
    ) -> Option<()> {
        let entry = async {
            let (sender, mut receiver) = connection.accept_bi().await.ok()?;
            let pass: Pass = wire::receive(&mut receiver).await?;
            Some((sender, pass))
        };
        let (mut sender, pass) = timeout(HELLO_PATIENCE, entry).await.ok()??;
        let station = self.redeem(pass, &connection)?;
        wire::send(&mut sender, &()).await?;
        info!("a station can be reached through the relay");
        let mut rate = Rate::new(ANSWERS);
        loop {
            let datagram = connection.read_datagram().await.ok()?;
            if !rate.admit(Instant::now()) {
                continue;
            }
            let Ok(Relayed { phone, contents }) = decode(&datagram) else {
                continue;
            };
            let Some(src_ip) = self.lock().way_back(station, phone) else {
                continue;
            };
            let _ = socket.try_send(&Transmit {
                destination: phone,
                ecn: None,
                contents: &contents,
                segment_size: None,
                src_ip,
            });
        }
    }

    /// The station of this pass. A station that was cut uses it again.
    fn redeem(&self, pass: Pass, connection: &Connection) -> Option<Token> {
        let mut state = self.lock();
        let mut stations = state.stations.iter_mut();
        let (token, station) = stations.find(|(_, station)| station.pass == pass)?;
        if let Some(old) = station.connection.replace(connection.clone()) {
            old.close(VarInt::from_u32(0), &[]);
        }
        Some(*token)
    }
}

impl State {
    /// Where this packet goes, if anywhere. A sender must first name a session.
    fn station_of(&mut self, stray: &Stray, now: Instant) -> Option<Token> {
        let asked = session_asked(&stray.contents);
        let asked = asked
            .and_then(|session| self.sessions.get(session))
            .copied();
        if let Some(phone) = self.phones.get_mut(&stray.from)
            && asked.is_none_or(|asked| asked == phone.station)
        {
            phone.heard = now;
            if !is_check(&stray.contents) {
                phone.driven = Some(now);
            }
            phone.to = stray.to;
            return phone.rate.admit(now).then_some(phone.station);
        }
        let station = asked?;
        self.phones
            .retain(|_, phone| now.duration_since(phone.heard) < SILENCE);
        let senders = self.phones.values().filter(|p| p.station == station);
        if senders.count() >= SENDERS {
            return None;
        }
        let phone = Sender {
            station,
            to: stray.to,
            heard: now,
            driven: None,
            rate: Rate::new(PACKETS),
        };
        self.phones.insert(stray.from, phone);
        Some(station)
    }

    /// The address that answers this phone. None unless it wrote to this station.
    fn way_back(&self, station: Token, phone: SocketAddr) -> Option<Option<IpAddr>> {
        let phone = self.phones.get(&phone)?;
        (phone.station == station).then_some(phone.to)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NUMBER: ServerNumber = ServerNumber::new([1; 2]);
    const ANNE: Token = Token::new([1; 16]);
    const BOB: Token = Token::new([2; 16]);

    fn relay() -> Relay {
        let relay = Relay::new("karts.example:53281", &[1], NUMBER);
        for station in [ANNE, BOB] {
            let ticket = relay.open(station, None).unwrap();
            assert_eq!(ticket.address, "karts.example:53281");
        }
        relay
    }

    fn answer(session: &str) -> String {
        format!("v=0\r\na=ice-ufrag:{session}\r\n")
    }

    fn from(port: u16, contents: Vec<u8>) -> Stray {
        Stray {
            from: ([203, 0, 113, 1], port).into(),
            to: None,
            contents,
        }
    }

    fn asks(port: u16, session: &str) -> Stray {
        let name = format!("{session}:phone");
        let mut packet = vec![0, 1, 0, 0, 0x21, 0x12, 0xa4, 0x42];
        packet.extend([0; 12]);
        packet.extend([0, 6, 0, name.len() as u8]);
        packet.extend(name.bytes());
        from(port, packet)
    }

    #[tokio::test]
    async fn phones_are_given_an_address_in_place_of_the_name() {
        let address = Relay::new("localhost:5000", &[], NUMBER).address().await;
        assert_eq!(address, Some(([127, 0, 0, 1], 5000).into()));
        assert_eq!(Relay::new("", &[], NUMBER).address().await, None);
    }

    #[test]
    fn a_sender_must_first_name_a_session() {
        let (relay, now) = (relay(), Instant::now());
        let goes = |stray: &Stray| relay.lock().station_of(stray, now);
        relay.expect(ANNE, &answer("a"));
        relay.expect(BOB, &answer("b"));
        relay.expect(BOB, &answer("a"));
        let encrypted = from(1, vec![22]);
        assert_eq!(goes(&encrypted), None);
        assert_eq!(goes(&asks(1, "c")), None);
        assert_eq!(goes(&asks(1, "a")), Some(ANNE), "a name is not taken over");
        assert_eq!(goes(&encrypted), Some(ANNE));
        assert_eq!(goes(&from(2, vec![22])), None);

        let phone = encrypted.from;
        assert_eq!(relay.lock().way_back(ANNE, phone), Some(None));
        assert_eq!(relay.lock().way_back(BOB, phone), None);
        assert_eq!(goes(&asks(1, "b")), Some(BOB), "the phone changed screen");
        assert_eq!(relay.lock().way_back(ANNE, phone), None);
    }

    #[test]
    fn a_phone_counts_once_it_drives_through_the_relay() {
        let (relay, now) = (relay(), Instant::now());
        relay.expect(ANNE, &answer("a"));
        let goes = |stray: &Stray| relay.lock().station_of(stray, now);
        for _ in 0..2 {
            assert_eq!(goes(&asks(1, "a")), Some(ANNE));
        }
        assert_eq!(relay.phones(now), 0);
        assert_eq!(goes(&from(1, vec![22])), Some(ANNE));
        assert_eq!(relay.phones(now), 1);
        assert_eq!(relay.phones(now + SILENCE), 0);
    }

    #[test]
    fn a_closed_station_leaves_nothing() {
        let (relay, now) = (relay(), Instant::now());
        relay.expect(ANNE, &answer("a"));
        assert!(relay.lock().station_of(&asks(1, "a"), now).is_some());
        relay.close(ANNE);
        relay.expect(ANNE, &answer("a"));
        let state = relay.lock();
        assert!(state.sessions.is_empty() && state.phones.is_empty());
        assert_eq!(state.stations.len(), 1);
    }

    #[test]
    fn what_a_station_and_its_phones_use_is_limited() {
        let (relay, now) = (relay(), Instant::now());
        relay.expect(ANNE, &answer(&"x".repeat(LONGEST_SESSION + 1)));
        assert!(relay.lock().sessions.is_empty());
        for session in 0..=SESSIONS {
            relay.expect(ANNE, &answer(&session.to_string()));
        }
        assert_eq!(relay.lock().sessions.len(), SESSIONS);
        let goes = |stray: &Stray, now| relay.lock().station_of(stray, now);
        assert_eq!(goes(&asks(1, "0"), now), None, "the oldest is forgotten");
        for port in 0..SENDERS as u16 {
            assert_eq!(goes(&asks(port, "1"), now), Some(ANNE));
        }
        let last = SENDERS as u16;
        assert_eq!(goes(&asks(last, "1"), now), None);
        assert_eq!(goes(&asks(last, "1"), now + SILENCE), Some(ANNE));
        for _ in 1..=PACKETS {
            assert_eq!(goes(&from(last, vec![22]), now + SILENCE), Some(ANNE));
        }
        assert_eq!(goes(&from(last, vec![22]), now + SILENCE), None);
    }
}
