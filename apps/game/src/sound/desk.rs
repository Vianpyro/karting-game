//! The screen of the sound, opened with F1, and the keys that move in it.

use bevy::input::InputSystems;
use bevy::prelude::*;
use sound::Layer;

use crate::lobby::CodeField;
use crate::settings::{Row, Settings};

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Desk>().add_systems(
        PreUpdate,
        press.after(InputSystems).run_if(not(code_is_typed)),
    );
}

/// The code of a room takes the keys first.
fn code_is_typed(field: Option<Res<CodeField>>) -> bool {
    field.is_some_and(|field| matches!(*field, CodeField::Typing(_)))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub(super) enum Desk {
    #[default]
    Closed,
    /// On this line.
    Open(Row),
}

pub(super) const ROWS: [Row; 2 + Layer::ALL.len()] = {
    let mut rows = [Row::Preset; 2 + Layer::ALL.len()];
    rows[1] = Row::Volume;
    let mut n = 0;
    while n < Layer::ALL.len() {
        rows[2 + n] = Row::Layer(Layer::ALL[n]);
        n += 1;
    }
    rows
};

/// What the keys of the lobby and of the race would also answer to.
const TAKEN: [KeyCode; 8] = [
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::F2,
    KeyCode::F4,
];

fn press(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut desk: ResMut<Desk>,
    mut settings: ResMut<Settings>,
) {
    let Desk::Open(row) = *desk else {
        if keys.just_pressed(KeyCode::F1) {
            *desk = Desk::Open(ROWS[0]);
        }
        return;
    };
    let pressed = |key| keys.just_pressed(key);
    if pressed(KeyCode::F1) || pressed(KeyCode::Escape) {
        *desk = Desk::Closed;
    } else if pressed(KeyCode::ArrowUp) {
        *desk = Desk::Open(beside(row, ROWS.len() - 1));
    } else if pressed(KeyCode::ArrowDown) {
        *desk = Desk::Open(beside(row, 1));
    } else if pressed(KeyCode::ArrowLeft) {
        settings.turn(row, -1);
    } else if pressed(KeyCode::ArrowRight) {
        settings.turn(row, 1);
    }
    // A key that stays down is then pressed again at the pace of the system.
    TAKEN.into_iter().for_each(|key| keys.reset(key));
}

/// Some lines further down, in a circle.
fn beside(row: Row, lines: usize) -> Row {
    let at = ROWS.iter().position(|other| *other == row).unwrap_or(0);
    ROWS[(at + lines) % ROWS.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> App {
        let mut app = App::new();
        app.init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Settings>()
            .init_resource::<CodeField>()
            .add_plugins(plugin);
        app
    }

    /// Presses a key, and tells whether the rest of the game sees it.
    fn press(app: &mut App, key: KeyCode) -> bool {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        keys.press(key);
        app.update();
        app.world().resource::<ButtonInput<KeyCode>>().pressed(key)
    }

    fn desk(app: &App) -> Desk {
        *app.world().resource()
    }

    #[test]
    fn keys_move_in_the_screen_and_change_its_lines() {
        let mut app = game();
        assert!(
            press(&mut app, KeyCode::ArrowDown),
            "the lobby has the arrows"
        );
        assert_eq!(desk(&app), Desk::Closed);
        press(&mut app, KeyCode::F1);
        assert_eq!(desk(&app), Desk::Open(Row::Preset));
        assert!(!press(&mut app, KeyCode::ArrowUp), "the screen has them");
        assert_eq!(desk(&app), Desk::Open(Row::Layer(Layer::Life)));
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::ArrowDown);
        assert_eq!(desk(&app), Desk::Open(Row::Volume));
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::ArrowRight);
        press(&mut app, KeyCode::ArrowRight);
        press(&mut app, KeyCode::ArrowLeft);
        let levels = app.world().resource::<Settings>().levels;
        assert_eq!(levels.percent(Layer::OwnEngine), 110);
        assert!(!press(&mut app, KeyCode::Escape), "the race goes on");
        assert_eq!(desk(&app), Desk::Closed);
        assert!(press(&mut app, KeyCode::Escape));
    }

    #[test]
    fn the_code_of_a_room_keeps_the_keys() {
        let mut app = game();
        app.insert_resource(CodeField::Typing(String::new()));
        press(&mut app, KeyCode::F1);
        assert_eq!(desk(&app), Desk::Closed);
    }
}
