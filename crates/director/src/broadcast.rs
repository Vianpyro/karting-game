use std::collections::VecDeque;

use input::Acceleration;
use sim::{KartId, Race, Tick};

use crate::demo::Demo;
use crate::rules::*;
use crate::{ANYONE, Clear, Cutting, Future, Moment, Shot, Subjects};

/// What a shot is judged on, in ticks.
const AHEAD: usize = 2 + MOMENTS * STRIDE;
/// Ticks foreseen in each tick of the race, since all of them at once would make a frame late.
const HASTE: usize = 9;
/// Ticks until an outlook gives way to the next one, which starts from the race as it is by then.
const LIFE: usize = AHEAD.div_ceil(HASTE - 2);

/// Films a race that others drive. What they are going to do is unknown, so bots go on from where
/// the race is, again and again.
pub struct Broadcast {
    outlook: VecDeque<Moment>,
    /// Replaces the outlook once it goes far enough.
    draft: Future,
    cutting: Option<Cutting>,
}

impl Broadcast {
    pub fn new(race: &Race) -> Self {
        Self {
            outlook: VecDeque::new(),
            draft: foresee(race),
            cutting: None,
        }
    }

    /// None for the first half second, until enough is foreseen.
    pub fn shot(&self) -> Option<Shot> {
        self.cutting.as_ref().map(|cutting| cutting.shot)
    }

    /// Follows each tick of the race. The players who still race are filmed first, a little more when
    /// they accelerate by hand, then the bots.
    pub fn follow(
        &mut self,
        race: &Race,
        players: &[(KartId, Acceleration)],
        is_clear: impl Clear,
    ) {
        let now = race.tick();
        let age = now.since(self.draft.moments[0].race.tick());
        if !(0..=AHEAD as i64).contains(&age) {
            // The server moved the race.
            self.draft = foresee(race);
        }
        (0..HASTE).for_each(|_| self.draft.grow());
        let ahead = self.draft.demo.race().tick().since(now);
        if ahead >= (AHEAD + LIFE) as i64 {
            self.outlook = std::mem::replace(&mut self.draft, foresee(race)).moments;
        }
        if now.count().is_multiple_of(BEAT) && self.shows(now) {
            self.outlook[1].race.clone_from(race);
            let subjects = subjects(race, players);
            match &mut self.cutting {
                Some(cutting) => cutting.beat(&self.outlook, subjects, &is_clear),
                None => self.cutting = Cutting::begin(&self.outlook, subjects, &is_clear),
            }
        }
    }

    /// Whether the outlook tells what comes after this tick, once the ones before are forgotten.
    fn shows(&mut self, now: Tick) -> bool {
        while let [_, next, ..] = self.outlook.make_contiguous()
            && next.race.tick() < now
        {
            self.outlook.pop_front();
        }
        self.outlook.len() >= AHEAD && self.outlook[1].race.tick() == now
    }
}

fn foresee(race: &Race) -> Future {
    Future::from(Demo::from(race.clone()))
}

