use std::cmp::Reverse;

use crate::StationId;

/// Who races next among the viewers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextPlayers {
    /// Those who raced most leave their place to those who wait.
    Rotate,
    /// Everyone stays. Free places are still given.
    Keep,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Rotation {
    /// Those who stay, then those who are called.
    pub(crate) seated: Vec<StationId>,
    /// To put at the end of the queue, in this order.
    pub(crate) leaving: Vec<StationId>,
}

/// `seated` is in the order they were called, with their races since then.
pub(crate) fn rotate(
    seated: &[(StationId, u32)],
    waiting: &[StationId],
    places: usize,
    next: NextPlayers,
) -> Rotation {
    let extra = seated.len().saturating_sub(places);
    let filled = places.saturating_sub(seated.len()).min(waiting.len());
    let raced = seated.iter().filter(|(_, races)| *races > 0).count();
    let replaced = match next {
        NextPlayers::Keep => 0,
        NextPlayers::Rotate => (waiting.len() - filled).min(raced.saturating_sub(extra)),
    };
    let mut order = seated.to_vec();
    order.sort_by_key(|(_, races)| Reverse(*races));
    let leaving: Vec<_> = order.iter().take(extra + replaced).map(|s| s.0).collect();
    let staying = seated.iter().map(|s| s.0).filter(|s| !leaving.contains(s));
    let called = waiting.iter().copied().take(filled + replaced);
    Rotation {
        seated: staying.chain(called).collect(),
        leaving,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use proptest::prelude::*;

    use super::*;

    fn ids(range: std::ops::Range<u32>) -> Vec<StationId> {
        range.map(StationId).collect()
    }

    /// Viewers from 0 on are seated, with these races. Those from 100 on wait.
    fn play(races: &[u32], waiting: u32, places: usize, next: NextPlayers) -> [Vec<u32>; 2] {
        let seated: Vec<_> = (0..).map(StationId).zip(races.iter().copied()).collect();
        let Rotation { seated, leaving } = rotate(&seated, &ids(100..100 + waiting), places, next);
        [seated, leaving].map(|ids| ids.into_iter().map(|id| id.0).collect())
    }

    #[test]
    fn nobody_moves_with_enough_places() {
        let [seated, leaving] = play(&[1; 5], 0, 6, NextPlayers::Rotate);
        assert_eq!(seated, [0, 1, 2, 3, 4]);
        assert!(leaving.is_empty());
    }

    #[test]
    fn those_who_raced_most_leave_first() {
        let [seated, leaving] = play(&[1, 3, 2, 1, 1, 1], 2, 6, NextPlayers::Rotate);
        assert_eq!(leaving, [1, 2]);
        assert_eq!(seated, [0, 3, 4, 5, 100, 101]);
    }

    #[test]
    fn a_whole_batch_changes() {
        for waiting in [6, 14] {
            let [seated, leaving] = play(&[1; 6], waiting, 6, NextPlayers::Rotate);
            assert_eq!(leaving, [0, 1, 2, 3, 4, 5]);
            assert_eq!(seated, [100, 101, 102, 103, 104, 105]);
        }
    }

    #[test]
    fn free_places_are_filled_before_anyone_leaves() {
        let [seated, leaving] = play(&[1; 4], 3, 6, NextPlayers::Rotate);
        assert_eq!(leaving, [0]);
        assert_eq!(seated, [1, 2, 3, 100, 101, 102]);
    }

    #[test]
    fn who_has_not_raced_yet_stays() {
        let [seated, leaving] = play(&[0; 6], 3, 6, NextPlayers::Rotate);
        assert_eq!(seated, [0, 1, 2, 3, 4, 5]);
        assert!(leaving.is_empty());
    }

    #[test]
    fn the_same_players_race_again() {
        let [seated, leaving] = play(&[1; 4], 3, 6, NextPlayers::Keep);
        assert_eq!(seated, [0, 1, 2, 3, 100, 101]);
        assert!(leaving.is_empty());
    }

    #[test]
    fn fewer_places_send_viewers_back() {
        let [seated, leaving] = play(&[1, 2, 1], 0, 2, NextPlayers::Keep);
        assert_eq!(leaving, [1]);
        assert_eq!(seated, [0, 2]);
        let [seated, leaving] = play(&[1, 2, 1], 1, 2, NextPlayers::Rotate);
        assert_eq!(leaving, [1, 0]);
        assert_eq!(seated, [2, 100]);
    }

    proptest! {
        #[test]
        fn everyone_is_seated_once_before_anyone_is_seated_twice(
            places in 1..=10_usize,
            viewers in 1..=40_u32,
        ) {
            let mut waiting = ids(0..viewers);
            let mut seated: Vec<(StationId, u32)> = Vec::new();
            let mut calls: HashMap<StationId, u32> = HashMap::new();
            for _ in 0..30 {
                let next = rotate(&seated, &waiting, places, NextPlayers::Rotate);
                let called: Vec<_> = next.seated.iter().filter(|id| waiting.contains(id)).collect();
                waiting.retain(|id| !called.contains(&id));
                for id in called {
                    let before = calls.entry(*id).or_default();
                    *before += 1;
                    let before = *before - 1;
                    let fewer = |id| calls.get(id).copied().unwrap_or_default() < before;
                    prop_assert!(!waiting.iter().any(fewer));
                }
                waiting.extend(next.leaving);
                let races = |id| seated.iter().find(|(s, _)| *s == id).map_or(0, |(_, r)| *r);
                seated = next.seated.iter().map(|id| (*id, races(*id) + 1)).collect();
                prop_assert!(seated.len() <= places);
                let mut all: Vec<_> = seated.iter().map(|(id, _)| *id).collect();
                all.extend(&waiting);
                all.sort_unstable();
                prop_assert_eq!(all, ids(0..viewers));
            }
        }
    }
}
