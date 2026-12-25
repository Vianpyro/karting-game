use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use tokio::time::Instant;

const WINDOW: Duration = Duration::from_secs(60);
/// A full house of phones and PCs that all reconnect a few times shares one address.
const PER_ADDRESS: u32 = 60;
const ADDRESSES: usize = 10_000;

/// Connections opened by each address during the last minute.
#[derive(Debug, Default)]
pub(super) struct Limits(Mutex<HashMap<IpAddr, (Instant, u32)>>);

impl Limits {
    pub(super) fn admit(&self, address: IpAddr, now: Instant) -> bool {
        let mut seen = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if seen.len() >= ADDRESSES {
            seen.retain(|_, (since, _)| now.duration_since(*since) < WINDOW);
        }
        if seen.len() >= ADDRESSES && !seen.contains_key(&address) {
            return false;
        }
        let (since, count) = seen.entry(address).or_insert((now, 0));
        if now.duration_since(*since) >= WINDOW {
            (*since, *count) = (now, 0);
        }
        *count = count.saturating_add(1);
        *count <= PER_ADDRESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(index: u32) -> IpAddr {
        IpAddr::V4(index.into())
    }

    #[test]
    fn an_address_waits_for_the_next_minute() {
        let limits = Limits::default();
        let start = Instant::now();
        assert!((0..PER_ADDRESS).all(|_| limits.admit(address(1), start)));
        assert!(!limits.admit(address(1), start + WINDOW / 2));
        assert!(limits.admit(address(2), start + WINDOW / 2));
        assert!(limits.admit(address(1), start + WINDOW));
    }

    #[test]
    fn the_table_does_not_grow_without_end() {
        let limits = Limits::default();
        let start = Instant::now();
        assert!((0..ADDRESSES as u32).all(|i| limits.admit(address(i), start)));
        assert!(!limits.admit(address(u32::MAX), start));
        assert!(limits.admit(address(5), start), "already known");
        assert!(limits.admit(address(u32::MAX), start + WINDOW));
    }
}
