//! Films a race. It is simulated a few seconds ahead of what is shown, so the camera is there
//! before something happens. A race of bots happens as foreseen, and one with players is foreseen
//! again and again. Nothing here keeps a clock, and the same race always gives the same shots.

mod broadcast;
mod demo;
mod interest;
mod prospect;
mod rules;
mod view;

use std::collections::VecDeque;
use std::sync::Arc;

use glam::Vec3;
use sim::{KartId, Race, TICKS_PER_SECOND, Tick};
use track::{GRID_PLACES, Track};

use demo::Demo;
use interest::{Each, of_events, of_overtaking};
use prospect::Prospects;
use rules::*;

pub use broadcast::Broadcast;
pub use view::{Mount, Stand, View, middle};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub view: View,
    pub kart: KartId,
    pub since: Tick,
}

/// One tick of the race.
struct Moment {
    race: Race,
    /// What the events of this tick are worth, for each kart.
    actions: Each,
}

/// The race as it is shown, and what comes after.
struct Future {
    /// At its last tick.
    demo: Demo,
    /// The first one was shown just before.
    moments: VecDeque<Moment>,
}

/// Seconds that each kart and each look were seen, which are forgotten little by little.
#[derive(Default)]
struct Memory {
    karts: Each,
    looks: [f32; View::LOOKS],
}

pub struct Film {
    future: Future,
    cutting: Cutting,
}

/// The shot, and what decides when it ends.
struct Cutting {
    memory: Memory,
    /// How well each kart is seen in the shot, from 0.0 to 1.0.
    seen: Each,
    shot: Shot,
}

/// How many times its worth a shot counts when it follows each kart. No shot follows one at 0.0.
type Subjects = Each;

const ANYONE: Subjects = [1.0; GRID_PLACES];

/// Whether nothing stands between two points. The second one may be inside something.
pub trait Clear: Fn(Vec3, Vec3) -> bool {}

impl<F: Fn(Vec3, Vec3) -> bool> Clear for F {}

impl Film {
    pub fn new(track: Arc<Track>, seed: u16, is_clear: impl Clear) -> Self {
        let mut future = Future::of(Demo::drawn(track, seed));
        loop {
            if let Some(cutting) = Cutting::begin(&future.moments, ANYONE, &is_clear) {
                return Self { future, cutting };
            }
            future.step();
        }
    }

    /// The race as it is shown.
    pub fn race(&self) -> &Race {
        self.future.now()
    }

    /// One tick before [`Self::race`].
    pub fn previous(&self) -> &Race {
        &self.future.moments[0].race
    }

    pub fn shot(&self) -> Shot {
        self.cutting.shot
    }

    /// How well each kart is seen in the shot, from 0.0 to 1.0.
    pub fn seen(&self) -> &[f32] {
        &self.cutting.seen
    }

    pub fn step(&mut self, is_clear: impl Clear) {
        self.future.step();
        if self.race().tick().count().is_multiple_of(BEAT) {
            self.cutting.beat(&self.future.moments, ANYONE, &is_clear);
        }
    }

    /// Ends the shot, for one that shows what was seen least.
    pub fn cut(&mut self, is_clear: impl Clear) {
        let moments = &self.future.moments;
        self.cutting.decide(moments, ANYONE, Some(0.0), &is_clear);
    }
}

impl Cutting {
    /// None when nothing is worth a shot yet.
    fn begin(
        moments: &VecDeque<Moment>,
        subjects: Subjects,
        is_clear: &impl Clear,
    ) -> Option<Self> {
        let memory = Memory::default();
        let prospects = Prospects::of(moments, &memory);
        let (view, kart) = prospects.best(None, subjects, 0.0, is_clear)?;
        let since = moments[1].race.tick();
        Some(Self {
            seen: prospects.seen(view, kart, is_clear),
            shot: Shot { view, kart, since },
            memory,
        })
    }

    /// Every [`BEAT`].
    fn beat(&mut self, moments: &VecDeque<Moment>, subjects: Subjects, is_clear: &impl Clear) {
        self.memory.live(self.shot, &self.seen);
        let now = moments[1].race.tick();
        let price = price(now.seconds_since(self.shot.since));
        self.decide(moments, subjects, price, is_clear);
    }

