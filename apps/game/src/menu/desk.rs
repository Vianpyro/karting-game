//! Which line of the settings is chosen, and the keys that move there during a race.

use bevy::ecs::system::SystemParam;
use bevy::input::InputSystems;
use bevy::prelude::*;
use sound::Layer;

use crate::Screen;
use crate::lobby::{Front, Goal, Pointer};
use crate::settings::{Moment, Row, Settings};
use crate::sound::Cards;

pub(super) fn plugin(app: &mut App) {
    app.init_resource::<Desk>()
        .init_resource::<Cards>()
        .add_systems(OnExit(Screen::Race), |mut desk: ResMut<Desk>| {
            *desk = Desk::Closed
        })
        .add_systems(
            PreUpdate,
            press.after(InputSystems).run_if(in_state(Screen::Race)),
        )
        .add_systems(
            Update,
            click
                .run_if(in_state(Screen::Race))
                .run_if(resource_exists::<ButtonInput<MouseButton>>),
        );
}

/// The settings over a race. The menu shows them in its own place.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Resource)]
pub(crate) enum Desk {
    #[default]
    Closed,
    /// On this line.
    Open(Row),
}

/// The menu is there, or the settings over a race. The frame that closes them counts too.
pub(crate) fn is_seen(screen: Res<State<Screen>>, desk: Res<Desk>) -> bool {
    *screen.get() == Screen::Lobby || *desk != Desk::Closed || desk.is_changed()
}

/// The line that is chosen, in the menu or over a race.
#[derive(SystemParam)]
pub(crate) struct Chosen<'w> {
    desk: Res<'w, Desk>,
    front: Option<Res<'w, Front>>,
}

impl Chosen<'_> {
    pub(crate) fn row(&self) -> Option<Row> {
        match (&*self.desk, self.front.as_deref()) {
            (Desk::Open(row), _) | (Desk::Closed, Some(Front::Settings(row))) => Some(*row),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Game,
    Sound,
}

const GAME: [Row; 14] = [
    Row::Language,
    Row::Theme,
    Row::Detail,
    Row::Headlights,
    Row::Inputs,
    Row::SeenSounds,
    Row::SoundShapes,
    Row::Previews,
    Row::Governance,
    Row::Items,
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
            | Row::SeenSounds
            | Row::SoundShapes
            | Row::Previews
            | Row::Governance
            | Row::Items
            | Row::Discord
            | Row::Frames(_) => Self::Game,
            Row::Card | Row::BackgroundSound | Row::Preset | Row::Volume | Row::Layer(_) => {
                Self::Sound
            }
        }
    }

    pub(crate) fn other(self) -> Self {
        match self {
            Self::Game => Self::Sound,
            Self::Sound => Self::Game,
        }
    }

    pub(crate) const fn first(self) -> Row {
        self.rows()[0]
    }
}

/// What the keys of the race would also answer to.
const TAKEN: [KeyCode; 7] = [
    KeyCode::ArrowUp,
    KeyCode::ArrowDown,
    KeyCode::ArrowLeft,
    KeyCode::ArrowRight,
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Tab,
];

fn press(
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut desk: ResMut<Desk>,
    mut settings: ResMut<Settings>,
    cards: Res<Cards>,
) {
    let Desk::Open(row) = *desk else {
        if keys.just_pressed(KeyCode::F1) {
            *desk = Desk::Open(Page::Game.first());
        }
        return;
    };
    let pressed = |key| keys.just_pressed(key);
    if pressed(KeyCode::F1) || pressed(KeyCode::Escape) {
        *desk = Desk::Closed;
    } else if pressed(KeyCode::ArrowUp) {
        *desk = Desk::Open(row.beside(-1));
    } else if pressed(KeyCode::ArrowDown) {
        *desk = Desk::Open(row.beside(1));
    } else if pressed(KeyCode::Tab) {
        *desk = Desk::Open(Page::of(row).other().first());
    } else if pressed(KeyCode::ArrowLeft) {
        settings.turn(row, -1, cards.all());
    } else if pressed(KeyCode::ArrowRight) {
        settings.turn(row, 1, cards.all());
    }
    // A key that stays down is then pressed again at the pace of the system.
    TAKEN.into_iter().for_each(|key| keys.reset(key));
}

/// Acts when the button is let go where it was pressed.
fn click(
    buttons: Res<ButtonInput<MouseButton>>,
    pointer: Pointer,
    cards: Res<Cards>,
    mut from: Local<Option<Goal>>,
    mut desk: ResMut<Desk>,
    mut settings: ResMut<Settings>,
) {
    if *desk == Desk::Closed {
        *from = None;
    } else if buttons.just_pressed(MouseButton::Left) {
        *from = pointer.goal();
    } else if buttons.just_released(MouseButton::Left) {
        let pressed = from.take();
        match pointer.goal().filter(|goal| pressed == Some(*goal)) {
            Some(Goal::Page(page)) => *desk = Desk::Open(page.first()),
            Some(Goal::Row(row)) => {
                *desk = Desk::Open(row);
                if !row.has_slider() {
                    settings.turn(row, 1, cards.all());
                }
            }
            _ => {}
        }
    }
}

