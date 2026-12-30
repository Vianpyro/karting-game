//! What karts find in the boxes of the road. Everything here follows from the state of the race, the
//! draws included, so that a station finds what the server decides.

use glam::Vec3;
use input::Throw;
use serde::{Deserialize, Serialize};
use track::{Spot, Track};

use crate::fingerprint::Digest;
use crate::kart::{Kart, Motion};
use crate::race::{KartId, Race};
use crate::time::Tick;

/// Between the middle of a kart and what it reaches, in metres.
const REACH: f32 = 1.5;
/// Seconds before a box that was taken is there again, soon enough for whoever comes last.
const REFILL: f32 = 1.0;
/// Seconds between a box and what comes out of it.
pub const DRAWING: f32 = 1.2;
/// Seconds of the boost of a wind-up key.
const WOUND: f32 = 1.4;
/// Seconds before a bubble pops by itself.
pub const BUBBLE: f32 = 10.0;
/// Seconds without driving after a hit.
pub const SPIN: f32 = 1.0;
/// Seconds without another hit after that.
const PROTECTION: f32 = 2.0;
/// Seconds that a brick thrown ahead stays in the air.
const FLIGHT: f32 = 1.0;
/// How far it goes, in metres. A kart at full speed stays behind it.
const THROW: f32 = 45.0;
/// How high it goes above the road.
const ARC: f32 = 2.6;
/// How far behind its kart a brick is dropped.
const BEHIND: f32 = 2.4;
/// No time of a state is further than this, in seconds. The ones above may get shorter without making
/// older tapes impossible.
pub(crate) const LONGEST: f32 = 60.0;
/// Half of the height of a brick.
pub const BRICK: f32 = 0.3;
/// Seconds during which a brick that lies there spares whoever threw it.
const SPARED: f32 = 2.0;

/// Whether the boxes of a track are there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Items {
    #[default]
    Out,
    PutAway,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    /// A short boost.
    Key,
    /// Spins out the kart that meets it.
    Brick,
    /// Takes one hit in place of its kart.
    Bubble,
}

impl Item {
    pub const ALL: [Self; 3] = [Self::Key, Self::Brick, Self::Bubble];

    /// `rank` goes from 0.0 for the first kart to 1.0 for the last one, and `chance` too.
    fn drawn(rank: f32, chance: f32) -> Self {
        let odds = [1.0 + 4.0 * rank, 3.0 - rank, 2.0 - rank];
        let mut left = chance * odds.iter().sum::<f32>();
        let drawn = Self::ALL.into_iter().zip(odds).find(|(_, odds)| {
            left -= odds;
            left < 0.0
        });
        drawn.map_or(Self::Bubble, |(item, _)| item)
    }
}

/// From 0.0 for the first kart to 1.0 for the last one, and halfway for a kart alone.
fn rank(ahead: usize, karts: usize) -> f32 {
    match karts {
        ..=1 => 0.5,
        _ => ahead as f32 / (karts - 1) as f32,
    }
}

/// A kart has one thing at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slot {
    #[default]
    Empty,
    Drawing {
        until: Tick,
    },
    Holding(Item),
}

/// On the road, or on its way there.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Brick {
    /// Where it lies in the end.
    pub spot: Spot,
    /// To the right of the middle of the road.
    pub offset: f32,
    pub lands: Tick,
}

impl Brick {
    /// It follows the road, even where the road turns, so that no wall stops it.
    pub fn position(&self, track: &Track, seconds_left: f32) -> Vec3 {
        let left = (seconds_left / FLIGHT).clamp(0.0, 1.0);
        let road = track.at(Spot {
            distance: self.spot.distance - THROW * left,
            ..self.spot
        });
        road.across(self.offset) + road.up() * (BRICK + 4.0 * ARC * left * (1.0 - left))
    }

    fn at(&self, track: &Track, now: Tick) -> Vec3 {
        self.position(track, self.lands.seconds_since(now))
    }
}

/// What a kart has from the boxes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Bag {
    pub slot: Slot,
    pub bubble_until: Tick,
    /// The last one it threw, until someone meets it.
    pub brick: Option<Brick>,
}

