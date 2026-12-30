//! The landings and the stairs of a house, which are solid down to the floor.

use glam::Vec2;
use serde::Deserialize;

use crate::FLOOR;
use crate::decor::{COARSE, Paint, Room, around};
use crate::interior::RoomSide;
use crate::track::{Track, TrackError};

pub(crate) const MOST_STOREYS: usize = 32;
const COUNTS: std::ops::RangeInclusive<u8> = 2..=40;
const FURTHEST: f32 = 1_200.0;
const SMALLEST: f32 = 2.0;
const HIGHEST: f32 = 200.0;

/// Goes down this way to another height, which the next landing or the floor has.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stairs {
    pub down: RoomSide,
    pub to: f32,
    /// How many times one steps down.
    pub count: u8,
}

/// A landing, or stairs when it has some.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storey {
    /// Its corner in the north-west, towards the east and the south.
    pub from: [f32; 2],
    /// Its corner in the south-east.
    pub to: [f32; 2],
    /// Above the floor, at its highest.
    pub height: f32,
    /// Of the carpet on it.
    pub paint: Paint,
    pub stairs: Option<Stairs>,
    /// Its sides that have a banister.
    #[serde(default)]
    pub rails: Vec<RoomSide>,
}

/// A flat part of a storey.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tread {
    pub from: Vec2,
    pub to: Vec2,
    pub top: f32,
}

impl Tread {
    fn holds(&self, at: Vec2) -> bool {
        at.cmpge(self.from).all() && at.cmple(self.to).all()
    }

    pub(crate) fn room(&self) -> Room {
        Room {
            at: (self.from + self.to) / 2.0,
            ahead: Vec2::Y,
            half: (self.to - self.from) / 2.0,
            heights: [FLOOR, self.top],
        }
    }
}

impl Storey {
    fn is_sound(&self) -> bool {
        let is_near = |corner: [f32; 2]| corner.iter().all(|metres| metres.abs() <= FURTHEST);
        let sides = Vec2::from(self.to) - Vec2::from(self.from);
        is_near(self.from)
            && is_near(self.to)
            && sides.min_element() >= SMALLEST
            && (SMALLEST..=HIGHEST).contains(&self.height)
            && self.stairs.is_none_or(|stairs| {
                (0.0..self.height).contains(&stairs.to) && COUNTS.contains(&stairs.count)
            })
    }

    /// From the highest one to the lowest one.
    pub fn treads(&self) -> impl Iterator<Item = Tread> {
        let (from, to) = (Vec2::from(self.from), Vec2::from(self.to));
        // The last step down is onto what follows.
        let count = self.stairs.map_or(1, |stairs| stairs.count - 1);
        (0..count).map(move |n| {
            let Some(stairs) = self.stairs else {
                let top = FLOOR + self.height;
                return Tread { from, to, top };
            };
            let way = -stairs.down.inwards();
            let start = Vec2::select(way.cmpgt(Vec2::ZERO), from, to);
            let shares = [n, n + 1].map(|n| f32::from(n) / f32::from(count));
            let ends = shares.map(|share| start + way * (to - from) * share);
            let aside = (Vec2::ONE - way.abs()) * (to - from);
            // Along the stairs one of them is the start, and across them the whole width is added.
            let far = ends[1] + aside * Vec2::select(start.cmpeq(from), Vec2::ONE, Vec2::NEG_ONE);
            let down = f32::from(n + 1) / f32::from(stairs.count);
            Tread {
                from: ends[0].min(far),
                to: ends[0].max(far),
                top: FLOOR + self.height + (stairs.to - self.height) * down,
            }
        })
    }
}

/// Costs nothing to check, unlike the roads.
pub(crate) fn check_storeys(storeys: &[Storey]) -> Result<(), TrackError> {
    if storeys.len() > MOST_STOREYS {
        return Err(TrackError::StoreyCount(storeys.len()));
    }
    let wrong = storeys.iter().position(|storey| !storey.is_sound());
    wrong.map_or(Ok(()), |wrong| Err(TrackError::Storey(wrong)))
}

impl Track {
    pub fn storeys(&self) -> &[Storey] {
        &self.storeys
    }

    pub(crate) fn treads(&self) -> impl Iterator<Item = Tread> {
        self.storeys.iter().flat_map(Storey::treads)
    }

    /// Stays in the room and below the roads.
    pub(crate) fn raise(&mut self, storeys: Vec<Storey>) -> Result<(), TrackError> {
        let meets_road = |tread: &Tread| {
            let room = tread.room();
            let mut roads = std::iter::once(self.samples()).chain(self.forks());
            roads.any(|road| road.iter().step_by(COARSE).any(|s| room.meets(&around(s))))
        };
        let is_wrong = |storey: &Storey| {
            let is_outside = self.interior().is_some_and(|room| {
                !room.holds(
                    [storey.from.into(), storey.to.into()],
                    FLOOR + storey.height,
                )
            });
            is_outside || storey.treads().any(|tread| meets_road(&tread))
        };
        if let Some(wrong) = storeys.iter().position(is_wrong) {
            return Err(TrackError::Storey(wrong));
        }
        self.storeys = storeys;
        Ok(())
    }

    /// The height one stands at there, without furniture.
    pub fn ground(&self, at: Vec2) -> f32 {
        let treads = self.treads().filter(|tread| tread.holds(at));
        treads.map(|tread| tread.top).fold(FLOOR, f32::max)
    }
}
