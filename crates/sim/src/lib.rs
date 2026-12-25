//! A race, advanced one tick at a time from one input per kart. No clock, no network, no engine.

mod kart;
mod race;
mod time;
mod tuning;

pub use kart::{Body, Boost, Charge, Kart, Motion, Progress, Side};
pub use race::{GridSize, KartId, LAPS, Race};
pub use time::{TICKS_PER_SECOND, Tick};
pub use tuning::KART_RADIUS;
