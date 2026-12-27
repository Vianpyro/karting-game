//! One WebRTC connection per phone, over sockets and a relay that all of them share.

use std::collections::BTreeMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use protocol::pairing::{Ask, Menu, PairReply, PhoneKey, Refusal, Seat, Standings};
use protocol::phone::{DrivePacket, PhoneInput};
use str0m::change::SdpOffer;
use str0m::channel::ChannelId;
use str0m::net::{Protocol, Receive, Transmit};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig, RtcError};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, watch};
use tokio::time::sleep_until;
use tracing::{info, warn};

use super::relay::Relay;
use super::signalling::Offer;
use super::{MAX_PHONES, Phone, Reach, Road, Shared};

/// Labels chosen by the phone page.
const DRIVE: &str = "drive";
const SEAT: &str = "seat";
const STANDINGS: &str = "standings";
const MENU: &str = "menu";

/// How often a phone is checked. str0m still waits 15 s after the last sign of one that vanished.
const CHECK: Duration = Duration::from_secs(1);
/// How soon a socket that is no longer in use is closed.
const CLOSING: Duration = Duration::from_secs(15);
const DATAGRAM: usize = 2000;

enum Stage {
    Opening { until: Instant },
    Open,
}

struct Peer {
    rtc: Rtc,
    stage: Stage,
    /// Where the last message carrying the secret of this connection came from.
    proven: Option<Path>,
    /// That of the last encrypted message. Checks try them all.
    road: Road,
    seat_channel: Option<ChannelId>,
    shown: Option<Seat>,
    /// Absent from an older page.
    standings_channel: Option<ChannelId>,
    told: Option<Arc<Standings>>,
    /// Absent from an older page.
    menu_channel: Option<ChannelId>,
    menu: Option<Menu>,
}

pub(super) struct Datagram {
    pub(super) from: SocketAddr,
    pub(super) to: SocketAddr,
    pub(super) contents: Vec<u8>,
}

/// Both ends, since a phone may write from one address to this computer and to the relay.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Path {
    from: SocketAddr,
    to: SocketAddr,
}

/// One socket per address of this computer, since an answer must leave from the address it came to.
pub(super) struct Roads {
    reach: Reach,
    open: BTreeMap<IpAddr, (SocketAddr, Arc<UdpSocket>)>,
    received: mpsc::Sender<Datagram>,
    relay: watch::Receiver<Option<Relay>>,
}

impl Roads {
    pub(super) fn new(
        reach: Reach,
        relay: watch::Receiver<Option<Relay>>,
        received: mpsc::Sender<Datagram>,
    ) -> Self {
        Self {
            reach,
            open: BTreeMap::new(),
            received,
            relay,
        }
    }

    fn relay(&self) -> Option<Relay> {
        self.relay.borrow().clone()
    }

    /// The road of what comes to this address.
    fn of(&self, to: SocketAddr) -> Road {
        match &*self.relay.borrow() {
            Some(relay) if relay.address == to => Road::Relayed,
            _ => Road::Direct,
        }
    }

    fn send(&self, datagram: Transmit) {
        let relay = self.relay.borrow();
        if let Some(relay) = relay.as_ref().filter(|r| r.address == datagram.source) {
            relay.send(datagram.destination, datagram.contents.into());
        } else if let Some((_, socket)) = self.open.get(&datagram.source.ip()) {
            let _ = socket.try_send_to(&datagram.contents, datagram.destination);
        }
    }

    /// Opens those that are missing, as the network may have changed since the last phone.
    async fn refresh(&mut self) {
        let addresses = (self.reach.addresses)();
        self.open.retain(|ip, _| addresses.contains(ip));
        for ip in addresses {
            if self.open.contains_key(&ip) {
                continue;
            }
            for port in self.reach.ports.clone() {
                let Ok(socket) = UdpSocket::bind((ip, port)).await else {
                    continue;
                };
                let Ok(at) = socket.local_addr() else {
                    continue;
                };
                let socket = Arc::new(socket);
                tokio::spawn(listen(Arc::downgrade(&socket), at, self.received.clone()));
                self.open.insert(ip, (at, socket));
                break;
            }
        }
    }
}

/// Ends once the socket is no longer in use.
async fn listen(
    socket: std::sync::Weak<UdpSocket>,
    to: SocketAddr,
    received: mpsc::Sender<Datagram>,
) {
    let mut buffer = [0; DATAGRAM];
    while let Some(socket) = socket.upgrade() {
        let ready = tokio::time::timeout(CLOSING, socket.recv_from(&mut buffer));
        if let Ok(Ok((size, from))) = ready.await {
            let contents = buffer[..size].to_vec();
            // Dropped when too many wait, like any datagram.
            let _ = received.try_send(Datagram { from, to, contents });
        }
    }
}

