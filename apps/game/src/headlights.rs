//! What the headlights reach now, which follows the frame rate when the player asks for it.

use std::time::Duration;

use bevy::prelude::*;

use crate::pace::Pace;
use crate::settings::{Headlights, Look, Settings};

/// The numbers are those of toy.wesl.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    Nothing = 0,
    Road = 1,
    #[default]
    Everything = 2,
}

/// How long the frames are watched before anything changes.
const WATCH: Duration = Duration::from_secs(2);
/// A frame later than this many periods is late.
const LATE: f32 = 1.25;
/// The share of late frames that is too much.
const TOO_MANY: f32 = 0.1;
/// Without a limit, the headlights only have to leave this much.
const SMOOTH: Duration = Duration::from_nanos(16_666_667);
/// Quiet watches before more light is tried again. Doubles each time that it was too much.
const PATIENCE: u32 = 5;

/// Lowers the lights when frames are late, and tries again less and less often.
#[derive(Debug, Resource)]
pub(crate) struct Dimmer {
    reach: Reach,
    watched: Duration,
    frames: u32,
    late: u32,
    quiet: u32,
    patience: u32,
    /// Whether the last change was to try more light.
    is_try: bool,
}

impl Default for Dimmer {
    fn default() -> Self {
        Self {
            reach: Reach::default(),
            watched: Duration::ZERO,
            frames: 0,
            late: 0,
            quiet: 0,
            patience: PATIENCE,
            is_try: false,
        }
    }
}

impl Dimmer {
    fn see(&mut self, frame: Duration, period: Duration) {
        let period = if period.is_zero() { SMOOTH } else { period };
        self.watched += frame;
        self.frames += 1;
        self.late += u32::from(frame > period.mul_f32(LATE));
        if self.watched < WATCH {
            return;
        }
        let is_slow = self.late as f32 > self.frames as f32 * TOO_MANY;
        (self.watched, self.frames, self.late) = (Duration::ZERO, 0, 0);
        if is_slow {
            if self.is_try && self.quiet == 0 {
                self.patience = self.patience.saturating_mul(2);
            }
            (self.quiet, self.is_try) = (0, false);
            self.reach = match self.reach {
                Reach::Everything => Reach::Road,
                Reach::Road | Reach::Nothing => Reach::Nothing,
            };
        } else {
            self.quiet += 1;
            if self.quiet >= self.patience && self.reach < Reach::Everything {
                (self.quiet, self.is_try) = (0, true);
                self.reach = match self.reach {
                    Reach::Nothing => Reach::Road,
                    Reach::Road | Reach::Everything => Reach::Everything,
                };
            }
        }
    }
}

pub(crate) fn dim(
    settings: Res<Settings>,
    time: Res<Time<Real>>,
    pace: Option<Res<Pace>>,
    mut dimmer: ResMut<Dimmer>,
) {
    if settings.look() == Look::Night && settings.headlights == Headlights::Auto {
        let period = pace.map_or(Duration::ZERO, |pace| pace.period());
        dimmer.see(time.delta(), period);
    }
}

pub(crate) fn reach(settings: &Settings, dimmer: &Dimmer) -> Reach {
    match (settings.look(), settings.headlights) {
        (Look::Workshop | Look::Flat, _) | (_, Headlights::Off) => Reach::Nothing,
        (Look::Night, Headlights::Everywhere) => Reach::Everything,
        (Look::Night, Headlights::Road) => Reach::Road,
        (Look::Night, Headlights::Auto) => dimmer.reach,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Theme;

    const PERIOD: Duration = Duration::from_millis(10);

    /// Shows frames of one length for some watches.
    fn watch(dimmer: &mut Dimmer, frame: Duration, watches: u32) {
        let frames = WATCH.as_micros().div_ceil(frame.as_micros()) as u32;
        (0..frames * watches).for_each(|_| dimmer.see(frame, PERIOD));
    }

    #[test]
    fn late_frames_dim_the_lights_one_step_at_a_time() {
        let mut dimmer = Dimmer::default();
        watch(&mut dimmer, PERIOD, 3);
        assert_eq!(dimmer.reach, Reach::Everything);
        watch(&mut dimmer, 2 * PERIOD, 1);
        assert_eq!(dimmer.reach, Reach::Road);
        watch(&mut dimmer, 2 * PERIOD, 1);
        assert_eq!(dimmer.reach, Reach::Nothing);
        watch(&mut dimmer, 2 * PERIOD, 1);
        assert_eq!(dimmer.reach, Reach::Nothing);
    }

    #[test]
    fn a_failed_try_makes_the_next_one_wait_longer() {
        let mut dimmer = Dimmer::default();
        watch(&mut dimmer, 2 * PERIOD, 1);
        watch(&mut dimmer, PERIOD, PATIENCE - 1);
        assert_eq!(dimmer.reach, Reach::Road);
        watch(&mut dimmer, PERIOD, 1);
        assert_eq!(dimmer.reach, Reach::Everything);
        watch(&mut dimmer, 2 * PERIOD, 1);
        assert_eq!(dimmer.reach, Reach::Road);
        watch(&mut dimmer, PERIOD, PATIENCE);
        assert_eq!(dimmer.reach, Reach::Road);
        watch(&mut dimmer, PERIOD, PATIENCE);
        assert_eq!(dimmer.reach, Reach::Everything);
    }

    #[test]
    fn without_a_limit_sixty_frames_per_second_are_enough() {
        let mut dimmer = Dimmer::default();
        let mut watch = |millis| {
            (0..2000 / millis + 1)
                .for_each(|_| dimmer.see(Duration::from_millis(millis), Duration::ZERO));
            dimmer.reach
        };
        assert_eq!(watch(16), Reach::Everything);
        assert_eq!(watch(25), Reach::Road);
    }

    fn settings(theme: Theme, headlights: Headlights) -> Settings {
        let mut settings = Settings::default().in_theme(theme);
        settings.headlights = headlights;
        settings
    }

    #[test]
    fn the_settings_decide_before_the_dimmer() {
        let dimmer = Dimmer {
            reach: Reach::Road,
            ..default()
        };
        for (headlights, expected) in [
            (Headlights::Everywhere, Reach::Everything),
            (Headlights::Road, Reach::Road),
            (Headlights::Off, Reach::Nothing),
            (Headlights::Auto, Reach::Road),
        ] {
            assert_eq!(reach(&settings(Theme::Dark, headlights), &dimmer), expected);
            let by_day = reach(&settings(Theme::Light, headlights), &dimmer);
            assert_eq!(by_day, Reach::Nothing);
        }
    }

    #[test]
    fn the_dimmer_only_watches_when_asked() {
        let watched = |theme, headlights| {
            let mut app = App::new();
            app.init_resource::<Time<Real>>()
                .init_resource::<Dimmer>()
                .insert_resource(settings(theme, headlights))
                .add_systems(Update, dim);
            app.update();
            app.world().resource::<Dimmer>().frames == 1
        };
        assert!(watched(Theme::Dark, Headlights::Auto));
        assert!(!watched(Theme::Dark, Headlights::Everywhere));
        assert!(!watched(Theme::Light, Headlights::Auto));
    }
}