impl Bag {
    pub(crate) fn is_possible(&self, now: Tick, track: &Track) -> bool {
        let Self {
            slot,
            bubble_until,
            brick,
        } = *self;
        let is_near = |tick: Tick| tick <= now.after(LONGEST);
        let slot = match slot {
            Slot::Empty | Slot::Holding(_) => true,
            Slot::Drawing { until } => is_near(until),
        };
        slot && is_near(bubble_until)
            && brick.is_none_or(
                |Brick {
                     spot,
                     offset,
                     lands,
                 }| {
                    spot.distance.is_finite()
                        && track.has(spot.way)
                        && offset.is_finite()
                        && is_near(lands)
                },
            )
    }

    /// An empty bag adds nothing, which keeps the fingerprints of races without items.
    pub(crate) fn digest(&self, digest: &mut Digest) {
        let Self {
            slot,
            bubble_until,
            brick,
        } = *self;
        match slot {
            Slot::Empty => {}
            Slot::Drawing { until } => {
                digest.word(1);
                digest.word(until.0);
            }
            Slot::Holding(item) => {
                digest.word(2);
                digest.word(item as u32);
            }
        }
        if bubble_until > Tick::default() {
            digest.word(bubble_until.0);
        }
        if let Some(Brick {
            spot,
            offset,
            lands,
        }) = brick
        {
            digest.spot(spot);
            digest.float(offset);
            digest.word(lands.0);
        }
    }
}

impl Race {
    /// Once all the karts have moved. `asked` is what each of them wanted to throw.
    pub(crate) fn play_items(&mut self, asked: &[Option<Throw>]) {
        let now = self.tick;
        for (index, asked) in asked.iter().enumerate() {
            let id = KartId(index);
            match self.karts[index].bag.slot {
                Slot::Drawing { until } if until <= now => {
                    self.karts[index].bag.slot = Slot::Holding(self.draw(id));
                }
                Slot::Drawing { .. } => {}
                Slot::Holding(item) => {
                    if let Some(throw) = asked
                        && self.karts[index].can_play()
                    {
                        self.karts[index].play(item, *throw, &self.track, now);
                    }
                }
                Slot::Empty => self.open_box(id),
            }
        }
        self.meet_bricks();
    }

    fn draw(&self, id: KartId) -> Item {
        let ahead = self
            .ranking()
            .iter()
            .take_while(|kart| **kart != id)
            .count();
        let rank = rank(ahead, self.karts.len());
        let mut digest = Digest::new();
        digest.word(self.tick.0);
        digest.word(id.0 as u32);
        // The grid is drawn for each race.
        for place in self.entrants().places() {
            digest.word(*place as u32);
        }
        Item::drawn(rank, digest.share())
    }

    fn open_box(&mut self, id: KartId) {
        let (now, kart) = (self.tick, &mut self.karts[id.0]);
        if !kart.is_solid() || kart.finished.is_some() {
            return;
        }
        let mut boxes = self.boxes.iter_mut().zip(self.track.item_boxes());
        let near =
            boxes.find(|(back, place)| **back <= now && place.distance(kart.body.position) < REACH);
        if let Some((back, _)) = near {
            *back = now.after(REFILL);
            let until = now.after(DRAWING);
            kart.bag.slot = Slot::Drawing { until };
        }
    }

    fn meet_bricks(&mut self) {
        let now = self.tick;
        for thrower in 0..self.karts.len() {
            let Some(brick) = self.karts[thrower].bag.brick else {
                continue;
            };
            let at = brick.at(&self.track, now);
            let is_spared = |kart: usize| kart == thrower && now < brick.lands.after(SPARED);
            let met = self.karts.iter_mut().enumerate().find(|(index, kart)| {
                !is_spared(*index)
                    && kart.can_be_hit(now)
                    && kart.body.position.distance(at) < REACH
            });
            if let Some((_, kart)) = met {
                kart.take_hit(now);
                self.karts[thrower].bag.brick = None;
            } else if brick.lands <= now && !self.track.has_ground(brick.spot) {
                self.karts[thrower].bag.brick = None;
            }
        }
    }

