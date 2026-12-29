//! Tracks described by data. A [`Track`] that exists is one the karts can race on.

mod barrier;
mod blocks;
mod build;
mod catalog;
#[cfg(feature = "curves")]
mod curves;
mod fork;
mod road;
mod track;

pub use barrier::{Barrier, Stretch, WayOut};
pub use build::{Tunnel, Wall};
pub use catalog::{Catalog, CatalogError, Cup, CupId, Drafts, Entry, Name, Release, TrackId};
pub use track::{Place, Sample, Spot, Strip, Track, TrackError, Way};

/// Places on the start grid of every track.
pub const GRID_PLACES: usize = 10;

/// Ground on each side of the road that slows the karts, before the drop.
pub const VERGE: f32 = 2.0;

/// How thick the sides of a tunnel are. They stand beside the verge.
pub const TUNNEL_SIDE: f32 = 1.0;

/// Between the road of a tunnel and its roof. The camera is 2.5 m above the kart.
pub const HEADROOM: f32 = 6.0;
