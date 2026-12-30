use std::sync::Arc;

use bots::Styles;
use sim::{Event, Grid, GridSize, Race, TICKS_PER_SECOND, Tuning};
use track::{GRID_PLACES, Track};

/// Seconds of driving before anything is shown.
const SETTLED: u32 = 5;
/// Between two karts when they are put on the road, in metres.
const GAP: f32 = 6.0;

/// A race of bots already under way. The same seed always gives the same one.
#[derive(Clone, Debug)]
pub(crate) struct Demo {
    race: Race,
    styles: Styles,
}

impl Demo {
    pub(crate) fn drawn(track: Arc<Track>, seed: u16) -> Self {
        let places = places(&track, seed);
        let mut demo = Self {
            race: Race::new(
                track,
                Grid::filled([], GridSize::FULL),
                Tuning::default(),
                sim::Items::PutAway,
            ),
            styles: Styles::drawn(seed),
        };
        let countdown = -demo.race.clock() * TICKS_PER_SECOND as f32;
        for _ in 0..countdown as u32 {
            demo.step();
        }
        for (kart, place) in GridSize::FULL.karts().zip(places) {
            demo.race.place(kart, place);
        }
        for _ in 0..SETTLED * TICKS_PER_SECOND {
            demo.step();
        }
        demo
    }

    /// What bots would make of this race.
    pub(crate) fn from(race: Race) -> Self {
        Self {
            race,
            styles: Styles::of_the_grid(),
        }
    }

    pub(crate) fn race(&self) -> &Race {
        &self.race
    }

    pub(crate) fn step(&mut self) -> Vec<Event> {
        let inputs = self.styles.complete(&self.race, &[]);
        self.race.step(|kart| inputs[kart.index()])
    }
}

/// Along the lap, in any order, never closer than the gap.
fn places(track: &Track, seed: u16) -> [f32; GRID_PLACES] {
    let mut state = u64::from(seed);
    let free = track.length() - GAP * GRID_PLACES as f32;
    let drawn: [f32; GRID_PLACES] = std::array::from_fn(|_| draw(&mut state) * free);
    std::array::from_fn(|kart| {
        let before = |other: usize| (drawn[other], other) < (drawn[kart], kart);
        let ahead_of = (0..GRID_PLACES).filter(|other| before(*other)).count();
        drawn[kart] + GAP * ahead_of as f32
    })
}

/// From 0.0 to 1.0, by SplitMix64.
fn draw(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut bits = *state;
    bits = (bits ^ bits >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    bits = (bits ^ bits >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((bits ^ bits >> 31) >> 40) as f32 / (1 << 24) as f32
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn house() -> Track {
        Track::parse(include_str!("../../../tracks/house.toml")).unwrap()
    }

    #[test]
    fn karts_begin_apart_all_along_the_lap() {
        let track = house();
        let mut thirds = [0; 3];
        for seed in 0..200 {
            let mut places = places(&track, seed);
            places.sort_by(f32::total_cmp);
            for pair in places.windows(2) {
                assert!(pair[1] - pair[0] >= GAP - 1e-3);
            }
            let around = places[0] + track.length() - places[GRID_PLACES - 1];
            assert!(places[0] >= 0.0 && around >= GAP - 1e-3);
            for place in places {
                thirds[(place / track.length() * 3.0) as usize] += 1;
            }
        }
        assert!(thirds.iter().all(|count| *count > 550), "{thirds:?}");
    }

    #[test]
    fn a_seed_always_gives_the_same_race_under_way() {
        let track = Arc::new(house());
        let state = |seed| Demo::drawn(track.clone(), seed).race.fingerprint();
        assert_eq!(state(7), state(7));
        assert_ne!(state(7), state(8));
        let demo = Demo::drawn(track.clone(), 7);
        assert!(demo.race.clock() >= SETTLED as f32, "the start is shown");
        let slow = demo
            .race
            .karts()
            .filter(|(_, kart)| kart.body().speed() < 5.0);
        assert!(slow.count() <= 1);
    }
}
