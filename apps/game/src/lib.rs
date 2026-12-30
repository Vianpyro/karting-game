//! The station: local players, their devices and their views.

pub mod ambience;
pub mod board;
mod cardboard;
mod chart;
pub mod choice;
mod clearance;
mod cutout;
pub mod debug;
pub mod devices;
pub mod direct;
pub mod dress;
pub mod engine;
mod files;
pub mod headlights;
pub mod hud;
pub mod input_display;
#[cfg(not(target_os = "macos"))]
mod launch;
mod layout;
pub mod lobby;
pub mod matter;
pub mod menu;
mod on_screen;
pub mod pace;
mod paint;
mod particles;
pub mod phones;
mod pictures;
pub mod players;
pub mod presence;
mod qr_code;
pub mod race;
pub mod races;
pub mod rays;
mod scenery;
pub mod screening;
pub mod seen_sounds;
mod set;
pub mod settings;
pub mod sound;
pub mod spectate;
pub mod sunlight;
pub mod table;
pub mod texts;
mod tiles;
pub mod tracks;
mod versions;
pub mod views;

use bevy::prelude::*;

/// Set by the workflow that publishes the game.
const RELEASE: Option<&str> = option_env!("KARTING_VERSION");

pub const VERSION: &str = match RELEASE {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// The server of a published game. A development build has none, so tests reach nobody.
pub const SERVER: Option<&str> = match RELEASE {
    Some(_) => Some("https://gpp.thevhome.com"),
    None => None,
};

const _: () = assert!(
    RELEASE.is_none() || !cfg!(feature = "workshop"),
    "a released game cannot contain the workshop"
);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, States)]
pub enum Screen {
    #[default]
    Lobby,
    Race,
}
