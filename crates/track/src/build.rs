//! What lies on a road and what stands beside it.

use std::ops::Range;

use glam::Vec3;
use serde::Deserialize;

use crate::track::{Sample, Way};

/// Whether the map tells players about a road.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Visibility {
    #[default]
    Shown,
    Hidden,
}

/// Distances run from the start of the road.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ItemRow {
    pub(crate) distance: f32,
    pub(crate) boxes: u8,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct BoostPad {
    pub(crate) distance: f32,
    pub(crate) offset: f32,
}

/// A part of a road that karts have to jump over.
#[derive(Clone, Debug)]
pub(crate) struct Gap {
    pub(crate) way: Way,
    /// Distances from the start line. A kart that missed the jump starts again at the first one.
    pub(crate) run_up: f32,
    pub(crate) from: f32,
    pub(crate) to: f32,
    /// Between the last sample before it and the first one after it.
    pub(crate) samples: Range<usize>,
}

/// Two walls and a roof over a road, between two distances from the start line.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tunnel {
    #[serde(skip)]
    pub way: Way,
    pub from: f32,
    pub to: f32,
    #[serde(skip)]
    pub casing: Casing,
}

/// What a tunnel is made from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Casing {
    #[default]
    Carton,
    /// The ghost train of the funfair.
    ShoeBox,
    /// Where the coats are.
    Cupboard,
}

/// What a wall looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Masonry {
    #[default]
    Plaster,
    /// Side by side, with their backs towards the road.
    Books,
    /// The side of a bookcase.
    Shelf,
}

/// Follows a road between two distances from the start line.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    #[serde(skip)]
    pub way: Way,
    pub from: f32,
    pub to: f32,
    /// Of its middle, beyond the side of the road. Negative on the left side.
    pub offset: f32,
    pub thickness: f32,
    /// Above the centre of the road.
    pub height: f32,
    #[serde(skip)]
    pub made_of: Masonry,
}

impl Wall {
    /// Its middle beside this part of the road, on the surface of the road carried on.
    pub fn beside(&self, road: &Sample) -> Vec3 {
        road.across(road.half_width.copysign(self.offset) + self.offset)
    }
}
