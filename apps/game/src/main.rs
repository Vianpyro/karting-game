use std::num::NonZero;

use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode};
use game::{Screen, hud, lobby, race, views};

fn main() -> AppExit {
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Karting".into(),
                present_mode: PresentMode::AutoNoVsync,
                desired_maximum_frame_latency: NonZero::new(1),
                ..default()
            }),
            ..default()
        }))
        .init_state::<Screen>()
        .add_plugins((lobby::plugin, race::plugin, views::plugin, hud::plugin))
        .add_systems(Update, toggle_fullscreen)
        .run()
}

fn toggle_fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    mut window: Single<&mut Window, With<PrimaryWindow>>,
) {
    if keys.just_pressed(KeyCode::F11) {
        window.mode = match window.mode {
            WindowMode::Windowed => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            _ => WindowMode::Windowed,
        };
    }
}