impl Row {
    /// Some lines further down on the same page, in a circle.
    pub(crate) fn beside(self, lines: isize) -> Self {
        let rows = Page::of(self).rows();
        let at = rows.iter().position(|other| *other == self).unwrap_or(0);
        rows[at.wrapping_add_signed(lines).wrapping_add(rows.len()) % rows.len()]
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::math::DVec2;
    use bevy::state::app::StatesPlugin;
    use bevy::ui::{ComputedStackIndex, UiGlobalTransform};
    use bevy::window::PrimaryWindow;

    use super::*;
    use crate::lobby::Target;

    fn game() -> App {
        let mut app = App::new();
        app.add_plugins(StatesPlugin)
            .insert_state(Screen::Race)
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Settings>()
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
            "the race has the arrows"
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
        assert_eq!(levels.percent(Layer::Menu), 110);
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
    fn the_menu_has_its_own_keys() {
        let mut app = game();
        app.insert_state(Screen::Lobby);
        app.update();
        assert!(press(&mut app, KeyCode::F1));
        assert_eq!(desk(&app), Desk::Closed);
    }

    /// Presses the button of the mouse on something, and lets it go on something else.
    fn click(app: &mut App, from: Goal, to: Goal) {
        for (goal, is_down) in [(from, true), (to, false)] {
            let world = app.world_mut();
            let mut targets = world.query::<&mut Target>();
            targets.single_mut(world).unwrap().0 = goal;
            world.resource_mut::<ButtonInput<KeyCode>>().reset_all();
            let mut buttons = world.resource_mut::<ButtonInput<MouseButton>>();
            buttons.clear();
            if is_down {
                buttons.press(MouseButton::Left);
            } else {
                buttons.release(MouseButton::Left);
            }
            app.update();
        }
    }

    #[test]
    fn the_mouse_changes_the_line_or_the_page_it_is_let_go_on() {
        let mut app = game();
        app.init_resource::<ButtonInput<MouseButton>>();
        let mut window = Window::default();
        window.set_physical_cursor_position(Some(DVec2::splat(9.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.world_mut().spawn((
            Target(Goal::Back),
            ComputedNode {
                size: Vec2::splat(100.0),
                ..default()
            },
            UiGlobalTransform::default(),
            InheritedVisibility::VISIBLE,
            ComputedStackIndex::default(),
        ));
        let theme = |app: &App| app.world().resource::<Settings>().theme();
        let [volume, dark] = [Row::Volume, Row::Theme].map(Goal::Row);
        let before = theme(&app);

        click(&mut app, dark, dark);
        assert_eq!(desk(&app), Desk::Closed);
        press(&mut app, KeyCode::F1);
        click(&mut app, dark, volume);
        assert_eq!(desk(&app), Desk::Open(Row::Language));
        assert_eq!(theme(&app), before);
        click(&mut app, dark, dark);
        assert_eq!(desk(&app), Desk::Open(Row::Theme));
        assert_ne!(theme(&app), before);
        let page = Goal::Page(Page::Sound);
        click(&mut app, page, page);
        assert_eq!(desk(&app), Desk::Open(Page::Sound.first()));
        click(&mut app, volume, volume);
        assert_eq!(desk(&app), Desk::Open(Row::Volume));
    }

    #[test]
    fn a_race_has_nothing_of_the_menu_until_its_settings_open() {
        let mut app = game();
        app.init_resource::<Seen>()
            .add_systems(Update, |mut seen: ResMut<Seen>| seen.0 = false)
            .add_systems(PostUpdate, see.run_if(is_seen));
        let mut is_seen_after = |key| {
            press(&mut app, key);
            app.world().resource::<Seen>().0
        };
        is_seen_after(KeyCode::F24);
        assert!(!is_seen_after(KeyCode::F24));
        assert!(is_seen_after(KeyCode::F1));
        assert!(is_seen_after(KeyCode::F24));
        assert!(is_seen_after(KeyCode::Escape), "they are taken away");
        assert!(!is_seen_after(KeyCode::F24));
        app.insert_state(Screen::Lobby);
        app.update();
        assert!(app.world().resource::<Seen>().0);
    }

    #[derive(Default, Resource)]
    struct Seen(bool);

    fn see(mut seen: ResMut<Seen>) {
        seen.0 = true;
    }

    #[test]
    fn a_line_is_chosen_over_a_race_or_in_the_menu() {
        let mut world = World::new();
        let row = |world: &mut World| {
            let row = |chosen: Chosen| chosen.row();
            world.run_system_once(row).unwrap()
        };
        world.init_resource::<Desk>();
        assert_eq!(row(&mut world), None);
        world.insert_resource(Front::Settings(Row::Volume));
        assert_eq!(row(&mut world), Some(Row::Volume));
        world.insert_resource(Desk::Open(Row::Theme));
        assert_eq!(row(&mut world), Some(Row::Theme));
    }
}