pub(super) async fn run(
    shared: &Shared,
    mut offers: mpsc::Receiver<Offer>,
    mut datagrams: mpsc::Receiver<Datagram>,
    mut roads: Roads,
) {
    let mut peers = BTreeMap::<PhoneKey, Peer>::new();
    loop {
        let mut wake = None::<Instant>;
        peers.retain(|key, peer| match peer.settle(*key, shared, &roads) {
            Ok(next) => {
                wake = Some(wake.map_or(next, |wake| wake.min(next)));
                true
            }
            Err(e) => {
                info!("a phone left: {e}");
                shared.lock().phones.remove(key);
                false
            }
        });
        tokio::select! {
            Some(offer) = offers.recv() => {
                roads.refresh().await;
                let full = peers.len() >= MAX_PHONES && !peers.contains_key(&offer.phone);
                let reply = if full {
                    PairReply::Refused { reason: Refusal::StationFull }
                } else {
                    let relay = roads.relay();
                    match Peer::answer(&offer.sdp, &roads, relay.as_ref()) {
                        Ok((peer, sdp)) => {
                            // The same phone again, after a cut.
                            shared.lock().phones.remove(&offer.phone);
                            peers.insert(offer.phone, peer);
                            PairReply::Answer {
                                sdp,
                                relay: relay.and_then(|relay| relay.public),
                            }
                        }
                        Err(e) => {
                            warn!("a phone cannot join: {e}");
                            let reason = match e {
                                PeerError::NoAddress => Refusal::Unreachable,
                                _ => Refusal::Malformed,
                            };
                            PairReply::Refused { reason }
                        }
                    }
                };
                let _ = offer.reply.send(reply);
            }
            Some(datagram) = datagrams.recv() => {
                deliver(&mut peers, &datagram, roads.of(datagram.to));
            }
            () = shared.changed.notified() => {
                if shared.lock().closing {
                    return;
                }
            }
            () = until(wake) => {
                let now = Instant::now();
                for peer in peers.values_mut() {
                    let _ = peer.rtc.handle_input(Input::Timeout(now));
                }
            }
        }
    }
}

async fn until(wake: Option<Instant>) {
    match wake {
        Some(wake) => sleep_until(wake.into()).await,
        None => std::future::pending().await,
    }
}

fn deliver(peers: &mut BTreeMap<PhoneKey, Peer>, datagram: &Datagram, road: Road) {
    let Ok(contents) = datagram.contents.as_slice().try_into() else {
        return;
    };
    let input = Input::Receive(
        Instant::now(),
        Receive {
            proto: Protocol::Udp,
            source: datagram.from,
            destination: datagram.to,
            contents,
        },
    );
    let path = Some(Path {
        from: datagram.from,
        to: datagram.to,
    });
    let accepting = peers
        .iter()
        .find_map(|(key, peer)| peer.rtc.accepts(&input).then_some(*key));
    // A phone starts to encrypt before `accepts` knows its address, and would only try again a
    // second later.
    let recipient = accepting.or_else(|| {
        peers
            .iter()
            .find_map(|(key, peer)| (peer.proven == path).then_some(*key))
    });
    if let Some(peer) = recipient.and_then(|key| peers.get_mut(&key)) {
        peer.proven = path;
        if is_encrypted(&datagram.contents) {
            peer.road = road;
        }
        // A datagram that makes no sense is not a reason to lose the phone.
        let _ = peer.rtc.handle_input(input);
    }
}

/// Where DTLS stands among what shares its port, as RFC 9443 says.
fn is_encrypted(datagram: &[u8]) -> bool {
    matches!(datagram.first(), Some(20..=63))
}

#[derive(Debug, thiserror::Error)]
enum PeerError {
    #[error("the description cannot be read")]
    Description,
    #[error("a phone could reach neither this computer nor the relay")]
    NoAddress,
    #[error("the channel did not open in time")]
    NeverOpened,
    #[error("the connection was lost")]
    Lost,
    #[error(transparent)]
    Rtc(#[from] RtcError),
}

impl Peer {
    fn answer(
        sdp: &str,
        roads: &Roads,
        relay: Option<&Relay>,
    ) -> Result<(Self, String), PeerError> {
        if roads.open.is_empty() && relay.is_none() {
            return Err(PeerError::NoAddress);
        }
        let offer = SdpOffer::from_sdp_string(sdp).map_err(|_| PeerError::Description)?;
        let now = Instant::now();
        let mut config = RtcConfig::new();
        config.set_max_stun_rto(CHECK);
        let mut rtc = config.build(now);
        for (at, _) in roads.open.values() {
            if let Ok(candidate) = Candidate::host(*at, "udp") {
                rtc.add_local_candidate(candidate);
            }
        }
        if let Some(at) = relay.map(|relay| relay.address)
            && let Ok(candidate) = Candidate::relayed(at, at, "udp")
        {
            rtc.add_local_candidate(candidate);
        }
        let answer = rtc.sdp_api().accept_offer(offer)?.to_sdp_string();
        let peer = Self {
            rtc,
            stage: Stage::Opening {
                until: now + roads.reach.patience,
            },
            proven: None,
            road: Road::Direct,
            seat_channel: None,
            shown: None,
            standings_channel: None,
            told: None,
            menu_channel: None,
            menu: None,
        };
        Ok((peer, answer))
    }