    /// Whether each box of the track is there, in their order. None are in a race without items.
    pub fn boxes(&self) -> impl Iterator<Item = bool> {
        self.boxes.iter().map(|back| *back <= self.tick)
    }
}

impl Kart {
    fn is_driven(&self) -> bool {
        matches!(
            self.motion,
            Motion::Rolling | Motion::Drifting { .. } | Motion::Settling | Motion::Landing
        )
    }

    fn can_play(&self) -> bool {
        self.is_driven() || matches!(self.motion, Motion::Airborne { .. })
    }

    /// Pushed aside by nothing for a while after a hit, or once put back on the road.
    fn can_be_hit(&self, now: Tick) -> bool {
        self.is_driven() && self.protected_until <= now
    }

    pub fn has_bubble(&self, now: Tick) -> bool {
        now < self.bag.bubble_until
    }

    fn take_hit(&mut self, now: Tick) {
        if self.has_bubble(now) {
            self.bag.bubble_until = now;
            return;
        }
        let until = now.after(SPIN);
        self.motion = Motion::SpunOut { until };
        self.steered = None;
        self.boost_until = now;
        self.protected_until = until.after(PROTECTION);
    }

    fn play(&mut self, item: Item, throw: Throw, track: &Track, now: Tick) {
        self.bag.slot = Slot::Empty;
        match item {
            Item::Key => self.boost(WOUND, now),
            Item::Bubble => self.bag.bubble_until = now.after(BUBBLE),
            Item::Brick => {
                let here = track.place(self.body.position, self.progress.spot());
                let (gone, lands) = match throw {
                    Throw::Forward => (THROW, now.after(FLIGHT)),
                    Throw::Backward => (-BEHIND, now),
                };
                let spot = track.further(here.spot(), gone);
                let room = track.at(spot).half_width - BRICK;
                self.bag.brick = Some(Brick {
                    spot,
                    offset: here.offset.clamp(-room, room),
                    lands,
                });
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Arc;

    use input::DriveInput;

    use super::*;
    use crate::race::GridSize;
    use crate::tuning::Tuning;

    const STEPS: u32 = crate::TICKS_PER_SECOND;

    /// On a straight of the house, and moving.
    fn race(karts: usize) -> Race {
        let house = include_str!("../../../tracks/house.toml");
        let track = Arc::new(Track::parse(house).unwrap());
        let grid = GridSize::new(karts).unwrap();
        let mut race = Race::new(track, grid, Tuning::default(), Items::Out);
        while race.clock() < 2.0 {
            drive(&mut race, 1);
        }
        race
    }

    fn drive(race: &mut Race, ticks: u32) {
        ask(race, ticks, |_| None);
    }

    fn ask(race: &mut Race, ticks: u32, item: impl Fn(usize) -> Option<Throw>) {
        for _ in 0..ticks {
            race.step(|id| DriveInput {
                pedal: input::Pedal::Accelerate,
                item: item(id.index()),
                ..DriveInput::default()
            });
        }
    }

    fn give(race: &mut Race, kart: usize, item: Item) {
        race.karts[kart].bag.slot = Slot::Holding(item);
    }

    fn is_spun_out(race: &Race, kart: usize) -> bool {
        matches!(race.karts[kart].motion, Motion::SpunOut { .. })
    }

    /// A brick that lies under a kart, thrown by another.
    fn lay(race: &mut Race, thrower: usize, under: usize) {
        let spot = race.karts[under].progress.spot();
        let here = race.track.place(race.karts[under].body.position, spot);
        race.karts[thrower].bag.brick = Some(Brick {
            spot: here.spot(),
            offset: here.offset,
            lands: race.tick,
        });
    }

    #[test]
    fn a_box_gives_one_thing_and_comes_back() {
        let mut race = race(1);
        race.karts[0].body.position = race.track.item_boxes()[0];
        race.play_items(&[None]);
        let Slot::Drawing { until } = race.karts[0].bag.slot else {
            panic!("nothing is drawn");
        };
        assert_eq!(until, race.tick.after(DRAWING));
        assert_eq!(race.boxes().filter(|there| !there).count(), 1);
        drive(&mut race, 1);
        assert_eq!(race.karts[0].bag.slot, Slot::Drawing { until });
        drive(&mut race, (DRAWING * STEPS as f32) as u32 + 1);
        assert!(matches!(race.karts[0].bag.slot, Slot::Holding(_)));
        drive(&mut race, (REFILL * STEPS as f32) as u32);
        assert!(race.boxes().all(|there| there));
    }

    #[test]
    fn boxes_that_are_put_away_give_nothing() {
        let race = race(1);
        let grid = race.entrants().clone();
        let mut race = Race::new(race.track.clone(), grid, Tuning::default(), Items::PutAway);
        race.karts[0].motion = Motion::Rolling;
        race.karts[0].body.position = race.track.item_boxes()[0];
        race.play_items(&[None]);
        assert_eq!(race.karts[0].bag, Bag::default());
        assert_eq!(race.boxes().count(), 0);
        assert_eq!(race.items(), Items::PutAway);
    }

    #[test]
    fn a_kart_that_waits_or_has_finished_opens_no_box() {
        let motion = Motion::Respawning { until: Tick(9_999) };
        for (motion, finished) in [(motion, None), (Motion::Rolling, Some(Tick(1)))] {
            let mut race = race(1);
            race.karts[0].body.position = race.track.item_boxes()[0];
            race.karts[0].motion = motion;
            race.karts[0].finished = finished;
            race.play_items(&[None]);
            assert_eq!(race.karts[0].bag.slot, Slot::Empty, "{motion:?}");
        }
    }

    #[test]
    fn a_rank_goes_from_the_first_kart_to_the_last() {
        assert_eq!([0, 1, 2].map(|ahead| rank(ahead, 3)), [0.0, 0.5, 1.0]);
        assert_eq!(rank(1, 2), 1.0);
        assert_eq!(rank(0, 1), 0.5);
    }

    #[test]
    fn the_kart_behind_draws_more_keys_in_a_race() {
        let mut race = race(2);
        let ranking = race.ranking();
        let mut keys = [0; 2];
        for tick in 0..600 {
            race.tick = Tick(tick);
            for (count, kart) in keys.iter_mut().zip(&ranking) {
                *count += u32::from(race.draw(*kart) == Item::Key);
            }
        }
        assert!(keys[1] > 2 * keys[0], "{keys:?}");
    }

    #[test]
    fn a_key_boosts_its_kart() {
        let mut race = race(1);
        give(&mut race, 0, Item::Key);
        ask(&mut race, 1, |_| Some(Throw::Forward));
        assert_eq!(race.karts[0].bag.slot, Slot::Empty);
        assert!(race.karts[0].is_boosted(race.tick));
    }

    #[test]
    fn a_brick_spins_out_whoever_meets_it_once() {
        let mut race = race(2);
        lay(&mut race, 0, 1);
        drive(&mut race, 1);
        assert!(is_spun_out(&race, 1));
        assert_eq!(race.karts[0].bag.brick, None);
        drive(&mut race, (SPIN * STEPS as f32) as u32 + 2);
        assert!(!is_spun_out(&race, 1));
        lay(&mut race, 0, 1);
        drive(&mut race, 1);
        assert!(!is_spun_out(&race, 1), "it was hit a moment ago");
    }

    #[test]
    fn a_kart_that_was_hit_slows_down_until_it_drives_again() {
        let mut race = race(2);
        lay(&mut race, 0, 1);
        drive(&mut race, 1);
        let before = race.karts[1].body.velocity.length();
        assert!(before > 5.0);
        assert!(race.forces(KartId(1), DriveInput::default()).is_some());
        drive(&mut race, STEPS / 2);
        assert!(is_spun_out(&race, 1));
        let left = race.karts[1].body.velocity.length() / before;
        assert!((0.2..0.5).contains(&left), "{left}");
    }

    #[test]
    fn a_kart_that_does_not_drive_meets_no_brick_and_throws_nothing() {
        let mut race = race(2);
        let motions = [
            (Motion::OnGrid { pressed: None }, false),
            (Motion::Airborne { left: 5.0.into() }, true),
            (Motion::Rolling, true),
        ];
        for (motion, plays) in motions {
            race.karts[1].motion = motion;
            lay(&mut race, 0, 1);
            race.meet_bricks();
            assert_eq!(is_spun_out(&race, 1), motion == Motion::Rolling);
            race.karts[1].motion = motion;
            give(&mut race, 1, Item::Key);
            race.play_items(&[None, Some(Throw::Forward)]);
            let is_played = race.karts[1].bag.slot == Slot::Empty;
            assert_eq!(is_played, plays, "{motion:?}");
        }
    }

    #[test]
    fn a_brick_falls_where_there_is_no_road_once_it_lands() {
        let stairs = Track::parse(include_str!("../../../tracks/stairs.toml")).unwrap();
        let spots = (0..stairs.length() as u32).map(|metres| Spot::from(metres as f32));
        let hole = spots.clone().find(|spot| !stairs.has_ground(*spot));
        let road = spots.skip(20).find(|spot| stairs.has_ground(*spot));
        let grid = GridSize::new(1).unwrap();
        let mut race = Race::new(Arc::new(stairs), grid, Tuning::default(), Items::Out);
        for (spot, seconds, stays) in [(hole, 0.5, true), (hole, 0.0, false), (road, 0.0, true)] {
            race.karts[0].bag.brick = Some(Brick {
                spot: spot.unwrap(),
                offset: 0.0,
                lands: race.tick.after(seconds),
            });
            race.meet_bricks();
            assert_eq!(race.karts[0].bag.brick.is_some(), stays, "{spot:?}");
        }
    }

    #[test]
    fn a_brick_thrown_from_the_verge_lands_on_the_road() {
        let mut race = race(1);
        let road = race.track.at(race.karts[0].progress.spot());
        race.karts[0].body.position = road.across(road.half_width + 1.0);
        let track = race.track.clone();
        race.karts[0].play(Item::Brick, Throw::Backward, &track, race.tick);
        let brick = race.karts[0].bag.brick.unwrap();
        let room = track.at(brick.spot).half_width - brick.offset;
        assert!((room - BRICK).abs() < 1e-4, "{room}");
    }

    #[test]
    fn a_state_has_the_boxes_of_its_track() {
        let race = race(1);
        let (grid, count) = (GridSize::new(1).unwrap(), race.boxes().count());
        let mut state = race.snapshot();
        let check = |state: &crate::Snapshot, count| state.check(grid, count, &race.track).is_ok();
        assert!(check(&state, count) && !check(&state, count + 1));
        state.boxes[0] = race.tick.after(LONGEST);
        assert!(check(&state, count));
        state.boxes[0] = race.tick.after(LONGEST + 1.0);
        assert!(!check(&state, count));
    }

    #[test]
    fn a_bubble_takes_the_hit() {
        let mut race = race(2);
        give(&mut race, 1, Item::Bubble);
        ask(&mut race, 1, |kart| (kart == 1).then_some(Throw::Forward));
        assert!(race.karts[1].has_bubble(race.tick));
        lay(&mut race, 0, 1);
        drive(&mut race, 1);
        assert!(!is_spun_out(&race, 1) && !race.karts[1].has_bubble(race.tick));
        assert_eq!(race.karts[0].bag.brick, None);
    }

    #[test]
    fn a_brick_spares_its_thrower_for_a_moment() {
        let mut race = race(1);
        lay(&mut race, 0, 0);
        race.meet_bricks();
        assert!(!is_spun_out(&race, 0));
        let brick = race.karts[0].bag.brick.as_mut().unwrap();
        brick.lands = Tick(race.tick.0 - (SPARED * STEPS as f32) as u32);
        race.meet_bricks();
        assert!(is_spun_out(&race, 0));
    }

    #[test]
    fn a_brick_goes_ahead_or_stays_behind() {
        for (throw, gone, left) in [
            (Throw::Forward, THROW, FLIGHT),
            (Throw::Backward, -BEHIND, 0.0),
        ] {
            let mut race = race(1);
            give(&mut race, 0, Item::Brick);
            ask(&mut race, 1, |_| Some(throw));
            let brick = race.karts[0].bag.brick.unwrap();
            let from = race.karts[0].progress.distance;
            assert!((brick.spot.distance - from - gone).abs() < 0.5, "{throw:?}");
            assert!((brick.lands.seconds_since(race.tick) - left).abs() < 0.02);
            let start = brick.position(&race.track, left);
            let kart = race.karts[0].body.position;
            assert!(start.distance(kart) < BEHIND + 1.0, "{throw:?}");
        }
    }

    #[test]
    fn a_brick_flies_in_an_arc_above_the_road() {
        let race = race(1);
        let brick = Brick {
            spot: 80.0.into(),
            offset: 1.0,
            lands: race.tick,
        };
        for (left, height) in [
            (1.0, 0.0),
            (0.75, 0.75),
            (0.5, 1.0),
            (0.25, 0.75),
            (0.0, 0.0),
        ] {
            let road = race.track.at(Spot::from(80.0 - THROW * left));
            let above = brick.position(&race.track, left * FLIGHT) - road.across(1.0);
            let expected = BRICK + ARC * height;
            assert!(
                (above.dot(road.up()) - expected).abs() < 1e-3,
                "{left} {above}"
            );
        }
    }

    #[test]
    fn the_last_karts_draw_more_keys() {
        let keys = |rank: f32| {
            let drawn = (0..100).map(|n| Item::drawn(rank, n as f32 / 100.0));
            drawn.filter(|item| *item == Item::Key).count()
        };
        assert!(keys(1.0) > 2 * keys(0.0));
        let bubbles = (0..80).filter(|n| Item::drawn(1.0, *n as f32 / 80.0) == Item::Bubble);
        assert_eq!(bubbles.count(), 10);
        for item in Item::ALL {
            assert!((0..100).any(|n| Item::drawn(0.0, n as f32 / 100.0) == item));
        }
        assert_eq!(Item::drawn(0.5, 1.0), Item::Bubble);
    }

    #[test]
    fn only_a_bag_that_can_exist_is_possible() {
        let race = race(1);
        let (now, track) = (race.tick, &race.track);
        let brick = |distance, offset, way, seconds| Bag {
            brick: Some(Brick {
                spot: Spot { distance, way },
                offset,
                lands: now.after(seconds),
            }),
            ..Bag::default()
        };
        let drawing = |seconds| Bag {
            slot: Slot::Drawing {
                until: now.after(seconds),
            },
            ..Bag::default()
        };
        let bubble = |seconds| Bag {
            bubble_until: now.after(seconds),
            ..Bag::default()
        };
        let lap = track::Way::Lap;
        for bag in [
            Bag::default(),
            brick(5.0, 0.0, lap, LONGEST),
            drawing(LONGEST),
            bubble(LONGEST),
        ] {
            assert!(bag.is_possible(now, track), "{bag:?}");
        }
        for bag in [
            brick(f32::NAN, 0.0, lap, 0.0),
            brick(5.0, f32::INFINITY, lap, 0.0),
            brick(5.0, 0.0, track::Way::Fork(200), 0.0),
            brick(5.0, 0.0, lap, LONGEST + 1.0),
            drawing(LONGEST + 1.0),
            bubble(LONGEST + 1.0),
        ] {
            assert!(!bag.is_possible(now, track), "{bag:?}");
        }
    }

    #[test]
    fn what_a_kart_holds_changes_the_fingerprint() {
        let mut race = race(1);
        let mut seen = vec![race.fingerprint()];
        for item in Item::ALL {
            give(&mut race, 0, item);
            seen.push(race.fingerprint());
        }
        for seconds in [1.0, 2.0] {
            race.karts[0].bag.bubble_until = race.tick.after(seconds);
            seen.push(race.fingerprint());
        }
        lay(&mut race, 0, 0);
        seen.push(race.fingerprint());
        for (n, one) in seen.iter().enumerate() {
            assert!(!seen[..n].contains(one), "{n}");
        }
    }
}
