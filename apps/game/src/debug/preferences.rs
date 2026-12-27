//! What the player chose to see, kept between two runs.

use std::collections::BTreeMap;

use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

use super::tool::{Kind, Profile, Tool};
use super::value::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shown {
    /// Even while the debug mode is closed.
    #[serde(rename = "toujours")]
    Always,
    #[serde(rename = "debug")]
    WithDebug,
    #[default]
    #[serde(rename = "jamais")]
    Never,
}

impl Shown {
    pub const ALL: [Self; 3] = [Self::Always, Self::WithDebug, Self::Never];

    pub fn name(self) -> &'static str {
        match self {
            Self::Always => "toujours",
            Self::WithDebug => "debug",
            Self::Never => "jamais",
        }
    }
}

/// Whether the debug mode is in use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub enum Mode {
    #[default]
    Closed,
    Open,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Views {
    #[default]
    #[serde(rename = "toutes")]
    All,
    /// Only the one that follows the inspected kart.
    #[serde(rename = "kart")]
    Inspected,
}

/// How one tool appears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub shown: Shown,
    pub color: [u8; 3],
    /// With F3. None when its key went to another tool.
    pub key: Option<char>,
    /// Of a window that was moved.
    pub at: Option<[f32; 2]>,
}

#[derive(Clone, Debug, PartialEq, Resource)]
pub struct Preferences {
    /// In the order of [`Tool::ALL`].
    looks: Vec<Look>,
    pub views: Views,
    /// Always on screen, in this order and once each.
    pins: Vec<Value>,
}

impl Default for Preferences {
    fn default() -> Self {
        let look = |tool: &Tool| Look {
            shown: Shown::Never,
            color: match tool.describe().kind {
                Kind::Drawing(color) => color,
                Kind::Window => [255; 3],
            },
            key: tool.describe().key,
            at: None,
        };
        let mut all = Self {
            looks: Tool::ALL.iter().map(look).collect(),
            views: Views::default(),
            pins: Vec::new(),
        };
        all.apply(Profile::General);
        all
    }
}

impl Preferences {
    pub fn look(&self, tool: Tool) -> &Look {
        &self.looks[tool as usize]
    }

    pub fn look_mut(&mut self, tool: Tool) -> &mut Look {
        &mut self.looks[tool as usize]
    }

    pub fn pins(&self) -> &[Value] {
        &self.pins
    }

    /// A new one comes last.
    pub fn toggle_pin(&mut self, value: Value) {
        let before = self.pins.len();
        self.pins.retain(|pinned| *pinned != value);
        if self.pins.len() == before {
            self.pins.push(value);
        }
    }

    pub fn is_visible(&self, tool: Tool, mode: Mode) -> bool {
        match self.look(tool).shown {
            Shown::Always => true,
            Shown::WithDebug => mode == Mode::Open,
            Shown::Never => false,
        }
    }

    pub fn shows_anything(&self, mode: Mode) -> bool {
        Tool::ALL.iter().any(|tool| self.is_visible(*tool, mode))
    }

    /// Shows the tools of a profile, and no other.
    pub fn apply(&mut self, profile: Profile) {
        for tool in Tool::ALL {
            self.look_mut(*tool).shown = if profile.tools().contains(tool) {
                Shown::WithDebug
            } else {
                Shown::Never
            };
        }
    }

    pub fn toggle(&mut self, tool: Tool) {
        let look = self.look_mut(tool);
        look.shown = match look.shown {
            Shown::Never => Shown::WithDebug,
            Shown::WithDebug | Shown::Always => Shown::Never,
        };
    }

    /// Refuses a key another tool has.
    pub fn set_key(&mut self, tool: Tool, key: char) -> Result<(), Tool> {
        let taken = |other: &&Tool| **other != tool && self.look(**other).key == Some(key);
        match Tool::ALL.iter().find(taken) {
            Some(other) => Err(*other),
            None => {
                self.look_mut(tool).key = Some(key);
                Ok(())
            }
        }
    }

    pub fn to_text(&self) -> Result<String, toml::ser::Error> {
        let saved = |tool: &Tool| {
            let look = self.look(*tool);
            let [r, g, b] = look.color;
            let saved = Saved {
                shown: look.shown,
                color: Some(format!("#{r:02x}{g:02x}{b:02x}")),
                key: look.key,
                at: look.at,
            };
            (tool.describe().id.to_owned(), saved)
        };
        toml::to_string(&File {
            views: self.views,
            pins: self.pins.iter().map(|pin| pin.id().to_owned()).collect(),
            tools: Tool::ALL.iter().map(saved).collect(),
        })
    }