    /// Goes on with the shot, or begins one that is worth this many times more.
    fn decide(
        &mut self,
        moments: &VecDeque<Moment>,
        subjects: Subjects,
        price: Option<f32>,
        is_clear: &impl Clear,
    ) {
        let prospects = Prospects::of(moments, &self.memory);
        let worth = prospects.following(self.shot.view, self.shot.kart, subjects, is_clear);
        let bar = if worth.is_lost() {
            Some(0.0)
        } else if subjects[self.shot.kart.index()] > 0.0 {
            price.map(|price| worth.total * price)
        } else {
            price.map(|_| 0.0)
        };
        let next = bar.and_then(|bar| prospects.best(Some(self.shot), subjects, bar, is_clear));
        if let Some((view, kart)) = next {
            let since = moments[1].race.tick();
            self.shot = Shot { view, kart, since };
        }
        self.seen = prospects.seen(self.shot.view, self.shot.kart, is_clear);
    }
}

impl Future {
    fn of(demo: Demo) -> Self {
        let mut future = Self::from(demo);
        while !future.is_enough() {
            future.grow();
        }
        future
    }

    /// Knows nothing yet of what comes after.
    fn from(demo: Demo) -> Self {
        let now = Moment {
            race: demo.race().clone(),
            actions: [0.0; GRID_PLACES],
        };
        Self {
            demo,
            moments: VecDeque::from([now]),
        }
    }

    /// Whether shots can be judged on it.
    fn is_enough(&self) -> bool {
        self.moments.len() >= 2 + MOMENTS * STRIDE
    }

    fn grow(&mut self) {
        let next = self.foresee();
        self.moments.push_back(next);
    }

    fn now(&self) -> &Race {
        &self.moments[1].race
    }

    fn step(&mut self) {
        self.grow();
        self.moments.pop_front();
    }

    fn foresee(&mut self) -> Moment {
        let events = self.demo.step();
        let race = self.demo.race();
        let mut actions = of_events(&events);
        // Rarely enough for two karts side by side not to overtake one another in every tick.
        if race.tick().count().is_multiple_of(BEAT)
            && let Some(before) = self.moments.len().checked_sub(BEAT as usize)
        {
            let overtaking = of_overtaking(&self.moments[before].race, race);
            for (action, worth) in actions.iter_mut().zip(overtaking) {
                *action += worth;
            }
        }
        Moment {
            race: race.clone(),
            actions,
        }
    }
}

impl Memory {
    /// Counts a beat of this shot.
    fn live(&mut self, shot: Shot, seen: &Each) {
        let elapsed = BEAT as f32 / TICKS_PER_SECOND as f32;
        for (kart, seen) in self.karts.iter_mut().zip(seen) {
            *kart += seen * elapsed;
        }
        self.looks[shot.view.look()] += elapsed;
        for seen in self.karts.iter_mut().chain(&mut self.looks) {
            *seen *= (-elapsed / FORGOTTEN).exp();
        }
    }
}

