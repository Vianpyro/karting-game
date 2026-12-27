//! Shows what the race, the picture and the computer are doing. Development builds can also change
//! the race, with the `workshop` feature.

pub mod command;
pub mod control;
mod draw;
pub mod facts;
pub mod files;
pub mod journal;
pub mod metrics;
mod pins;
mod plot;
pub mod preferences;
pub mod readings;
pub mod report;
pub mod sensors;
pub mod telemetry;
pub mod tool;
pub mod value;
mod windows;
#[cfg(feature = "workshop")]
pub mod workshop;
#[cfg(feature = "workshop")]
mod workshop_windows;

use bevy::prelude::App;

pub fn plugin(app: &mut App) {
    app.add_plugins((control::plugin, windows::plugin, draw::plugin, pins::plugin));
    #[cfg(feature = "workshop")]
    app.add_plugins(workshop_windows::plugin);
}
