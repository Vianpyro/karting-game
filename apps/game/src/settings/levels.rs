//! How loud each part of the sound is.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sound::{Layer, Taste};

/// In tenths of the loudest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub struct Volume(u8);

impl Default for Volume {
    fn default() -> Self {
        Self(8)
    }
}

impl Volume {
    const LOUDEST: u8 = 10;

    pub(super) fn turn(self, by: i8) -> Self {
        Self(self.0.saturating_add_signed(by).min(Self::LOUDEST))
    }

    /// From 0, silence, to 1.
    pub fn share(self) -> f32 {
        f32::from(self.0) / f32::from(Self::LOUDEST)
    }

    pub(super) fn at(share: f32) -> Self {
        Self(tenths(share, Self::LOUDEST))
    }

    pub fn percent(self) -> u8 {
        self.0 * 10
    }

    /// What samples are multiplied by. Ears hear steps of a square as even.
    pub fn gain(self) -> f32 {
        self.share().powi(2)
    }
}

/// From a file that anyone can edit.
impl From<u8> for Volume {
    fn from(percent: u8) -> Self {
        Self((percent / 10).min(Self::LOUDEST))
    }
}

impl From<Volume> for u8 {
    fn from(volume: Volume) -> Self {
        volume.percent()
    }
}

/// In tenths of how a layer was tuned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Level(u8);

impl Level {
    const MOST: u8 = 15;
    const TUNED: Self = Self(10);
}

fn tenths(share: f32, most: u8) -> u8 {
    (share.clamp(0.0, 1.0) * f32::from(most)).round() as u8
}

/// The level of each layer, in the order of [`Layer::ALL`]. The file names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "BTreeMap<String, u8>", into = "BTreeMap<String, u8>")]
pub struct Levels([Level; Layer::ALL.len()]);

impl Default for Levels {
    fn default() -> Self {
        Self([Level::TUNED; Layer::ALL.len()])
    }
}

impl Levels {
    pub fn percent(&self, layer: Layer) -> u8 {
        self.0[layer as usize].0 * 10
    }

    /// From 0 to 1, the most a layer can be turned up.
    pub fn share(&self, layer: Layer) -> f32 {
        f32::from(self.0[layer as usize].0) / f32::from(Level::MOST)
    }

    pub(super) fn turn(&mut self, layer: Layer, by: i8) {
        let level = &mut self.0[layer as usize].0;
        *level = level.saturating_add_signed(by).min(Level::MOST);
    }

    pub(super) fn put(&mut self, layer: Layer, share: f32) {
        self.0[layer as usize] = Level(tenths(share, Level::MOST));
    }

    pub fn taste(&self) -> Taste {
        Taste::new(|layer| {
            let level = f32::from(self.percent(layer)) / 100.0;
            match layer {
                // In octaves around the tuned one, from two below to one above.
                Layer::Tone => 4.0_f32.powf(level - 1.0),
                Layer::Life => level,
                _ => level.powi(2),
            }
        })
    }
}

/// What an old file does not say is as it was tuned, and what a newer one adds is not read.
impl From<BTreeMap<String, u8>> for Levels {
    fn from(percents: BTreeMap<String, u8>) -> Self {
        Self(Layer::ALL.map(|layer| {
            let percent = percents.get(name(layer));
            percent.map_or(Level::TUNED, |p| Level((p / 10).min(Level::MOST)))
        }))
    }
}

impl From<Levels> for BTreeMap<String, u8> {
    fn from(levels: Levels) -> Self {
        let named = |layer| (String::from(name(layer)), levels.percent(layer));
        Layer::ALL.into_iter().map(named).collect()
    }
}

fn name(layer: Layer) -> &'static str {
    match layer {
        Layer::Menu => "menu",
        Layer::Previews => "previews",
        Layer::OwnEngine => "own_engine",
        Layer::OtherEngines => "other_engines",
        Layer::Rolling => "rolling",
        Layer::Grains => "grains",
        Layer::Drift => "drift",
        Layer::Boosts => "boosts",
        Layer::Impacts => "impacts",
        Layer::Countdown => "countdown",
        Layer::Laps => "laps",
        Layer::Echoes => "echoes",
        Layer::Tone => "tone",
        Layer::Life => "life",
    }
}

