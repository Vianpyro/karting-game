//! The screen of the settings, opened with F1.

mod desk;
mod panel;

use bevy::prelude::*;

pub(crate) use desk::{Desk, Page};

pub fn plugin(app: &mut App) {
    app.add_plugins((desk::plugin, panel::plugin));
}
