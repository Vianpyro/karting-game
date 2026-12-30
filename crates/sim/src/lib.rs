//! A race, advanced one tick at a time from one input per kart. No clock, no network, no engine.

mod body;
mod chassis;
mod contact;
mod entrant;
mod event;
#[cfg(test)]
mod fences;
mod fingerprint;
mod items;
mod kart;
mod race;
#[cfg(test)]
mod rolling_over;
mod snapshot;
#[cfg(test)]
mod thrown;
mod time;
mod tuning;
mod vehicle;
mod wheels;

pub use body::Body;
pub use chassis::{Axle, Ball, Chassis, Drive, Mount, WHEELS};
pub use entrant::{Driver, Entrant, Governance, Grid, Player, Readiness, Stance, Wish};
pub use event::{BoostCause, Event, KartEvent};
pub use fingerprint::Fingerprint;
pub use items::{BRICK, BUBBLE, Bag, Brick, DRAWING, Item, Items, SPIN, Slot};
pub use kart::{Boost, Charge, Drifter, Kart, Motion, Progress, Side, Steered};
pub use race::{GridSize, GridSizeError, KartId, LAPS, Race};
pub use snapshot::{Snapshot, SnapshotError};
pub use time::{TICKS_PER_SECOND, Tick};
pub use tuning::{KART_RADIUS, KNOBS, Knob, ROAD_THICKNESS, Tuning, TuningError, Unit, Values};
pub use vehicle::{Character, Quality, Vehicle};
pub use wheels::{Forces, Ground, Turning, Wheel};