    /// Tools and values this build does not have are ignored, and those the file does not have stay hidden.
    pub fn from_text(text: &str) -> Result<Self, toml::de::Error> {
        let file: File = toml::from_str(text)?;
        let mut all = Self {
            views: file.views,
            ..Self::default()
        };
        for pin in file.pins.iter().filter_map(|id| Value::find(id)) {
            if !all.pins.contains(&pin) {
                all.pins.push(pin);
            }
        }
        for tool in Tool::ALL {
            all.look_mut(*tool).shown = Shown::Never;
        }
        let known = |(id, saved): (&String, _)| Some((Tool::find(id)?, saved));
        let read: Vec<_> = file.tools.iter().filter_map(known).collect();
        // Two tools may have exchanged their keys.
        for (tool, _) in read.iter().filter(|(_, saved)| saved.key.is_some()) {
            all.look_mut(*tool).key = None;
        }
        for (tool, saved) in read {
            let look = all.look_mut(tool);
            look.shown = saved.shown;
            look.at = saved.at.filter(|at| at.iter().all(|v| v.is_finite()));
            if let Some(color) = saved.color.as_deref().and_then(color) {
                look.color = color;
            }
            let wanted = saved.key.filter(char::is_ascii_lowercase);
            for key in wanted.into_iter().chain(tool.describe().key) {
                if all.look(tool).key.is_none() {
                    // The first of two tools with one key gets it.
                    let _ = all.set_key(tool, key);
                }
            }
        }
        Ok(all)
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    #[serde(rename = "vues", default)]
    views: Views,
    #[serde(rename = "epingles", default)]
    pins: Vec<String>,
    #[serde(rename = "outils", default)]
    tools: BTreeMap<String, Saved>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    #[serde(rename = "affichage", default)]
    shown: Shown,
    #[serde(rename = "couleur", skip_serializing_if = "Option::is_none")]
    color: Option<String>,
    #[serde(rename = "touche", skip_serializing_if = "Option::is_none")]
    key: Option<char>,
    #[serde(rename = "position", skip_serializing_if = "Option::is_none")]
    at: Option<[f32; 2]>,
}

fn color(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let value = u32::from_str_radix(digits, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some([r, g, b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_is_visible_according_to_the_mode() {
        let mut all = Preferences::default();
        all.look_mut(Tool::Kart).shown = Shown::Always;
        all.look_mut(Tool::Race).shown = Shown::WithDebug;
        all.look_mut(Tool::Logs).shown = Shown::Never;
        let visible = |mode| [Tool::Kart, Tool::Race, Tool::Logs].map(|t| all.is_visible(t, mode));
        assert_eq!(visible(Mode::Closed), [true, false, false]);
        assert_eq!(visible(Mode::Open), [true, true, false]);
        assert!(all.shows_anything(Mode::Closed));
        assert!(!Preferences::default().shows_anything(Mode::Closed));
        assert!(Preferences::default().shows_anything(Mode::Open));
    }

    #[test]
    fn a_profile_replaces_what_was_shown() {
        let mut all = Preferences::default();
        all.apply(Profile::Performance);
        for tool in Tool::ALL {
            assert_eq!(
                all.is_visible(*tool, Mode::Open),
                Profile::Performance.tools().contains(tool)
            );
        }
        all.toggle(Tool::Logs);
        all.toggle(Tool::Kart);
        assert_eq!(all.look(Tool::Logs).shown, Shown::Never);
        assert_eq!(all.look(Tool::Kart).shown, Shown::WithDebug);
    }

    #[test]
    fn pins_keep_their_order() {
        let mut all = Preferences::default();
        for value in [Value::Ping, Value::FrameRate, Value::Speed, Value::Ping] {
            all.toggle_pin(value);
        }
        assert_eq!(all.pins(), [Value::FrameRate, Value::Speed]);
        all.apply(Profile::Performance);
        assert_eq!(all.pins().len(), 2, "a profile is about tools");
    }

    #[test]
    fn preferences_are_read_back() -> Result<(), Box<dyn std::error::Error>> {
        let mut all = Preferences::default();
        all.apply(Profile::Driving);
        all.views = Views::Inspected;
        all.toggle_pin(Value::Ping);
        all.toggle_pin(Value::FrameRate);
        let look = all.look_mut(Tool::Forces);
        look.color = [1, 2, 254];
        look.at = Some([12.0, 40.5]);
        look.shown = Shown::Always;
        assert_eq!(all.set_key(Tool::Forces, 'c'), Err(Tool::Colliders));
        assert_eq!(all.set_key(Tool::Colliders, 'f'), Err(Tool::Forces));
        assert_eq!(all.set_key(Tool::Forces, 'f'), Ok(()));
        assert_eq!(Preferences::from_text(&all.to_text()?)?, all);
        for (tool, key) in [
            (Tool::Forces, '-'),
            (Tool::Colliders, 'f'),
            (Tool::Forces, 'c'),
        ] {
            all.look_mut(tool).key = Some(key);
        }
        assert_eq!(Preferences::from_text(&all.to_text()?)?, all);
        Ok(())
    }

    #[test]
    fn a_strange_file_is_read_as_well_as_possible() -> Result<(), toml::de::Error> {
        let all = Preferences::from_text(
            r##"
            epingles = ["ping", "disparue", "fps", "ping"]
            [outils.disparu]
            affichage = "toujours"
            [outils.kart]
            affichage = "debug"
            couleur = "#zzzzzz"
            touche = "É"
            position = [nan, 3.0]
            [outils.collisions]
            couleur = "#0a0b0c"
            touche = "b"
            "##,
        )?;
        assert_eq!(all.pins(), [Value::Ping, Value::FrameRate]);
        let kart = all.look(Tool::Kart);
        assert_eq!(
            (kart.shown, kart.key, kart.at),
            (Shown::WithDebug, Some('k'), None)
        );
        assert_eq!(all.look(Tool::Colliders).color, [10, 11, 12]);
        assert_eq!(all.look(Tool::Colliders).key, Some('c'), "b is taken");
        assert_eq!(all.look(Tool::Race).shown, Shown::Never);
        assert!(Preferences::from_text("outils = 3").is_err());
        Ok(())
    }

    #[test]
    fn colours_are_six_digits() {
        assert_eq!(color("#ff8000"), Some([255, 128, 0]));
        for wrong in ["ff8000", "#ff80", "#ff800000", "#gg8000"] {
            assert_eq!(color(wrong), None, "{wrong}");
        }
        assert_eq!(Shown::ALL.map(Shown::name), ["toujours", "debug", "jamais"]);
    }
}
