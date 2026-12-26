use serde::Deserialize;

/// A track file. Units are metres and degrees, Y is up, and distances run from the start line.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Definition {
    pub(crate) theme: String,
    pub(crate) points: Vec<Point>,
    #[serde(default)]
    pub(crate) item_rows: Vec<ItemRow>,
    #[serde(default)]
    pub(crate) boost_pads: Vec<BoostPad>,
    #[serde(default)]
    pub(crate) forks: Vec<Fork>,
    #[serde(default)]
    pub(crate) tunnels: Vec<Tunnel>,
    #[serde(default)]
    pub(crate) walls: Vec<Wall>,
}

/// A road that leaves the lap at one distance and joins it again at another, through its points.
/// The distances of its own rows and pads run from where it leaves.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Fork {
    pub(crate) leaves: f32,
    pub(crate) joins: f32,
    #[serde(default)]
    pub(crate) visibility: Visibility,
    pub(crate) points: Vec<Point>,
    #[serde(default)]
    pub(crate) item_rows: Vec<ItemRow>,
    #[serde(default)]
    pub(crate) boost_pads: Vec<BoostPad>,
}

/// Whether the map tells players about a road.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Visibility {
    #[default]
    Shown,
    Hidden,
}

/// The road passes through every point in order, then returns to the first.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Point {
    pub(crate) at: [f32; 3],
    pub(crate) width: f32,
    /// Positive lowers the right side.
    #[serde(default)]
    pub(crate) bank: f32,
}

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

/// Two walls and a roof over the lap, between two distances.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tunnel {
    pub from: f32,
    pub to: f32,
}

/// Follows the lap from one distance to another.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wall {
    pub from: f32,
    pub to: f32,
    /// Of its middle, to the right of the centre of the road.
    pub offset: f32,
    pub thickness: f32,
    /// Above the centre of the road.
    pub height: f32,
}
