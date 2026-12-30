//! Every sound of the game, computed while it plays. Knows neither the race nor the sound card.

mod ears;
mod effect;
mod engine;
mod limiter;
mod mixer;
mod rays;
mod room;
mod signal;
mod space;
mod taste;
mod wheels;

pub use effect::{Effect, Finish, Touch, Trick};
pub use engine::{Answer, Engine, SINGLE, TWIN};
pub use mixer::{Cue, Hum, KARTS, Kart, Mixer, Place, Scene, Starter, Whose};
pub use rays::{Acoustics, Echo, Listener, Surroundings, Tracer, Whereabouts};
pub use signal::Around;
pub use space::{Hit, Solid, Space};
pub use taste::{Layer, Taste};
pub use wheels::{GRAVEL, ROAD, Terrain};

/// Samples per second, for each ear.
pub const RATE: u32 = 48_000;
/// Samples computed together. What changes slowly is looked at once for each block.
pub const BLOCK: usize = 32;

/// The left ear, then the right one.
pub type Frame = [f32; 2];

const PERIOD: f32 = 1.0 / RATE as f32;
const BLOCK_PERIOD: f32 = BLOCK as f32 * PERIOD;