/// Whoever finishes is still filmed for a moment.
fn subjects(race: &Race, players: &[(KartId, Acceleration)]) -> Subjects {
    let mut racing = [0.0; ANYONE.len()];
    for (id, kart) in race.karts() {
        let finished = kart.finished();
        let is_racing = finished.is_none_or(|at| race.tick().seconds_since(at) < LINGER);
        racing[id.index()] = f32::from(is_racing);
    }
    let mut playing = [0.0; ANYONE.len()];
    for (kart, acceleration) in players {
        let favour = match acceleration {
            Acceleration::Automatic => 1.0,
            Acceleration::Manual => BY_HAND,
        };
        playing[kart.index()] = favour * racing[kart.index()];
    }
    let some = |subjects: Subjects| subjects.iter().any(|one| *one > 0.0).then_some(subjects);
    some(playing).or(some(racing)).unwrap_or(ANYONE)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::time::{Duration, Instant};

    use glam::Vec3;
    use sim::{GridSize, TICKS_PER_SECOND, Tuning};

    use super::*;
    use crate::tests::{house, kart};

    const CLEAR: fn(Vec3, Vec3) -> bool = |_, _| true;

    fn step(race: &mut Race) {
        let inputs = bots::complete(race, &[]);
        race.step(|kart| inputs[kart.index()]);
    }

    /// Under way for this many seconds.
    fn race(karts: usize, seconds: u32) -> Race {
        let grid = GridSize::new(karts).unwrap();
        let mut race = Race::new(house(), grid, Tuning::default());
        (0..seconds * TICKS_PER_SECOND).for_each(|_| step(&mut race));
        race
    }

    #[test]
    fn players_are_filmed_until_they_finish_then_the_bots() {
        let mut race = race(4, 10);
        let players = [
            (kart(1), Acceleration::Automatic),
            (kart(2), Acceleration::Manual),
        ];
        assert_eq!(subjects(&race, &players)[..4], [0.0, 1.0, BY_HAND, 0.0]);
        assert_eq!(subjects(&race, &[])[..4], [1.0; 4]);
        let mut left = Vec::new();
        while race.karts().any(|(_, kart)| kart.finished().is_none()) {
            step(&mut race);
            let now = subjects(&race, &players);
            if left.last() != Some(&now) {
                left.push(now);
            }
        }
        (0..3 * TICKS_PER_SECOND).for_each(|_| step(&mut race));
        assert_eq!(subjects(&race, &players), ANYONE);
        let only_players = |now: &Subjects| now[0] + now[3] == 0.0;
        let bots_begin = left.iter().position(|now| !only_players(now));
        let (before, after) = left.split_at(bots_begin.unwrap_or(left.len()));
        assert!(before.len() > 1, "one of them finishes first");
        assert!(
            after
                .iter()
                .all(|now| now[1] + now[2] == 0.0 || *now == ANYONE)
        );
    }

    #[test]
    fn a_race_is_filmed_after_half_a_second_and_without_a_long_tick() {
        let mut race = race(10, 8);
        let mut broadcast = Broadcast::new(&race);
        let players = [(kart(3), Acceleration::Automatic)];
        let (mut shots, mut ages) = (Vec::new(), Vec::new());
        let (mut spent, mut most) = (Duration::ZERO, 0);
        let mut foreseen = None;
        const WATCHED: u32 = 30 * TICKS_PER_SECOND;
        for tick in 1..=WATCHED {
            step(&mut race);
            let before = broadcast.draft.moments.len();
            let begun = Instant::now();
            broadcast.follow(&race, &players, CLEAR);
            spent += begun.elapsed();
            let grown = broadcast.draft.moments.len().saturating_sub(before);
            most = most.max(grown);
            if !broadcast.outlook.is_empty() {
                foreseen.get_or_insert(tick);
            }
            match broadcast.shot() {
                None => assert!(tick <= LIFE as u32 + BEAT, "nothing at {tick}"),
                Some(shot) => {
                    assert_eq!(shot.kart, kart(3));
                    if shots.last() != Some(&shot) {
                        shots.push(shot);
                    }
                    ages.push(race.tick().seconds_since(shot.since));
                }
            }
        }
        println!("{:?} a tick, {} shots", spent / WATCHED, shots.len());
        assert!(most <= HASTE);
        assert!(foreseen.is_some_and(|tick| tick <= 62), "{foreseen:?}");
        assert!((4..=13).contains(&shots.len()), "{}", shots.len());
        assert!(ages.into_iter().fold(0.0, f32::max) <= LONGEST + 0.6);
    }

    #[test]
    fn a_race_that_the_server_moved_is_filmed_again() {
        let mut race = race(3, 8);
        let mut broadcast = Broadcast::new(&race);
        let follow = |race: &mut Race, broadcast: &mut Broadcast| {
            for _ in 0..2 * TICKS_PER_SECOND {
                step(race);
                broadcast.follow(race, &[], CLEAR);
            }
            broadcast.outlook[1].race.tick().since(race.tick())
        };
        let earlier = race.clone();
        assert!(follow(&mut race, &mut broadcast) > -i64::from(BEAT));
        let mut race = earlier;
        assert!(follow(&mut race, &mut broadcast).abs() < i64::from(BEAT));
        (0..5 * TICKS_PER_SECOND).for_each(|_| step(&mut race));
        assert!(follow(&mut race, &mut broadcast).abs() < i64::from(BEAT));
        assert!(broadcast.shot().is_some());
    }
}
