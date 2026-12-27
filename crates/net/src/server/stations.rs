use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use protocol::pairing::{PairReply, PairRequest, Refusal, ServerToStation, Token};
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;

use super::relay::Relay;

const MAX_STATIONS: usize = 64;
const ANSWER_PATIENCE: Duration = Duration::from_secs(5);

/// The stations connected now, found by the token of their QR code.
#[derive(Clone, Debug)]
pub(super) struct Stations {
    open: Arc<Mutex<HashMap<Token, Entry>>>,
    relay: Relay,
}

#[derive(Debug)]
struct Entry {
    notices: mpsc::Sender<ServerToStation>,
    /// Phones that wait for the station to answer.
    waiting: HashMap<u32, oneshot::Sender<PairReply>>,
    next: u32,
}

/// Forgets the station when dropped.
#[derive(Debug)]
pub(super) struct OpenStation {
    stations: Stations,
    token: Token,
}

impl Stations {
    pub(super) fn new(relay: Relay) -> Self {
        Self {
            open: Arc::default(),
            relay,
        }
    }

    fn lock(&self) -> MutexGuard<'_, HashMap<Token, Entry>> {
        self.open.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn count(&self) -> usize {
        self.lock().len()
    }

    /// Gives the station its token. None when the server is full or cannot draw one.
    /// `public` is where its phones find the relay.
    pub(super) fn open(
        &self,
        notices: mpsc::Sender<ServerToStation>,
        public: Option<SocketAddr>,
    ) -> Option<OpenStation> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).ok()?;
        let token = Token::new(bytes);
        let mut stations = self.lock();
        if stations.len() >= MAX_STATIONS {
            return None;
        }
        let relay = self.relay.open(token, public)?;
        let welcome = ServerToStation::Welcome { token, relay };
        if notices.try_send(welcome).is_err() {
            self.relay.close(token);
            return None;
        }
        stations.insert(
            token,
            Entry {
                notices,
                waiting: HashMap::new(),
                next: 0,
            },
        );
        Some(OpenStation {
            stations: self.clone(),
            token,
        })
    }

    /// Hands the offer to the station and waits for its answer.
    pub(super) async fn pair(&self, request: PairRequest) -> PairReply {
        let refused = |reason| PairReply::Refused { reason };
        let (exchange, answer) = {
            let mut stations = self.lock();
            let Some(station) = stations.get_mut(&request.token) else {
                return refused(Refusal::UnknownStation);
            };
            let exchange = station.next;
            let offer = ServerToStation::Offer {
                exchange,
                phone: request.phone,
                sdp: request.offer,
            };
            if station.notices.try_send(offer).is_err() {
                return refused(Refusal::Silent);
            }
            let (sender, answer) = oneshot::channel();
            station.next = exchange.wrapping_add(1);
            station.waiting.insert(exchange, sender);
            (exchange, answer)
        };
        if let Ok(Ok(reply)) = timeout(ANSWER_PATIENCE, answer).await {
            return reply;
        }
        if let Some(station) = self.lock().get_mut(&request.token) {
            station.waiting.remove(&exchange);
        }
        refused(Refusal::Silent)
    }
}

impl OpenStation {
    /// An answer that comes too late has nobody to go to.
    pub(super) fn answer(&self, exchange: u32, reply: PairReply) {
        if let PairReply::Answer { sdp, .. } = &reply {
            self.stations.relay.expect(self.token, sdp);
        }
        let mut stations = self.stations.lock();
        let waiting = stations.get_mut(&self.token).map(|s| &mut s.waiting);
        if let Some(phone) = waiting.and_then(|w| w.remove(&exchange)) {
            let _ = phone.send(reply);
        }
    }
}

impl Drop for OpenStation {
    fn drop(&mut self) {
        self.stations.lock().remove(&self.token);
        self.stations.relay.close(self.token);
    }
}

#[cfg(test)]
mod tests {
    use protocol::pairing::{PhoneKey, ServerNumber};

    use super::*;

    fn stations() -> Stations {
        Stations::new(Relay::new(
            "karts.example:53281",
            &[],
            ServerNumber::new([1; 2]),
        ))
    }

    fn request(token: Token) -> PairRequest {
        PairRequest {
            token,
            phone: PhoneKey::new([1; 16]),
            offer: "offer".into(),
        }
    }

    fn open(stations: &Stations) -> (OpenStation, mpsc::Receiver<ServerToStation>, Token) {
        let (sender, mut notices) = mpsc::channel(4);
        let station = stations.open(sender, None).unwrap();
        let Ok(ServerToStation::Welcome { token, .. }) = notices.try_recv() else {
            panic!("a station is welcomed first");
        };
        (station, notices, token)
    }

    #[tokio::test]
    async fn each_phone_gets_its_own_answer() {
        let stations = stations();
        let (station, mut notices, token) = open(&stations);
        let answer = |text: &str| PairReply::Answer {
            sdp: text.into(),
            relay: None,
        };
        let station = async {
            let mut exchanges = Vec::new();
            for _ in 0..2 {
                let Some(ServerToStation::Offer { exchange, sdp, .. }) = notices.recv().await
                else {
                    panic!("two offers");
                };
                assert_eq!(sdp, "offer");
                exchanges.push(exchange);
            }
            station.answer(exchanges[1], answer("second"));
            station.answer(99, answer("nobody"));
            station.answer(exchanges[0], answer("first"));
            station
        };
        let (first, second, _station) = tokio::join!(
            stations.pair(request(token)),
            stations.pair(request(token)),
            station
        );
        assert_eq!((first, second), (answer("first"), answer("second")));
    }

    #[tokio::test(start_paused = true)]
    async fn a_phone_is_told_why_nobody_answers() {
        let stations = stations();
        let (station, _notices, token) = open(&stations);
        let refused = |reason| PairReply::Refused { reason };
        assert_eq!(
            stations.pair(request(token)).await,
            refused(Refusal::Silent)
        );
        assert!(stations.lock()[&token].waiting.is_empty());
        drop(station);
        assert_eq!(
            stations.pair(request(token)).await,
            refused(Refusal::UnknownStation)
        );
    }

    #[test]
    fn the_number_of_stations_is_limited() {
        let stations = stations();
        let mut opened: Vec<_> = (0..MAX_STATIONS).map(|_| open(&stations)).collect();
        assert_eq!(stations.count(), MAX_STATIONS);
        assert!(stations.open(mpsc::channel(4).0, None).is_none());
        opened.pop();
        assert!(stations.open(mpsc::channel(4).0, None).is_some());
    }
}
