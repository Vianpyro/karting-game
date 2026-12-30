//! Waits between two frames, to leave the rest of the computer to others.

use std::num::NonZero;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use bevy::ecs::schedule::ScheduleLabel;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::render::pipelined_rendering::RenderExtractApp;
use bevy::render::view::window::prepare_windows;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::window::{Monitor, OnMonitor, PresentMode, PrimaryWindow};
use bevy::winit::WinitSettings;

use crate::Screen;
use crate::settings::{Focus, Moment, Rate, Settings};

/// macOS shows a frame at the next refresh of the screen whatever the game asks. A clock of the
/// game beside that of the screen then makes some refreshes show two frames, and others none.
const SCREEN_LEADS: bool = cfg!(target_os = "macos");

/// Frames that wait for the screen. With a single one, the game and the screen share two pictures. A
/// full screen of macOS then shows every other refresh only, and a compositor makes the game wait.
pub const QUEUED: Option<NonZero<u32>> = NonZero::new(2);

/// How long the renderer should still wait for a picture of the screen. A frame that takes a little
/// longer than the last one is then not late.
const SPARE: Duration = Duration::from_millis(3);

pub fn plugin(app: &mut App) {
    // Bevy would hold its own rate in the background, and wake up early at each event.
    app.insert_resource(WinitSettings::continuous())
        .init_resource::<Settings>()
        .init_resource::<Pace>()
        .add_systems(Update, synchronise)
        .add_systems(Rest, wait);
    if SCREEN_LEADS {
        let blocked = Blocked::default();
        app.insert_resource(blocked.clone());
        if let Some(renderer) = app.get_sub_app_mut(RenderApp) {
            renderer
                .insert_resource(blocked)
                .insert_resource(Asked(Instant::now()))
                .add_systems(
                    Render,
                    (
                        ask.before(prepare_windows),
                        receive.after(prepare_windows).before(RenderSystems::Render),
                    ),
                );
        }
    }
    // In `Last`, the wait would hold back a picture that is ready, and the keys it answers.
    if let Some(renderer) = app.get_sub_app_mut(RenderExtractApp) {
        let mut hand_over = renderer.take_extract();
        renderer.set_extract(move |game, renderer| {
            if let Some(hand_over) = &mut hand_over {
                hand_over(game, renderer);
            }
            game.run_schedule(Rest);
        });
    }
}

/// What is left of a frame once its picture is handed over to the renderer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, ScheduleLabel)]
struct Rest;

/// How long the renderer last waited for a picture of the screen, in microseconds.
#[derive(Clone, Default, Resource)]
struct Blocked(Arc<AtomicU64>);

impl Blocked {
    fn get(&self) -> Duration {
        Duration::from_micros(self.0.load(Ordering::Relaxed))
    }

    fn set(&self, time: Duration) {
        let micros = u64::try_from(time.as_micros()).unwrap_or(u64::MAX);
        self.0.store(micros, Ordering::Relaxed);
    }
}

/// When the renderer asked for a picture of the screen.
#[derive(Resource)]
struct Asked(Instant);

fn ask(mut asked: ResMut<Asked>) {
    asked.0 = Instant::now();
}

fn receive(asked: Res<Asked>, blocked: Res<Blocked>) {
    blocked.set(asked.0.elapsed());
}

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

/// How long a frame is held back, out of its period. A screen that sets the rhythm makes the renderer
/// wait with keys that were already read. This wait takes its place little by little, before the keys
/// are read. The way back is quick: in full screen, macOS drops pictures that come only a little too
/// early, and the renderer then never waits. A hidden window has no rhythm, so the game still waits.
fn held_back(
    period: Duration,
    mode: PresentMode,
    refresh: Duration,
    blocked: Duration,
) -> Duration {
    if mode == PresentMode::AutoVsync && period <= refresh {
        let most = period / 10;
        let later = (blocked.saturating_sub(SPARE) / 10).min(most);
        let sooner = SPARE.saturating_sub(blocked).min(most);
        period + later - sooner
    } else {
        period
    }
}

