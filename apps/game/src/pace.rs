//! Waits between two frames, to leave the rest of the computer to others.

use std::num::NonZero;
use std::thread;
use std::time::{Duration, Instant};

use bevy::ecs::system::SystemParam;
use bevy::input::gamepad::GamepadEvent;
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::MouseButtonInput;
use bevy::prelude::*;
use bevy::window::{CursorMoved, Monitor, OnMonitor, PresentMode, PrimaryWindow};
use bevy::winit::WinitSettings;

use crate::Screen;
use crate::players::LocalPlayers;
use crate::settings::{Focus, Moment, Rate, Settings};

/// How long the menus wait for the player before they slow down.
const PATIENCE: Duration = Duration::from_secs(60);

/// macOS shows a frame at the next refresh of the screen whatever the game asks. A clock of the
/// game beside that of the screen then makes some refreshes show two frames, and others none.
const SCREEN_LEADS: bool = cfg!(target_os = "macos");

/// Frames that wait for the screen. With a single one, macOS has two pictures to share between the
/// game and the screen, and a full screen that sets the rhythm shows every other refresh only.
pub const QUEUED: Option<NonZero<u32>> = NonZero::new(if SCREEN_LEADS { 2 } else { 1 });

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
        .add_systems(Update, synchronise)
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

/// How frames reach the screen, for the rate that the player chose for races.
fn present_mode(race: Rate, screen_leads: bool) -> PresentMode {
    match race {
        Rate::Screen if screen_leads => PresentMode::AutoVsync,
        _ => PresentMode::AutoNoVsync,
    }
}

fn synchronise(settings: Res<Settings>, mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    let wanted = present_mode(settings.frames.rate(Moment::Race), SCREEN_LEADS);
    for mut window in &mut windows {
        // Any change makes Bevy look at the whole window again.
        if window.present_mode != wanted {
            window.present_mode = wanted;
        }
    }
}

/// How long a frame is held back, out of its period. A screen that sets the rhythm does the rest of
/// the wait. The game still waits, since a hidden window has no rhythm.
fn held_back(period: Duration, mode: PresentMode, refresh: Duration) -> Duration {
    if mode == PresentMode::AutoVsync && period <= refresh {
        period * 9 / 10
    } else {
        period
    }
}

/// At the very end, so that the next frame starts with the latest keys.
fn wait(
    settings: Res<Settings>,
    screen: Res<State<Screen>>,
    (last, time): (Res<LastSign>, Res<Time<Real>>),
    attention: Attention,
    monitors: Query<&Monitor>,
    window: Query<(&Window, Option<&OnMonitor>), With<PrimaryWindow>>,
    mut pace: ResMut<Pace>,
) {
    let moment = match screen.get() {
        Screen::Lobby => Moment::Menus,
        Screen::Race => Moment::Race,
    };
    let window = window.single().ok();
    let mode = window.map_or(PresentMode::AutoNoVsync, |(window, _)| window.present_mode);
    let monitor = window.and_then(|(_, on)| monitors.get(on?.0).ok());
    let refresh = monitor.and_then(|monitor| monitor.refresh_rate_millihertz);
    let focus = if time.elapsed().saturating_sub(last.0) < PATIENCE {
        attention.focus()
    } else {
        Focus::Elsewhere
    };
    let period = settings.frames.period(moment, focus, refresh);
    let held = held_back(period, mode, Rate::Screen.period(refresh));
    let rest = pace.wait(held, Instant::now());
    pace.period = period;
    thread::sleep(rest);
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
    fn the_screen_sets_the_rhythm_only_where_it_must() {
        use PresentMode::{AutoNoVsync, AutoVsync};
        let unlimited = Rate::Unlimited;
        assert_eq!(present_mode(Rate::Screen, true), AutoVsync);
        assert_eq!(present_mode(unlimited, true), AutoNoVsync);
        for rate in [Rate::Screen, unlimited] {
            assert_eq!(present_mode(rate, false), AutoNoVsync);
        }
        let mut app = game(true);
        app.update();
        let mut windows = app.world_mut().query::<&Window>();
        for window in windows.iter(app.world()) {
            assert_eq!(
                window.present_mode,
                present_mode(Rate::Screen, SCREEN_LEADS)
            );
        }
    }

    #[test]
    fn a_frame_leaves_the_end_of_its_wait_to_the_screen() {
        use PresentMode::{AutoNoVsync, AutoVsync};
        const SLOWER: Duration = Duration::from_millis(100);
        assert_eq!(
            held_back(PERIOD, AutoVsync, PERIOD),
            Duration::from_millis(9)
        );
        assert_eq!(held_back(PERIOD, AutoNoVsync, PERIOD), PERIOD);
        // A lower limit stays exact.
        assert_eq!(held_back(SLOWER, AutoVsync, PERIOD), SLOWER);
        assert_eq!(held_back(Duration::ZERO, AutoVsync, PERIOD), Duration::ZERO);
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
