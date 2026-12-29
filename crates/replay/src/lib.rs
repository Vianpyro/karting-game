//! Records a race, goes back in it and plays it again. A [`Recording`] gives the same race to the same
//! build, and a [`Tape`] shows it in any later one.

mod codec;
mod recording;
mod tape;
mod timeline;

pub use codec::DecodeError;
pub use recording::{Intervention, MAX_TICKS, Recording, Setup};
pub use tape::{Label, Playback, Standing, Tape};
pub use timeline::{Divergence, Timeline};
