//! Colours, and the font shared by every text.

use bevy::prelude::*;
use bevy::text::FontSource;

/// One per place on the grid.
pub(crate) const PLAYERS: [Color; 10] = [
    Color::srgb(1.0, 0.72, 0.1),
    Color::srgb(0.1, 0.7, 0.62),
    Color::srgb(0.93, 0.36, 0.6),
    Color::srgb(0.5, 0.78, 0.2),
    Color::srgb(0.55, 0.4, 0.85),
    Color::srgb(1.0, 0.5, 0.2),
    Color::srgb(0.35, 0.72, 0.95),
    Color::srgb(0.93, 0.91, 0.85),
    Color::srgb(0.6, 0.4, 0.25),
    Color::srgb(0.55, 0.6, 0.68),
];

pub(crate) const INK: Color = Color::srgb(0.13, 0.12, 0.2);
pub(crate) const PAPER: Color = Color::srgb(0.98, 0.96, 0.9);

#[derive(Resource)]
pub(crate) struct GameFont(FontSource);

impl GameFont {
    pub(crate) fn sized(&self, size: FontSize) -> TextFont {
        TextFont {
            font: self.0.clone(),
            font_size: size,
            weight: FontWeight::SEMIBOLD,
            ..default()
        }
    }
}

// The first screen opens before any startup system runs.
impl FromWorld for GameFont {
    fn from_world(world: &mut World) -> Self {
        let font = Font::from_bytes(include_bytes!("../assets/fonts/Fredoka.ttf").to_vec());
        Self(world.resource_mut::<Assets<Font>>().add(font).into())
    }
}
