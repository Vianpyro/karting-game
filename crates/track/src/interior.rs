//! The room of the house around a track, which hides that there is nothing further.

use glam::{Vec2, Vec3, Vec3Swizzles};
use serde::Deserialize;

use crate::decor::Paint;
use crate::track::{Track, TrackError};
use crate::{FLOOR, HEADROOM, VERGE};

/// Of a room of the house, from its first cell.
const FURTHEST: f32 = 1_200.0;
const LARGEST: f32 = 1_000.0;
const HIGHEST: f32 = 200.0;
/// Of openings and lamps together.
const MOST: usize = 64;
/// What an opening needs around it.
const MARGIN: f32 = 1.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoomSide {
    North,
    East,
    South,
    West,
}

impl RoomSide {
    pub const ALL: [Self; 4] = [Self::North, Self::East, Self::South, Self::West];

    /// Towards the room.
    pub fn inwards(self) -> Vec2 {
        match self {
            Self::North => Vec2::Y,
            Self::East => Vec2::NEG_X,
            Self::South => Vec2::NEG_Y,
            Self::West => Vec2::X,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpeningKind {
    /// Daylight comes in there.
    Window,
    Door,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Opening {
    pub kind: OpeningKind,
    pub wall: RoomSide,
    /// Its middle along the wall, towards the east or the south.
    pub at: f32,
    pub width: f32,
    /// Heights above the floor.
    pub from: f32,
    pub to: f32,
}

/// Which light a lamp gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tint {
    Warm,
    Cold,
}

/// Lit by night.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Light {
    /// East, height above the floor and south.
    pub at: [f32; 3],
    /// Of the globe around it.
    pub radius: f32,
    /// What a surface one metre away gets.
    pub power: f32,
    pub tint: Tint,
}

impl Light {
    pub fn position(&self) -> Vec3 {
        Vec3::from(self.at) + Vec3::Y * FLOOR
    }
}

/// Four walls, a ceiling and the floor.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interior {
    /// Its corner in the north-west, towards the east and the south.
    pub from: [f32; 2],
    /// Its corner in the south-east.
    pub to: [f32; 2],
    pub height: f32,
    pub paper: Paint,
    #[serde(default)]
    pub openings: Vec<Opening>,
    #[serde(default)]
    pub lights: Vec<Light>,
}

impl Interior {
    /// Costs nothing to check, unlike the roads.
    pub(crate) fn check_size(&self) -> Result<(), TrackError> {
        let sides = Vec2::from(self.to) - Vec2::from(self.from);
        let is_near = |corner: [f32; 2]| corner.iter().all(|metres| metres.abs() <= FURTHEST);
        let is_sound = is_near(self.from)
            && is_near(self.to)
            && sides.min_element() > 0.0
            && sides.max_element() <= LARGEST
            && (0.0..=HIGHEST).contains(&self.height)
            && self.openings.len() + self.lights.len() <= MOST;
        if is_sound {
            Ok(())
        } else {
            Err(TrackError::Room)
        }
    }

    pub(crate) fn check(&self, track: &Track) -> Result<(), TrackError> {
        let mut roads = std::iter::once(track.samples()).chain(track.forks());
        let is_around = roads.all(|road| {
            road.iter().all(|s| {
                let sides = [-1.0, 1.0].map(|side| s.across(side * (s.half_width + VERGE)));
                let top = sides[0].y.max(sides[1].y) + HEADROOM;
                self.holds(sides.map(|side| side.xz()), top)
            })
        });
        let are_apart = |a: &Opening, b: &Opening| {
            a.wall != b.wall || (a.at - b.at).abs() >= (a.width + b.width) / 2.0
        };
        let openings = &self.openings;
        let fit = openings.iter().enumerate().all(|(i, opening)| {
            let [start, end] = self.ends(opening.wall);
            let half = opening.width / 2.0 + MARGIN;
            opening.width > 0.0
                && start + half <= opening.at
                && opening.at <= end - half
                && 0.0 <= opening.from
                && opening.from < opening.to
                && opening.to <= self.height - MARGIN
                && openings[..i].iter().all(|other| are_apart(opening, other))
        });
        let shine = self.lights.iter().all(|light| {
            let at = light.position();
            self.holds([at.xz()], at.y)
                && light.at[1] >= 0.0
                && (0.0..=5.0).contains(&light.radius)
                && (0.0..=10_000.0).contains(&light.power)
        });
        if is_around && fit && shine {
            Ok(())
        } else {
            Err(TrackError::Room)
        }
    }

    /// Where a wall starts and ends, along itself.
    pub fn ends(&self, wall: RoomSide) -> [f32; 2] {
        let axis = match wall {
            RoomSide::North | RoomSide::South => 0,
            RoomSide::East | RoomSide::West => 1,
        };
        [self.from[axis], self.to[axis]]
    }

    /// The place of a wall across itself.
    pub fn place(&self, wall: RoomSide) -> f32 {
        match wall {
            RoomSide::North => self.from[1],
            RoomSide::East => self.to[0],
            RoomSide::South => self.to[1],
            RoomSide::West => self.from[0],
        }
    }

    pub fn ceiling(&self) -> f32 {
        FLOOR + self.height
    }

    /// How far a point of the room is from the walls or the ceiling, this way.
    pub fn exit(&self, from: Vec3, way: Vec3) -> f32 {
        let ([west, north], [east, south]) = (self.from, self.to);
        let low = Vec3::new(west, FLOOR, north);
        let high = Vec3::new(east, self.ceiling(), south);
        // A way along a wall never meets it.
        let sides = ((low - from) / way).max((high - from) / way);
        sides.min_element()
    }

    pub(crate) fn holds<const N: usize>(&self, points: [Vec2; N], top: f32) -> bool {
        let (from, to) = (Vec2::from(self.from), Vec2::from(self.to));
        let is_inside = |at: &Vec2| at.cmpge(from).all() && at.cmple(to).all();
        top <= self.ceiling() && points.iter().all(is_inside)
    }
}
