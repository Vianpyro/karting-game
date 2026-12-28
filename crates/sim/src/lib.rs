//! A race, advanced one tick at a time from one input per kart. No clock, no network, no engine.

mod entrant;
mod event;
mod fingerprint;
mod kart;
mod race;
mod snapshot;
mod time;
mod tuning;
mod vehicle;

pub use entrant::{Driver, Entrant, Grid, Wish};
pub use event::{BoostCause, Event, KartEvent};
pub use fingerprint::Fingerprint;
pub use kart::{Body, Boost, Charge, Forces, Kart, Motion, Progress, Side};
pub use race::{GridSize, GridSizeError, KartId, LAPS, Race};
pub use snapshot::{Snapshot, SnapshotError};
pub use time::{TICKS_PER_SECOND, Tick};
pub use tuning::{KART_RADIUS, KNOBS, Knob, ROAD_THICKNESS, Tuning, TuningError, Unit, Values};
pub use vehicle::{Character, Quality, Vehicle};
