//! The settings, in the menu or over a race.

mod desk;
mod panel;

use bevy::prelude::*;

pub(crate) use desk::{Chosen, Desk, Page, is_seen};
pub(crate) use panel::sheet;

pub fn plugin(app: &mut App) {
    app.add_plugins((desk::plugin, panel::plugin));
}
