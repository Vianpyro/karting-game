//! Sounds shown to players who do not hear them.

use serde::{Deserialize, Serialize};

/// Which karts show the noise they make.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SeenSounds {
    #[default]
    Off,
    All,
    /// Those that the player does not see.
    OutOfSight,
}

impl SeenSounds {
    pub(super) const ALL: [Self; 3] = [Self::Off, Self::All, Self::OutOfSight];
}

/// What tells the kinds of sounds apart, beside their colour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SoundShapes {
    #[default]
    Round,
    OnePerSound,
}

impl SoundShapes {
    pub(super) fn other(self) -> Self {
        match self {
            Self::Round => Self::OnePerSound,
            Self::OnePerSound => Self::Round,
        }
    }
}