/// How many times more another shot must be worth to end one of this age. None when nothing may.
fn price(age: f32) -> Option<f32> {
    if age < SHORTEST {
        None
    } else if age >= LONGEST {
        Some(0.0)
    } else {
        Some(DEAREST_CUT.powf((LONGEST - age) / (LONGEST - SHORTEST)))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use sim::{GridSize, Tuning};

    use super::*;

    const HOUSE: &str = include_str!("../../../tracks/house.toml");
    const CLEAR: fn(Vec3, Vec3) -> bool = |_, _| true;

    pub(crate) fn house() -> Arc<Track> {
        Arc::new(Track::parse(HOUSE).unwrap())
    }

    /// Karts at rest on the road, this far from the start line.
    pub(crate) fn at_rest(places: &[f32]) -> Race {
        let grid = GridSize::new(places.len()).unwrap();
        let mut race = Race::new(house(), grid, Tuning::default(), sim::Items::PutAway);
        for (kart, place) in grid.karts().zip(places) {
            race.place(kart, *place);
        }
        race
    }

    pub(crate) fn kart(at: usize) -> KartId {
        GridSize::FULL.kart(at).unwrap()
    }

    #[test]
    fn a_cut_costs_less_and_less() {
        assert_eq!(price(2.4), None);
        assert_eq!(price(2.5), Some(DEAREST_CUT));
        assert!((price(5.25).unwrap() - DEAREST_CUT.sqrt()).abs() < 1e-3);
        assert_eq!(price(8.0), Some(0.0));
    }

    #[test]
    fn what_was_seen_is_forgotten_little_by_little() {
        let mut memory = Memory::default();
        let shot = Shot {
            view: View::Carried(Mount::Ahead),
            kart: kart(0),
            since: Tick::default(),
        };
        let mut seen = [0.0; GRID_PLACES];
        seen[0] = 0.5;
        memory.live(shot, &seen);
        let look = memory.looks[shot.view.look()];
        assert!((0.099..0.1).contains(&look));
        assert!((memory.karts[0] - 0.5 * look).abs() < 1e-6);
        assert_eq!(memory.looks.iter().filter(|seen| **seen > 0.0).count(), 1);
        for _ in 0..450 {
            memory.live(
                Shot {
                    kart: kart(1),
                    ..shot
                },
                &[0.0; GRID_PLACES],
            );
        }
        let left = memory.karts[0] / 0.05;
        assert!((left - (-1.0_f32).exp()).abs() < 0.01, "{left}");
    }

    #[test]
    fn the_race_shown_goes_on_tick_by_tick_far_behind_the_one_foreseen() {
        let mut film = Film::new(house(), 3, CLEAR);
        let mut alone = Demo::drawn(house(), 3);
        while alone.race().tick() < film.race().tick() {
            alone.step();
        }
        for _ in 0..300 {
            film.step(CLEAR);
            assert_eq!(film.previous().fingerprint(), alone.race().fingerprint());
            alone.step();
            assert_eq!(film.race().fingerprint(), alone.race().fingerprint());
            let ahead = film.future.demo.race().tick().since(film.race().tick());
            assert_eq!(ahead, 420);
        }
    }

    #[test]
    fn overtaking_is_foreseen() {
        let mut found = 0;
        for seed in 0..4 {
            let mut future = Future::of(Demo::drawn(house(), seed));
            for _ in 0..10 {
                found += overtaken(&future);
                (0..240).for_each(|_| future.step());
            }
        }
        assert!(found > 0, "nobody overtakes in these races");
    }

    fn overtaken(future: &Future) -> u32 {
        let ahead = future.demo.race().tick().count() / BEAT * BEAT;
        let last = future.moments.back().unwrap().race.tick().count();
        let at = |tick: u32| future.moments.len() - 1 - (last - tick) as usize;
        let mut found = 0;
        for tick in (0..30).map(|n| ahead - n * BEAT) {
            let [before, after] = [at(tick - BEAT), at(tick)].map(|at| &future.moments[at]);
            let worth = of_overtaking(&before.race, &after.race);
            for (action, worth) in after.actions.iter().zip(worth) {
                assert!(*action >= worth);
                found += u32::from(worth > 0.0);
            }
        }
        found
    }

    #[test]
    fn another_shot_is_chosen_at_once_when_asked() {
        let mut film = Film::new(house(), 2, CLEAR);
        let first = film.shot();
        (0..120).for_each(|_| film.step(CLEAR));
        assert_eq!(film.shot(), first, "it is too young to end");
        film.cut(CLEAR);
        let next = film.shot();
        assert_ne!((next.view, next.kart), (first.view, first.kart));
        assert_eq!(next.since, film.race().tick());
    }

    /// The share of what happened that was filmed, and the same by chance.
    fn filmed(seed: u16) -> [f32; 2] {
        let mut film = Film::new(house(), seed, CLEAR);
        let (mut filmed, mut happened, mut seen, mut ticks) = (0.0, 0.0, 0.0, 0.0);
        for _ in 0..40 * TICKS_PER_SECOND {
            film.step(CLEAR);
            let actions = film.future.moments[1].actions;
            let both = actions.iter().zip(film.seen());
            filmed += both.map(|(a, b)| a * b).sum::<f32>();
            happened += actions.iter().sum::<f32>();
            seen += film.seen().iter().sum::<f32>();
            ticks += GRID_PLACES as f32;
        }
        [filmed / happened, seen / ticks]
    }

    #[test]
    fn what_happens_is_filmed_more_than_what_does_not() {
        let races = [0, 1, 2, 3, 4, 5].map(|seed| std::thread::spawn(move || filmed(seed)));
        let races = races.map(|race| race.join().unwrap());
        let mean = |at: usize| races.iter().map(|race| race[at]).sum::<f32>() / 6.0;
        let (filmed, by_chance) = (mean(0), mean(1));
        assert!(
            filmed > 2.0 * by_chance,
            "{filmed:.2} against {by_chance:.2}"
        );
    }
}
