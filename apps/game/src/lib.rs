//! The station: local players, their devices and their views.

pub mod debug;
pub mod devices;
mod direct;
mod files;
pub mod hud;
pub mod input_display;
pub mod lobby;
mod paint;
pub mod phones;
pub mod players;
mod qr_code;
pub mod race;
mod scenery;
pub mod settings;
mod sunlight;
pub mod table;
pub mod texts;
pub mod views;

use bevy::prelude::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, States)]
pub enum Screen {
    #[default]
    Lobby,
    Race,
}
