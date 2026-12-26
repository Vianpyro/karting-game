//! Waits between two frames, to leave the rest of the computer to others.

use std::thread;
use std::time::{Duration, Instant};

use bevy::ecs::system::SystemParam;
use bevy::input::gamepad::GamepadEvent;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;
use bevy::window::{CursorMoved, Monitor, OnMonitor, PrimaryWindow};
use bevy::winit::WinitSettings;

use crate::Screen;
use crate::players::LocalPlayers;
use crate::settings::{Focus, Moment, Settings};

/// How long the menus wait for the player before they slow down.
const PATIENCE: Duration = Duration::from_secs(60);

pub fn plugin(app: &mut App) {
    // Bevy would hold its own rate in the background, and wake up early at each event.
    app.insert_resource(WinitSettings::continuous())
        .init_resource::<Settings>()
        .init_resource::<LocalPlayers>()
        .init_resource::<Pace>()
        .init_resource::<LastSign>()
        .add_message::<KeyboardInput>()
        .add_message::<MouseButtonInput>()
        .add_message::<CursorMoved>()
        .add_message::<GamepadEvent>()
        .add_systems(Last, (watch, wait).chain().in_set(Wait));
}

/// The wait at the end of a frame.
#[derive(Clone, Debug, PartialEq, Eq, Hash, SystemSet)]
pub struct Wait;

/// Whether the player is in the game or in another window.
#[derive(SystemParam)]
pub(crate) struct Attention<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
}

impl Attention<'_, '_> {
    pub(crate) fn focus(&self) -> Focus {
        match self.windows.single() {
            Ok(window) if !window.focused => Focus::Elsewhere,
            _ => Focus::Here,
        }
    }
}

/// Anything a player can do in the menus. Phones only join and leave there.
#[derive(SystemParam)]
struct Signs<'w, 's> {
    keys: MessageReader<'w, 's, KeyboardInput>,
    buttons: MessageReader<'w, 's, MouseButtonInput>,
    mouse: MessageReader<'w, 's, CursorMoved>,
    pads: MessageReader<'w, 's, GamepadEvent>,
    players: Res<'w, LocalPlayers>,
}

impl Signs<'_, '_> {
    fn any(&mut self) -> bool {
        // Each reader has to read, or old messages would count later.
        let read = [
            self.keys.read().count(),
            self.buttons.read().count(),
            self.mouse.read().count(),
            self.pads.read().count(),
        ];
        self.players.is_changed() || read.iter().any(|count| *count > 0)
    }
}

/// When a player last did something, on the real clock.
#[derive(Default, Resource)]
struct LastSign(Duration);

fn watch(
    mut signs: Signs,
    screen: Res<State<Screen>>,
    time: Res<Time<Real>>,
    mut last: ResMut<LastSign>,
) {
    if signs.any() || *screen.get() == Screen::Race {
        last.0 = time.elapsed();
    }
}

#[derive(Debug, Default, Resource)]
pub struct Pace {
    period: Duration,
    due: Option<Instant>,
}

impl Pace {
    /// The time from one frame to the next, zero without a limit.
    pub fn period(&self) -> Duration {
        self.period
    }

    /// How long to wait at the end of a frame. Being late once does not hurry the next frames.
    pub(crate) fn wait(&mut self, period: Duration, now: Instant) -> Duration {
        let due = self.due.map_or(now, |due| (due + period).max(now));
        (self.period, self.due) = (period, Some(due));
        due - now
    }
}

/// At the very end, so that the next frame starts with the latest keys.
fn wait(
    settings: Res<Settings>,
    screen: Res<State<Screen>>,
    (last, time): (Res<LastSign>, Res<Time<Real>>),
    attention: Attention,
    monitors: Query<&Monitor>,
    window: Query<&OnMonitor, With<PrimaryWindow>>,
    mut pace: ResMut<Pace>,
) {
    let moment = match screen.get() {
        Screen::Lobby => Moment::Menus,
        Screen::Race => Moment::Race,
    };
    let monitor = window.single().ok().and_then(|on| monitors.get(on.0).ok());
    let refresh = monitor.and_then(|monitor| monitor.refresh_rate_millihertz);
    let focus = if time.elapsed().saturating_sub(last.0) < PATIENCE {
        attention.focus()
    } else {
        Focus::Elsewhere
    };
    let period = settings.frames.period(moment, focus, refresh);
    thread::sleep(pace.wait(period, Instant::now()));
}

#[cfg(test)]
mod tests {
    use bevy::input::ButtonState;
    use bevy::input::mouse::MouseButton;
    use bevy::state::app::StatesPlugin;
    use bevy::time::{TimePlugin, TimeUpdateStrategy};

    use super::*;

    const PERIOD: Duration = Duration::from_millis(10);

    #[test]
    fn frames_start_at_even_times() {
        let mut pace = Pace::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut wait = |ms| pace.wait(PERIOD, at(ms)).as_millis();
        assert_eq!(wait(0), 0);
        assert_eq!(wait(3), 7);
        // Woken up a little late.
        assert_eq!(wait(14), 6);
        assert_eq!(wait(45), 0);
        assert_eq!(wait(46), 9);
        assert_eq!(pace.wait(Duration::ZERO, at(60)), Duration::ZERO);
        assert_eq!(pace.period(), Duration::ZERO);
    }

    fn game(focused: bool) -> App {
        let mut app = App::new();
        app.add_plugins((TimePlugin, StatesPlugin, plugin))
            .init_state::<Screen>();
        let monitor = Monitor {
            name: None,
            physical_height: 1440,
            physical_width: 2560,
            physical_position: IVec2::ZERO,
            refresh_rate_millihertz: Some(250_000),
            scale_factor: 1.0,
            video_modes: Vec::new(),
        };
        let monitor = app.world_mut().spawn(monitor).id();
        let window = Window {
            focused,
            ..default()
        };
        app.world_mut()
            .spawn((window, PrimaryWindow, OnMonitor(monitor)));
        app
    }

    fn period(app: &mut App) -> Duration {
        app.update();
        app.world().resource::<Pace>().period()
    }

    #[test]
    fn the_rate_follows_the_screen_and_the_window() {
        let mut app = game(true);
        assert_eq!(period(&mut app), Duration::from_secs(1) / 60);
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Race);
        assert_eq!(period(&mut app), Duration::from_millis(4));
        let mut windows = app.world_mut().query::<&mut Window>();
        for mut window in windows.iter_mut(app.world_mut()) {
            window.focused = false;
        }
        assert_eq!(period(&mut app), Duration::from_millis(100));
    }

    #[test]
    fn menus_left_alone_slow_down_until_a_player_comes_back() {
        const MENUS: Duration = Duration::from_nanos(16_666_666);
        const SLOW: Duration = Duration::from_millis(100);
        let mut app = game(true);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(PATIENCE / 2));
        period(&mut app);
        assert_eq!(period(&mut app), MENUS);
        assert_eq!(period(&mut app), SLOW);
        app.world_mut().write_message(MouseButtonInput {
            button: MouseButton::Left,
            state: ButtonState::Pressed,
            window: Entity::PLACEHOLDER,
        });
        assert_eq!(period(&mut app), MENUS);
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Race);
        for _ in 0..4 {
            assert_eq!(period(&mut app), Duration::from_millis(4));
        }
        app.world_mut()
            .resource_mut::<NextState<Screen>>()
            .set(Screen::Lobby);
        assert_eq!(period(&mut app), MENUS);
    }
}
