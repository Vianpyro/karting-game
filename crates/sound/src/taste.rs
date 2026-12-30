//! What the listener prefers.

use std::ops::Index;

use crate::signal::pace;
use crate::{Effect, Trick};

/// A part of the sound that can be changed apart from the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// The answers of the menu.
    Menu,
    /// The race behind the menu. The game turns all of it down by this.
    Previews,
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
    pub const ALL: [Self; 14] = [
        Self::Menu,
        Self::Previews,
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
            Effect::Trick(Trick::SpunOut) => Self::Impacts,
            Effect::Trick(_) => Self::Boosts,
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

    /// All of it this much louder, as clear and as lively as before.
    pub fn louder(self, by: f32) -> Self {
        Self::new(|layer| match layer {
            Layer::Echoes | Layer::Tone | Layer::Life => self[layer],
            _ => self[layer] * by,
        })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_louder_sound_keeps_its_character() {
        let of = |layer| if layer == Layer::Drift { 0.5 } else { 2.0 };
        let louder = Taste::new(of).louder(3.0);
        assert_eq!(
            [Layer::Drift, Layer::Rolling].map(|l| louder[l]),
            [1.5, 6.0]
        );
        let kept = [Layer::Echoes, Layer::Tone, Layer::Life];
        assert_eq!(kept.map(|layer| louder[layer]), [2.0; 3]);
    }
}