/// At the very end, so that the next frame starts with the latest keys.
fn wait(
    settings: Res<Settings>,
    screen: Res<State<Screen>>,
    attention: Attention,
    monitors: Query<&Monitor>,
    window: Query<(&Window, Option<&OnMonitor>), With<PrimaryWindow>>,
    blocked: Option<Res<Blocked>>,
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
    let period = settings.frames.period(moment, attention.focus(), refresh);
    let blocked = blocked.map_or(SPARE, |blocked| blocked.get());
    let held = held_back(period, mode, Rate::Screen.period(refresh), blocked);
    let rest = pace.wait(held, Instant::now());
    pace.period = period;
    thread::sleep(rest);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use bevy::app::SubApp;
    use bevy::state::app::StatesPlugin;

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

    /// What the last wait ended at, when the picture was handed over.
    #[derive(Resource)]
    struct HandedOver(Option<Instant>);

    fn game(focused: bool) -> App {
        let mut app = App::new();
        let mut renderer = SubApp::new();
        renderer.set_extract(|game, _| {
            let due = game.resource::<Pace>().due;
            game.insert_resource(HandedOver(due));
        });
        app.insert_sub_app(RenderExtractApp, renderer);
        app.add_plugins((StatesPlugin, plugin))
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
    fn the_game_waits_for_the_screen_before_it_reads_the_keys() {
        use PresentMode::{AutoNoVsync, AutoVsync};
        const SLOWER: Duration = Duration::from_millis(100);
        let held = |blocked| held_back(PERIOD, AutoVsync, PERIOD, blocked);
        assert_eq!(held(SPARE), PERIOD);
        assert_eq!(held(SPARE + Duration::from_millis(5)), PERIOD * 21 / 20);
        let little = Duration::from_micros(500);
        assert_eq!(held(SPARE - little), PERIOD - little);
        assert_eq!(held(Duration::ZERO), PERIOD * 9 / 10);
        // A slow graphics card also makes the renderer wait, and must not be slowed much more.
        assert_eq!(held(Duration::from_secs(1)), PERIOD * 11 / 10);
        // A lower limit stays exact, as does a rhythm of the game.
        let late = Duration::from_millis(9);
        assert_eq!(held_back(SLOWER, AutoVsync, PERIOD, late), SLOWER);
        assert_eq!(held_back(PERIOD, AutoNoVsync, PERIOD, late), PERIOD);
        assert_eq!(
            held_back(Duration::ZERO, AutoVsync, PERIOD, late),
            Duration::ZERO
        );
    }

    /// A screen that takes a picture at each refresh, and a renderer that waits for it.
    #[test]
    fn the_wait_settles_where_the_screen_takes_a_picture() {
        let refresh = Duration::from_micros(16_717);
        let period = Duration::from_secs(1) / 60;
        let (mut start, mut screen) = (Duration::ZERO, refresh);
        let mut blocked = Duration::ZERO;
        for _ in 0..600 {
            start += held_back(period, PresentMode::AutoVsync, period, blocked);
            screen += refresh;
            blocked = screen.saturating_sub(start);
            start = start.max(screen.saturating_sub(refresh));
        }
        assert!(
            blocked > SPARE / 2 && blocked < SPARE * 2,
            "it waits {blocked:?}"
        );
    }

    #[test]
    fn the_renderer_tells_how_long_it_waited() {
        let mut world = World::new();
        let blocked = Blocked::default();
        world.insert_resource(blocked.clone());
        world.insert_resource(Asked(Instant::now() - Duration::from_secs(60)));
        world.run_system_cached(receive).unwrap();
        assert!(blocked.get() >= Duration::from_secs(60));
        world.run_system_cached(ask).unwrap();
        world.run_system_cached(receive).unwrap();
        assert!(blocked.get() < Duration::from_secs(60));
    }

    #[test]
    fn a_picture_is_handed_over_before_the_wait() {
        let mut app = game(false);
        app.update();
        assert_eq!(app.world().resource::<HandedOver>().0, None);
        assert!(app.world().resource::<Pace>().due.is_some());
        app.update();
        let due = app.world().resource::<Pace>().due;
        assert!(due <= Some(Instant::now()), "it does not wait");
    }
}
