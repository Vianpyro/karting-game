//! What lies on a road and what stands beside it.

use serde::Deserialize;

use crate::track::Way;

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

/// Two walls and a roof over a road, between two distances from the start line.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tunnel {
    #[serde(skip)]
    pub way: Way,
    pub from: f32,
    pub to: f32,
}

/// Follows a road between two distances from the start line.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    #[serde(skip)]
    pub way: Way,
    pub from: f32,
    pub to: f32,
    /// Of its middle, to the right of the centre of the road.
    pub offset: f32,
    pub thickness: f32,
    /// Above the centre of the road.
    pub height: f32,
}
