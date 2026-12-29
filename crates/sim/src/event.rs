use glam::Vec3;

use crate::kart::{Boost, Side};
use crate::race::KartId;

/// What happened during one tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Kart(KartId, KartEvent),
    Contact {
        karts: [KartId; 2],
        /// From the first kart to the second.
        normal: Vec3,
        /// How fast they were closing.
        speed: f32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KartEvent {
    Boosted(BoostCause),
    DriftStarted(Side),
    /// Without a boost when the drift was too short, or the kart too slow to keep it.
    DriftEnded(Option<Boost>),
    /// Against a wall, which it was approaching this fast.
    Struck(f32),
    LeftGround,
    Landed,
    Fell,
    /// Waits on the road, having been unable to drive.
    PutBack,
    /// Drives again after waiting.
    Returned,
    /// Crossed the start line forwards, with this many laps completed.
    Lap(i32),
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoostCause {
    Start,
    Drift(Boost),
    Pad,
}
