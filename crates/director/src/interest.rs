use sim::{Event, KartEvent, Race};

use crate::rules::*;

/// Why a kart is worth watching now.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Interest {
    action: f32,
    /// Seconds, counted less when it is seen from far.
    seen: f32,
    /// Along the lap, at the last decision.
    distance: Option<f32>,
}

impl Interest {
    fn act(&mut self, worth: f32) {
        self.action = (self.action + worth).min(MOST_ACTION);
    }

    pub(crate) fn show(&mut self, seconds: f32) {
        self.seen += seconds;
    }

    pub(crate) fn fade(&mut self, elapsed: f32) {
        self.action *= (-elapsed / ACTION_FADES).exp();
        self.seen *= (-elapsed / FORGOTTEN).exp();
    }

    /// `nearest` is how far the closest kart is.
    pub(crate) fn worth(&self, nearest: f32) -> f32 {
        let fresh = (-self.seen / TIRES).exp();
        (PRESENCE + self.action + (-nearest / COMPANY).exp()) * fresh
    }
}

pub(crate) fn notice(karts: &mut [Interest], events: &[Event]) {
    for event in events {
        match *event {
            Event::Contact { karts: both, .. } => {
                for kart in both {
                    karts[kart.index()].act(CONTACT);
                }
            }
            Event::Kart(kart, event) => karts[kart.index()].act(match event {
                KartEvent::Fell => FALL,
                KartEvent::Boosted(_) => BOOST,
                KartEvent::DriftStarted(_) => DRIFT,
                KartEvent::LeftGround => JUMP,
                KartEvent::DriftEnded(_)
                | KartEvent::Landed
                | KartEvent::Returned
                | KartEvent::Lap(_)
                | KartEvent::Finished => 0.0,
            }),
        }
    }
}

/// Finds who overtook whom on the road since the last time, whatever the laps.
pub(crate) fn compare(karts: &mut [Interest], race: &Race) {
    let length = race.track().length();
    let now: Vec<_> = race.karts().map(|(_, k)| k.progress().distance).collect();
    let before: Vec<_> = karts.iter().map(|kart| kart.distance).collect();
    let gap = |from: f32, to: f32| (to - from).rem_euclid(length);
    for (a, b) in (0..now.len()).flat_map(|a| (0..now.len()).map(move |b| (a, b))) {
        let (Some(from), Some(to)) = (before[a], before[b]) else {
            continue;
        };
        let was_behind = (0.0..DUEL).contains(&gap(from, to)) && from != to;
        let is_ahead = (0.0..DUEL).contains(&gap(now[b], now[a])) && now[a] != now[b];
        if was_behind && is_ahead {
            karts[a].act(OVERTAKING);
            karts[b].act(OVERTAKEN);
        }
    }
    for (kart, distance) in karts.iter_mut().zip(now) {
        kart.distance = Some(distance);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::sync::Arc;

    use sim::{GridSize, KartId, Tuning};
    use track::Track;

    use super::*;

    const HOUSE: &str = include_str!("../../../tracks/house.toml");

    fn karts() -> [KartId; 2] {
        let grid = GridSize::new(2).unwrap();
        [0, 1].map(|kart| grid.kart(kart).unwrap())
    }

    /// What is noted when two karts go from some places to others.
    fn actions(before: [f32; 2], after: [f32; 2]) -> [f32; 2] {
        let track = Arc::new(Track::parse(HOUSE).unwrap());
        let mut race = Race::new(track, GridSize::new(2).unwrap(), Tuning::default());
        let mut interests = [Interest::default(); 2];
        for places in [before, after] {
            for (kart, place) in karts().into_iter().zip(places) {
                race.place(kart, place);
            }
            compare(&mut interests, &race);
        }
        interests.map(|kart| kart.action)
    }

    #[test]
    fn overtaking_counts_twice_as_much_as_being_overtaken() {
        assert_eq!(actions([100.0, 105.0], [112.0, 110.0]), [1.0, 0.5]);
        assert_eq!(actions([105.0, 100.0], [110.0, 112.0]), [0.5, 1.0]);
        // On both sides of the start line.
        assert_eq!(actions([-5.0, -2.0], [4.0, 1.0]), [1.0, 0.5]);
    }

    #[test]
    fn karts_that_keep_their_order_or_are_far_apart_overtake_nobody() {
        assert_eq!(actions([100.0, 105.0], [110.0, 112.0]), [0.0, 0.0]);
        assert_eq!(actions([100.0, 130.0], [140.0, 132.0]), [0.0, 0.0]);
        assert_eq!(actions([100.0, 105.0], [140.0, 110.0]), [0.0, 0.0]);
        assert_eq!(actions([100.0, 480.0], [110.0, 490.0]), [0.0, 0.0]);
    }

    #[test]
    fn what_happens_to_a_kart_adds_up_to_a_limit() {
        let mut interests = [Interest::default(); 2];
        let [first, _] = karts();
        notice(&mut interests, &[Event::Kart(first, KartEvent::LeftGround)]);
        assert_eq!(interests.map(|kart| kart.action), [0.2, 0.0]);
        let fell = Event::Kart(first, KartEvent::Fell);
        notice(&mut interests, &[fell]);
        assert!((interests[0].action - 1.2).abs() < 1e-6);
        notice(&mut interests, &[fell, fell]);
        assert_eq!(interests[0].action, 2.0);
    }

    #[test]
    fn a_kart_is_worth_more_with_others_and_less_once_seen() {
        let mut kart = Interest::default();
        assert_eq!(kart.worth(f32::INFINITY), 0.4);
        assert!((kart.worth(8.0) - 0.4 - (-1.0_f32).exp()).abs() < 1e-6);
        kart.show(2.5);
        assert!((kart.worth(0.0) - 1.4 * (-1.0_f32).exp()).abs() < 1e-6);
        kart.act(1.0);
        kart.fade(3.0);
        assert!((kart.action - (-1.0_f32).exp()).abs() < 1e-6);
        assert!((kart.seen - 2.5 * (-3.0_f32 / 45.0).exp()).abs() < 1e-6);
    }
}
