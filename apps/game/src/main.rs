// A released game opens no console beside its window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use bevy::log::{DEFAULT_FILTER, LogPlugin};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PresentMode, PrimaryWindow, WindowMode};
use game::choice::Steps;
use game::phones::{self, Phones};
use game::races::Races;
use game::rays::RaysPlugin;
use game::settings::{self, Settings, SettingsFile};
use game::sound::{self, Output};
use game::table::Server;
use game::tracks::Tracks;
use game::{
    SERVER, Screen, board, debug, engine, hud, input_display, lobby, menu, pace, presence, race,
    races, screening, seen_sounds, spectate, views,
};

fn main() -> AppExit {
    let mut app = App::new();
    app.add_plugins(
        engine::plugins()
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Grand Petit Prix".into(),
                    // The pace changes it where the screen has to set the rhythm.
                    present_mode: PresentMode::AutoNoVsync,
                    desired_maximum_frame_latency: pace::QUEUED,
                    ..default()
                }),
                ..default()
            })
            .set(LogPlugin {
                // It warns at each attempt that Discord is not there.
                filter: format!("{DEFAULT_FILTER},discord_rich_presence=off"),
                custom_layer: debug::journal::layer,
                ..default()
            }),
    )
    .init_state::<Screen>();
    if let Some(file) = SettingsFile::of_the_player() {
        app.insert_resource(file);
    }
    if let Some(races) = Races::of_the_player() {
        app.insert_resource(races);
    }
    if let Some(tracks) = Tracks::of_the_player() {
        app.insert_resource(tracks);
    }
    app.insert_resource(if cfg!(debug_assertions) {
        Steps::All
    } else {
        Steps::OnlyChoices
    });
    app.add_plugins((
        settings::plugin,
        pace::plugin,
        menu::plugin,
        lobby::plugin,
        phones::plugin,
        (race::plugin, races::plugin),
        (views::plugin, RaysPlugin),
        (spectate::plugin, screening::plugin),
        hud::plugin,
        board::plugin,
        input_display::plugin,
        seen_sounds::plugin,
        sound::plugin,
        presence::plugin,
        debug::plugin,
    ))
    .add_systems(Update, toggle_fullscreen);
    let card = app.world().resource::<Settings>().card.clone();
    app.insert_resource(Output::open(card.as_ref()));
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
    let exit = app.run();
    engine::close();
    exit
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
