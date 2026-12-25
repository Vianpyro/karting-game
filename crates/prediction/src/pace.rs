/// States heard before the pace is chosen again, half a second of them.
const WINDOW: usize = 30;
/// Inputs reach the server at least this many ticks before it needs them.
const WANTED: i64 = 2;
const PER_TICK: f64 = 0.01;
/// Fast enough to catch up during the countdown.
const MOST: f64 = 0.1;

/// Steers the clock of a station from how early its inputs reach the server.
#[derive(Debug, Default)]
pub(super) struct Pace {
    heard: usize,
    least: Option<i64>,
    /// Added to the speed of real time.
    correction: f64,
}

impl Pace {
    pub(super) fn speed(&self) -> f64 {
        1.0 + self.correction
    }

    /// `early` is the number of ticks of input that the server had in hand.
    pub(super) fn hear(&mut self, early: i64) {
        // The worst moment decides, so that jitter and losses are paid for by a little delay.
        let least = self.least.map_or(early, |least| least.min(early));
        self.heard += 1;
        if self.heard < WINDOW && early >= 0 {
            self.least = Some(least);
            return;
        }
        self.correction = ((WANTED - least) as f64 * PER_TICK).clamp(-MOST, MOST);
        self.heard = 0;
        self.least = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// In percent of real time.
    fn after(early: impl IntoIterator<Item = i64>) -> i64 {
        let mut pace = Pace::default();
        early.into_iter().for_each(|early| pace.hear(early));
        (pace.speed() * 100.0).round() as i64
    }

    #[test]
    fn the_worst_moment_of_a_window_decides() {
        assert_eq!(after([]), 100);
        assert_eq!(after([9; WINDOW - 1]), 100);
        assert_eq!(after([WANTED; WINDOW]), 100);
        assert_eq!(after([9; WINDOW]), 93);
        assert_eq!(after((0..WINDOW as i64).map(|i| 9 - i % 9)), 101);
        assert_eq!(after([9; WINDOW].into_iter().chain([1; WINDOW])), 101);
    }

    #[test]
    fn a_late_station_hurries_at_once_within_limits() {
        assert_eq!(after([5, -1]), 103);
        assert_eq!(after([-500]), 110);
        assert_eq!(after([500; WINDOW]), 90);
    }
}