    /// Does everything there is to do now, and returns when there will be more.
    fn settle(
        &mut self,
        key: PhoneKey,
        shared: &Shared,
        roads: &Roads,
    ) -> Result<Instant, PeerError> {
        self.show_seat(key, shared)?;
        self.tell_standings(shared)?;
        self.show_menu(shared)?;
        loop {
            match self.rtc.poll_output()? {
                Output::Timeout(at) => {
                    if !self.rtc.is_alive() {
                        return Err(PeerError::Lost);
                    }
                    return match self.stage {
                        Stage::Opening { until } if Instant::now() > until => {
                            Err(PeerError::NeverOpened)
                        }
                        Stage::Opening { until } => Ok(at.min(until)),
                        Stage::Open => Ok(at),
                    };
                }
                Output::Transmit(datagram) => roads.send(datagram),
                Output::Event(event) => self.react(event, key, shared)?,
            }
        }
    }

    fn react(&mut self, event: Event, key: PhoneKey, shared: &Shared) -> Result<(), PeerError> {
        let now = Instant::now();
        match event {
            Event::ChannelOpen(id, label) => match label.as_str() {
                DRIVE => {
                    self.stage = Stage::Open;
                    info!("a phone joined");
                    let phone = Phone {
                        input: PhoneInput::default(),
                        heard: now,
                        seat: Seat::Waiting,
                        road: self.road,
                    };
                    shared.lock().phones.insert(key, phone);
                }
                SEAT => {
                    self.seat_channel = Some(id);
                    self.show_seat(key, shared)?;
                }
                STANDINGS => {
                    self.standings_channel = Some(id);
                    self.tell_standings(shared)?;
                }
                MENU => {
                    self.menu_channel = Some(id);
                    self.show_menu(shared)?;
                }
                _ => {}
            },
            Event::ChannelData(message) if Some(message.id) == self.menu_channel => {
                if let Ok(Ask::Start) = serde_json::from_slice(&message.data) {
                    shared.ask_start();
                }
            }
            Event::ChannelData(message) => {
                if let Ok(packet) = DrivePacket::decode(&message.data) {
                    shared.receive(key, packet, self.road, now);
                }
            }
            Event::ChannelClose(_)
            | Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                return Err(PeerError::Lost);
            }
            _ => {}
        }
        Ok(())
    }

    fn tell_standings(&mut self, shared: &Shared) -> Result<(), PeerError> {
        let Some(id) = self.standings_channel else {
            return Ok(());
        };
        let standings = shared.lock().standings.clone();
        if self.told.as_ref() == Some(&standings) {
            return Ok(());
        }
        if let Some(mut channel) = self.rtc.channel(id)
            && let Ok(text) = serde_json::to_vec(&*standings)
            && channel.write(false, &text)?
        {
            self.told = Some(standings);
        }
        Ok(())
    }

    fn show_menu(&mut self, shared: &Shared) -> Result<(), PeerError> {
        let menu = shared.lock().start.menu();
        if self.menu == Some(menu) {
            return Ok(());
        }
        let channel = self.menu_channel.and_then(|id| self.rtc.channel(id));
        if let Some(mut channel) = channel
            && let Ok(text) = serde_json::to_vec(&menu)
            && channel.write(false, &text)?
        {
            self.menu = Some(menu);
        }
        Ok(())
    }

    fn show_seat(&mut self, key: PhoneKey, shared: &Shared) -> Result<(), PeerError> {
        let seat = shared.lock().phones.get(&key).map(|phone| phone.seat);
        if seat == self.shown {
            return Ok(());
        }
        let channel = self.seat_channel.and_then(|id| self.rtc.channel(id));
        if let (Some(seat), Some(mut channel)) = (seat, channel)
            && let Ok(text) = serde_json::to_vec(&seat)
            && channel.write(false, &text)?
        {
            self.shown = Some(seat);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_does_not_tell_the_road() {
        for first in [20, 22, 63] {
            assert!(is_encrypted(&[first, 0]));
        }
        for first in [0, 1, 19, 64] {
            assert!(!is_encrypted(&[first, 0]));
        }
        assert!(!is_encrypted(&[]));
    }
}
