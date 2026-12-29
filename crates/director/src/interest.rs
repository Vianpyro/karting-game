use sim::{Event, KartEvent, Race};
use track::GRID_PLACES;

use crate::rules::*;

/// One value for each place of the grid.
pub(crate) type Each = [f32; GRID_PLACES];

/// What the events of a tick are worth, for each kart.
pub(crate) fn of_events(events: &[Event]) -> Each {
    let mut worth = [0.0; GRID_PLACES];
    for event in events {
        match *event {
            Event::Contact { karts, .. } => {
                for kart in karts {
                    worth[kart.index()] += CONTACT;
                }
            }
            Event::Kart(kart, event) => {
                worth[kart.index()] += match event {
                    KartEvent::Fell | KartEvent::PutBack => FALL,
                    KartEvent::Struck(_) => CONTACT,
                    KartEvent::Boosted(_) => BOOST,
                    KartEvent::DriftStarted(_) => DRIFT,
                    KartEvent::LeftGround => JUMP,
                    KartEvent::DriftEnded(_)
                    | KartEvent::Landed
                    | KartEvent::Returned
                    | KartEvent::Lap(_)
                    | KartEvent::Finished => 0.0,
                };
            }
        }
    }
    worth
}

/// What overtaking is worth between two states of a race, whatever the laps.
pub(crate) fn of_overtaking(before: &Race, after: &Race) -> Each {
    let length = after.track().length();
    let along = |race: &Race| -> Vec<f32> {
        let karts = race.karts();
        karts.map(|(_, kart)| kart.progress().distance).collect()
    };
    let (before, after) = (along(before), along(after));
    let is_behind = |a: f32, b: f32| a != b && (b - a).rem_euclid(length) < DUEL;
    let mut worth = [0.0; GRID_PLACES];
    for (a, b) in (0..after.len()).flat_map(|a| (0..after.len()).map(move |b| (a, b))) {
        if is_behind(before[a], before[b]) && is_behind(after[b], after[a]) {
            worth[a] += OVERTAKING;
            worth[b] += OVERTAKEN;
        }
    }
    worth
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use glam::Vec3;

    use super::*;
    use crate::tests::{at_rest, kart};

    fn overtaking(before: [f32; 2], after: [f32; 2]) -> [f32; 2] {
        let worth = of_overtaking(&at_rest(&before), &at_rest(&after));
        [worth[0], worth[1]]
    }

    #[test]
    fn overtaking_counts_twice_as_much_as_being_overtaken() {
        assert_eq!(overtaking([100.0, 105.0], [112.0, 110.0]), [1.0, 0.5]);
        assert_eq!(overtaking([105.0, 100.0], [110.0, 112.0]), [0.5, 1.0]);
        // On both sides of the start line.
        assert_eq!(overtaking([-5.0, -2.0], [4.0, 1.0]), [1.0, 0.5]);
    }

    #[test]
    fn karts_that_keep_their_order_or_are_far_apart_overtake_nobody() {
        assert_eq!(overtaking([100.0, 105.0], [110.0, 112.0]), [0.0, 0.0]);
        assert_eq!(overtaking([100.0, 130.0], [140.0, 132.0]), [0.0, 0.0]);
        assert_eq!(overtaking([100.0, 105.0], [140.0, 110.0]), [0.0, 0.0]);
    }

    #[test]
    fn what_happens_in_a_tick_adds_up_for_each_kart() {
        let [first, second] = [0, 1].map(kart);
        let worth = of_events(&[
            Event::Kart(first, KartEvent::LeftGround),
            Event::Kart(first, KartEvent::Fell),
            Event::Kart(second, KartEvent::Landed),
            Event::Contact {
                karts: [first, second],
                normal: Vec3::X,
                speed: 5.0,
            },
        ]);
        assert!((worth[0] - 1.8).abs() < 1e-6);
        assert!((worth[1] - 0.6).abs() < 1e-6);
        assert_eq!(worth[2..], [0.0; GRID_PLACES - 2]);
    }
}
