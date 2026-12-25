//! Records a race, goes back in it and plays it again.

mod codec;
mod recording;
mod timeline;

pub use codec::DecodeError;
pub use recording::{Intervention, MAX_TICKS, Recording, Setup};
pub use timeline::{Divergence, Timeline};
