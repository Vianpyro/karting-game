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
/// Seconds before a box that was taken is there again.
pub(crate) const REFILL: f32 = 4.0;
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
        let within = |tick: Tick, seconds| tick <= now.after(seconds);
        let slot = match slot {
            Slot::Empty | Slot::Holding(_) => true,
            Slot::Drawing { until } => within(until, DRAWING),
        };
        slot && within(bubble_until, BUBBLE)
            && brick.is_none_or(
                |Brick {
                     spot,
                     offset,
                     lands,
                 }| {
                    spot.distance.is_finite()
                        && track.has(spot.way)
                        && offset.is_finite()
                        && within(lands, FLIGHT)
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
            Slot::Holding(item) => digest.word(2 + item as u32),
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
        let place = self.ranking().iter().position(|kart| *kart == id);
        let last = (self.karts.len() - 1) as f32;
        let rank = match place {
            Some(place) if last > 0.0 => place as f32 / last,
            _ => 0.5,
        };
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
            Motion::Rolling | Motion::Drifting { .. } | Motion::Settling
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
