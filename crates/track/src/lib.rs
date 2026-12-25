//! Tracks described by data. A [`Track`] that exists is one the karts can race on.

mod definition;
mod road;
mod track;

pub use track::{Place, Sample, Track, TrackError};

/// Places on the start grid of every track.
pub const GRID_PLACES: usize = 10;

/// Ground on each side of the road that slows the karts, before the drop.
pub const VERGE: f32 = 2.0;
