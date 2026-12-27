//! The servers behind the front, and which one gets what.

use std::net::SocketAddr;
use std::time::Duration;

use protocol::pairing::ServerNumber;
use tokio::time::Instant;

use super::frame::{Announcement, Place};

/// A server that announces nothing for this long has stopped.
const SILENCE: Duration = Duration::from_secs(4);

#[derive(Debug, Default)]
pub(super) struct Servers(Vec<Server>);

#[derive(Debug)]
struct Server {
    address: SocketAddr,
    is: Announcement,
    heard: Instant,
}

impl Server {
    fn door(&self) -> SocketAddr {
        (self.address.ip(), self.is.door).into()
    }
}

impl Servers {
    /// Takes note of a server, and tells it its place among the others.
    pub(super) fn hear(&mut self, address: SocketAddr, is: Announcement, now: Instant) -> Place {
        self.0
            .retain(|s| s.address != address && now.duration_since(s.heard) < SILENCE);
        self.0.push(Server {
            address,
            is,
            heard: now,
        });
        self.0.sort_by_key(|s| s.is.since);
        match self.0.last() {
            Some(newest) if newest.address != address => Place::Leaving {
                newest: newest.door(),
            },
            _ => Place::Newest {
                elders: self.0.iter().rev().skip(1).map(Server::door).collect(),
            },
        }
    }

    pub(super) fn has(&self, address: SocketAddr) -> bool {
        self.0.iter().any(|s| s.address == address)
    }

    /// Where a QUIC packet goes. The newest server takes those that name none.
    pub(super) fn find(&self, number: Option<ServerNumber>) -> Option<SocketAddr> {
        let named = self.0.iter().find(|s| Some(s.is.number) == number);
        named.or(self.0.last()).map(|s| s.address)
    }

    /// Those of the phones name no server, and each server knows its own.
    pub(super) fn all(&self) -> impl Iterator<Item = SocketAddr> {
        self.0.iter().map(|s| s.address)
    }

    /// Where the newest server delivers the page.
    pub(super) fn web(&self) -> Option<SocketAddr> {
        let newest = self.0.last()?;
        Some((newest.address.ip(), newest.is.web).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn announcement(id: u8, since: u64) -> Announcement {
        Announcement {
            number: ServerNumber::new([id; 2]),
            since,
            web: 8080,
            door: 9000,
        }
    }

    fn address(id: u8) -> SocketAddr {
        ([10, 0, 0, id], 53_281).into()
    }

    fn door(id: u8) -> SocketAddr {
        ([10, 0, 0, id], 9000).into()
    }

    #[test]
    fn the_last_server_to_start_gets_what_is_new() {
        let (mut servers, now) = (Servers::default(), Instant::now());
        assert_eq!(servers.find(None), None);
        assert_eq!(servers.web(), None);
        let alone = servers.hear(address(1), announcement(1, 5), now);
        assert_eq!(alone, Place::Newest { elders: Vec::new() });
        let elders = vec![door(1)];
        let newest = servers.hear(address(2), announcement(2, 6), now);
        assert_eq!(newest, Place::Newest { elders });
        let newest = door(2);
        let old = servers.hear(address(1), announcement(1, 5), now);
        assert_eq!(old, Place::Leaving { newest });

        assert_eq!(servers.web(), Some(([10, 0, 0, 2], 8080).into()));
        let find = |id| servers.find(Some(ServerNumber::new([id; 2])));
        assert_eq!(find(1), Some(address(1)));
        assert_eq!(find(2), Some(address(2)));
        assert_eq!(find(3), Some(address(2)));
        assert_eq!(servers.find(None), Some(address(2)));
        assert_eq!(servers.all().count(), 2);
        assert!(servers.has(address(1)) && !servers.has(address(3)));
    }

    #[test]
    fn an_old_server_takes_over_when_the_new_one_stops() {
        let (mut servers, now) = (Servers::default(), Instant::now());
        servers.hear(address(2), announcement(2, 6), now);
        let later = now + SILENCE;
        let place = servers.hear(address(1), announcement(1, 5), later);
        assert_eq!(place, Place::Newest { elders: Vec::new() });
        assert_eq!(servers.find(None), Some(address(1)));
    }
}
