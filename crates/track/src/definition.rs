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
