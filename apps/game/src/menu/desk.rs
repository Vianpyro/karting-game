//! Which line of the settings is chosen, and the keys that move there.

use bevy::input::InputSystems;
use bevy::prelude::*;
use sound::Layer;

use crate::lobby::CodeField;
use crate::settings::{Moment, Row, Settings};
use crate::sound::Cards;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Desk>()
        .init_resource::<Cards>()
        .add_systems(
            PreUpdate,
            press.after(InputSystems).run_if(not(code_is_typed)),
        );
}

/// The code of a room takes the keys first.
fn code_is_typed(field: Option<Res<CodeField>>) -> bool {
    field.is_some_and(|field| matches!(*field, CodeField::Typing(_)))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub(crate) enum Desk {
    #[default]
    Closed,
    /// On this line.
    Open(Row),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Game,
    Sound,
}

const GAME: [Row; 9] = [
    Row::Language,
    Row::Theme,
    Row::Detail,
    Row::Headlights,
    Row::Inputs,
    Row::Discord,
    Row::Frames(Moment::Menus),
    Row::Frames(Moment::Race),
    Row::Frames(Moment::Background),
];

const SOUND: [Row; 4 + Layer::ALL.len()] = {
    let mut rows = [Row::Card; 4 + Layer::ALL.len()];
    rows[1] = Row::BackgroundSound;
    rows[2] = Row::Preset;
    rows[3] = Row::Volume;
    let mut n = 0;
    while n < Layer::ALL.len() {
        rows[4 + n] = Row::Layer(Layer::ALL[n]);
        n += 1;
    }
    rows
};

impl Page {
    pub(crate) const ALL: [Self; 2] = [Self::Game, Self::Sound];

    pub(crate) const fn rows(self) -> &'static [Row] {
        match self {
            Self::Game => &GAME,
            Self::Sound => &SOUND,
        }
    }

    pub(crate) fn of(row: Row) -> Self {
        match row {
            Row::Language
            | Row::Theme
            | Row::Detail
            | Row::Headlights
            | Row::Inputs
            | Row::Discord
            | Row::Frames(_) => Self::Game,
            Row::Card | Row::BackgroundSound | Row::Preset | Row::Volume | Row::Layer(_) => {
                Self::Sound
            }
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Game => Self::Sound,
            Self::Sound => Self::Game,
        }
    }

    /// Opens on its first line.
    pub(crate) const fn open(self) -> Desk {
        Desk::Open(self.rows()[0])
    }
}

/// What the keys of the lobby and of the race would also answer to.
const TAKEN: [KeyCode; 9] = [
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Tab,
    KeyCode::F2,
    KeyCode::F4,
];

fn press(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut desk: ResMut<Desk>,
    mut settings: ResMut<Settings>,
    cards: Res<Cards>,
) {
    let Desk::Open(row) = *desk else {
        if keys.just_pressed(KeyCode::F1) {
            *desk = Page::Game.open();
        }
        return;
    };
    let pressed = |key| keys.just_pressed(key);
    if pressed(KeyCode::F1) || pressed(KeyCode::Escape) {
        *desk = Desk::Closed;
    } else if pressed(KeyCode::ArrowUp) {
        *desk = Desk::Open(beside(row, -1));
    } else if pressed(KeyCode::ArrowDown) {
        *desk = Desk::Open(beside(row, 1));
    } else if pressed(KeyCode::Tab) {
        *desk = Page::of(row).other().open();
    } else if pressed(KeyCode::ArrowLeft) {
        settings.turn(row, -1, cards.all());
    } else if pressed(KeyCode::ArrowRight) {
        settings.turn(row, 1, cards.all());
    }
    // A key that stays down is then pressed again at the pace of the system.
    TAKEN.into_iter().for_each(|key| keys.reset(key));
}

/// Some lines further down on the same page, in a circle.
fn beside(row: Row, lines: isize) -> Row {
    let rows = Page::of(row).rows();
    let at = rows.iter().position(|other| *other == row).unwrap_or(0);
    rows[at.wrapping_add_signed(lines).wrapping_add(rows.len()) % rows.len()]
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
        assert_eq!(desk(&app), Desk::Open(Row::Language));
        assert!(!press(&mut app, KeyCode::Tab), "the screen has them");
        assert_eq!(desk(&app), Desk::Open(Row::Card));
        press(&mut app, KeyCode::ArrowUp);
        assert_eq!(desk(&app), Desk::Open(Row::Layer(Layer::Life)));
        press(&mut app, KeyCode::Tab);
        press(&mut app, KeyCode::Tab);
        (0..3).for_each(|_| _ = press(&mut app, KeyCode::ArrowDown));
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
    fn each_line_is_on_its_page() {
        for page in Page::ALL {
            assert!(page.rows().iter().all(|row| Page::of(*row) == page));
            assert_ne!(page.other(), page);
        }
    }

    #[test]
    fn the_code_of_a_room_keeps_the_keys() {
        let mut app = game();
        app.insert_resource(CodeField::Typing(String::new()));
        press(&mut app, KeyCode::F1);
        assert_eq!(desk(&app), Desk::Closed);
    }
}
