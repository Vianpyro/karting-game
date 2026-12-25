// A released game opens no console beside its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::num::NonZero;

use bevy::log::LogPlugin;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode};
use game::phones::{self, Phones};
use game::settings::{self, SettingsFile};
use game::sound::{self, Output};
use game::table::Server;
use game::{SERVER, Screen, board, debug, hud, input_display, lobby, race, views};

fn main() -> AppExit {
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Grand Petit Prix".into(),
                    present_mode: PresentMode::AutoNoVsync,
                    desired_maximum_frame_latency: NonZero::new(1),
                    ..default()
                }),
                ..default()
            })
            .set(LogPlugin {
                custom_layer: debug::journal::layer,
                ..default()
            }),
    )
    .init_state::<Screen>();
    if let Some(file) = SettingsFile::of_the_player() {
        app.insert_resource(file);
    }
    app.add_plugins((
        settings::plugin,
        lobby::plugin,
        phones::plugin,
        race::plugin,
        views::plugin,
        hud::plugin,
        board::plugin,
        input_display::plugin,
        sound::plugin,
        debug::plugin,
    ))
    .add_systems(Update, toggle_fullscreen);
    if let Some(output) = Output::open() {
        app.insert_resource(output);
    }
    let chosen = std::env::var("KARTING_SERVER").ok();
    if let Some(server) = chosen.or(SERVER.map(Into::into)) {
        app.insert_resource(Server(server.clone()));
        match net::station::Phones::open(&server) {
            Ok(phones) => {
                app.insert_resource(Phones(phones));
            }
            Err(e) => error!("the server {server} cannot be used: {e}"),
        }
    }
    app.run()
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
