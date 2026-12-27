//! What the listener prefers.

use std::ops::Index;

use crate::Effect;
use crate::signal::pace;

/// A part of the sound that can be changed apart from the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The answers of the menu.
    Menu,
    OwnEngine,
    OtherEngines,
    Rolling,
    Grains,
    Drift,
    Boosts,
    Impacts,
    Countdown,
    /// What tells a driver where they are in the race.
    Laps,
    /// What the scenery does to the others.
    Echoes,
    /// How clear engines and wheels are. The others are loudnesses, except the next one.
    Tone,
    /// How much engines and wheels change by themselves.
    Life,
}

impl Layer {
    pub const ALL: [Self; 13] = [
        Self::Menu,
        Self::OwnEngine,
        Self::OtherEngines,
        Self::Rolling,
        Self::Grains,
        Self::Drift,
        Self::Boosts,
        Self::Impacts,
        Self::Countdown,
        Self::Laps,
        Self::Echoes,
        Self::Tone,
        Self::Life,
    ];

    pub(crate) fn of(effect: Effect) -> Self {
        match effect {
            Effect::Boost(_) => Self::Boosts,
            Effect::Hit(_) | Effect::Landing | Effect::Fall | Effect::Return => Self::Impacts,
            Effect::Count | Effect::Go => Self::Countdown,
            Effect::Lap | Effect::LastLap | Effect::Finish(_) => Self::Laps,
            Effect::Menu(_) => Self::Menu,
        }
    }
}

/// What each layer is multiplied by, in the order of [`Layer::ALL`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Taste([f32; Layer::ALL.len()]);

impl Taste {
    /// Each layer as it was tuned.
    pub const NEUTRAL: Self = Self([1.0; Layer::ALL.len()]);

    pub fn new(of: impl Fn(Layer) -> f32) -> Self {
        Self(Layer::ALL.map(of))
    }

    /// Goes there during some blocks, since a jump would click.
    pub(crate) fn follow(&mut self, goal: &Self) {
        for (now, goal) in self.0.iter_mut().zip(goal.0) {
            *now += (goal - *now) * pace(0.05);
        }
    }
}

impl Index<Layer> for Taste {
    type Output = f32;

    fn index(&self, layer: Layer) -> &f32 {
        &self.0[layer as usize]
    }
}
