//! How the races are drawn.

use serde::{Deserialize, Serialize};

use super::Theme;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Detail {
    #[default]
    Full,
    Plain,
}

impl Detail {
    pub(super) fn other(self) -> Self {
        match self {
            Self::Full => Self::Plain,
            Self::Plain => Self::Full,
        }
    }
}

/// The three ways to show a race. The theme and the detail choose one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    /// Toys in real materials, under a low sun.
    Workshop,
    /// The same toys by night.
    Night,
    /// Plain colours.
    Flat,
}

impl Look {
    pub(super) fn of(theme: Theme, detail: Detail) -> Self {
        match (detail, theme) {
            (Detail::Plain, _) => Self::Flat,
            (Detail::Full, Theme::Light) => Self::Workshop,
            (Detail::Full, Theme::Dark) => Self::Night,
        }
    }
}

/// What the headlights of the karts light up at night.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Headlights {
    /// The road, the scenery and the karts.
    #[default]
    Everywhere,
    Road,
    Off,
    /// As much as the frame rate allows.
    Auto,
}

impl Headlights {
    pub(super) const ALL: [Self; 4] = [Self::Everywhere, Self::Road, Self::Off, Self::Auto];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_colours_go_with_either_theme() {
        assert_eq!(Look::of(Theme::Light, Detail::Full), Look::Workshop);
        assert_eq!(Look::of(Theme::Dark, Detail::Full), Look::Night);
        for theme in [Theme::Light, Theme::Dark] {
            assert_eq!(Look::of(theme, Detail::Plain), Look::Flat);
        }
        assert_eq!(Detail::Plain.other().other(), Detail::Plain);
    }
}