/// Levels that go together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Tuned,
    /// For a long evening.
    Calm,
    Engines,
}

impl Preset {
    pub const ALL: [Self; 3] = [Self::Tuned, Self::Calm, Self::Engines];

    pub fn levels(self) -> Levels {
        Levels(match self {
            Self::Tuned => return Levels::default(),
            Self::Calm => [8, 7, 8, 5, 9, 6, 7, 7, 6, 8, 8, 8, 7, 7].map(Level),
            Self::Engines => [10, 10, 13, 12, 6, 5, 8, 9, 8, 10, 10, 10, 11, 13].map(Level),
        })
    }

    /// None when the player made their own.
    pub fn of(levels: &Levels) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.levels() == *levels)
    }

    /// The next one, or the one before, in a circle.
    pub(super) fn turn(levels: &Levels, by: i8) -> Self {
        let count = Self::ALL.len();
        let at = Self::of(levels).map(|preset| preset as usize);
        Self::ALL[match (at, by < 0) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(at), false) => (at + 1) % count,
            (Some(at), true) => (at + count - 1) % count,
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layer_goes_from_silence_to_twice_as_loud() {
        let mut levels = Levels::default();
        assert_eq!(levels.taste(), Taste::NEUTRAL);
        (0..20).for_each(|_| levels.turn(Layer::Drift, 1));
        assert_eq!(levels.percent(Layer::Drift), 150);
        assert_eq!(levels.taste()[Layer::Drift], 2.25);
        assert_eq!(levels.share(Layer::Drift), 1.0);
        (0..20).for_each(|_| levels.turn(Layer::Drift, -1));
        assert_eq!(levels.taste()[Layer::Drift], 0.0);
        levels.put(Layer::Drift, 0.65);
        assert_eq!(levels.percent(Layer::Drift), 100);
        levels.put(Layer::Tone, 0.0);
        levels.put(Layer::Life, 1.0);
        assert_eq!(levels.taste()[Layer::Tone], 0.25);
        assert_eq!(levels.taste()[Layer::Life], 1.5);
        assert_eq!(levels.taste()[Layer::OwnEngine], 1.0);
    }

    #[test]
    fn presets_follow_each_other_in_a_circle() {
        let turn = |preset: Preset, by| Preset::turn(&preset.levels(), by);
        assert_eq!(
            Preset::ALL.map(|p| Preset::of(&p.levels())),
            Preset::ALL.map(Some)
        );
        assert_eq!(turn(Preset::Tuned, 1), Preset::Calm);
        assert_eq!(turn(Preset::Engines, 1), Preset::Tuned);
        assert_eq!(turn(Preset::Tuned, -1), Preset::Engines);
        assert_eq!(turn(Preset::Engines, -1), Preset::Calm);
        let mut own = Levels::default();
        own.turn(Layer::Boosts, 1);
        assert_eq!(Preset::of(&own), None);
        assert_eq!(
            [1, -1].map(|by| Preset::turn(&own, by)),
            [Preset::Tuned, Preset::Engines]
        );
    }

    #[test]
    fn a_file_names_the_layers_it_changes() {
        let read = |text: &str| toml::from_str::<Levels>(text).unwrap_or_default();
        let levels = read("rolling = 40\ntone = 255\nhorns = 50");
        assert_eq!(levels.percent(Layer::Rolling), 40);
        assert_eq!(levels.percent(Layer::Tone), 150);
        assert_eq!(levels.percent(Layer::Grains), 100);
        let written = toml::to_string(&Preset::Calm.levels()).unwrap_or_default();
        assert_eq!(read(&written), Preset::Calm.levels());
        assert!(written.contains("own_engine = 80"), "{written}");
    }
}
