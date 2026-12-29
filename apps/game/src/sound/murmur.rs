//! The race of a tile, heard as from behind a wall until the player joins one.

use std::time::Duration;

use bevy::prelude::*;
use input::{DriveInput, Pedal};
use sound::{Answer, KARTS, Kart, Layer, SINGLE, Scene, Starter, TWIN, Taste};

use super::follow::{Follower, filmed};
use super::output::{Output, Speaker};
use crate::lobby::demo::Demo;
use crate::lobby::preview::{Onlooker, Preview, Subject};
use crate::pace::Attention;
use crate::settings::{Focus, Settings};

/// How much gets through the wall.
pub(super) const BEHIND: f32 = 0.35;
/// The camera is further from the karts than a player.
const LOUDER: f32 = 1.5;
const FADE: Duration = Duration::from_millis(300);

pub(super) fn taste(of: Taste) -> Taste {
    of.louder(LOUDER * of[Layer::Previews])
}

/// What gets through once a tile has grown by this share.
pub(super) fn opening(grown: f32) -> f32 {
    BEHIND + (1.0 - BEHIND) * grown
}

pub(super) struct Murmur {
    speaker: Speaker,
    follower: Follower,
    karts: [Option<Kart>; KARTS],
    /// From 0 to 1.
    heard: f32,
}

impl Murmur {
    fn new(output: &Output) -> Self {
        let starters: [_; KARTS] = std::array::from_fn(|kart| Starter {
            engine: if kart % 2 == 0 { &TWIN } else { &SINGLE },
            answer: Answer::Loose,
        });
        Self {
            speaker: output.play(&starters, None),
            follower: Follower::new(0..0),
            karts: [None; KARTS],
            heard: 0.0,
        }
    }
}

fn fade(heard: f32, is_playing: bool, during: Duration) -> f32 {
    let step = during.div_duration_f32(FADE);
    let step = if is_playing { step } else { -step };
    (heard + step).clamp(0.0, 1.0)
}

pub(super) fn play(
    (demo, preview): (Res<Demo>, Res<Preview>),
    cameras: Query<&Transform, With<Onlooker>>,
    (output, settings, time): (Res<Output>, Res<Settings>, Res<Time<Real>>),
    attention: Attention,
    mut murmur: Local<Option<Murmur>>,
) {
    if output.is_changed() {
        *murmur = None;
    }
    let focus = attention.focus();
    let is_playing = preview.subject() == Some(Subject::Race) && focus == Focus::Here;
    let race = demo.running().filter(|_| is_playing);
    let filmed_race = race
        .map(|running| running.race())
        .zip(cameras.single().ok());
    if filmed_race.is_some() && murmur.is_none() {
        *murmur = Some(Murmur::new(&output));
    }
    let Some(now) = murmur.as_mut() else {
        return;
    };
    now.heard = fade(now.heard, filmed_race.is_some(), time.delta());
    let mut cues = Vec::new();
    if let Some((race, camera)) = filmed_race {
        // The bots brake too rarely for anyone to miss it behind a wall.
        let asked = DriveInput {
            pedal: Pedal::Accelerate,
            ..DriveInput::default()
        };
        now.karts = filmed(race, camera, |_| Some(asked));
        cues = now
            .follower
            .follow(race, std::iter::empty())
            .unwrap_or_default();
        // Nobody waits for the start of this race.
        cues.retain(|cue| cue.kart.is_some());
    }
    now.speaker.tell(Scene {
        views: 1,
        karts: now.karts,
        cues,
        volume: settings.gain(focus) * now.heard,
        through: BEHIND,
        taste: taste(settings.levels.taste()),
    });
    if now.heard == 0.0 && filmed_race.is_none() {
        *murmur = None;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::mpsc::{Receiver, TryRecvError, channel};

    use bevy::window::PrimaryWindow;

    use super::*;
    use crate::lobby::demo::tests::{HOUSE, asked};
    use crate::lobby::preview::Pane;
    use crate::lobby::{Entrance, Tile};
    use crate::settings::BackgroundSound;

    #[test]
    fn a_slider_turns_the_whole_race_down() {
        assert_eq!([0.0, 1.0].map(opening), [BEHIND, 1.0]);
        assert!((opening(0.5) - (1.0 + BEHIND) / 2.0).abs() < 1e-6);
        let of = |level| {
            let only = |layer| if layer == Layer::Previews { level } else { 1.0 };
            taste(Taste::new(only))
        };
        assert_eq!(of(0.0)[Layer::OtherEngines], 0.0);
        assert_eq!(of(2.0)[Layer::Impacts], 2.0 * LOUDER);
        let kept = [Layer::Echoes, Layer::Tone, Layer::Life];
        assert_eq!(kept.map(|layer| of(0.0)[layer]), [1.0; 3]);
    }

    /// The last scene of the only race that was ever played, or None once it is dropped.
    fn last(news: &Receiver<Scene>) -> Option<Scene> {
        let mut last = None;
        loop {
            match news.try_recv() {
                Ok(scene) => last = Some(scene),
                Err(TryRecvError::Empty) => return last,
                Err(TryRecvError::Disconnected) => return None,
            }
        }
    }

    #[test]
    fn a_race_is_heard_while_its_tile_plays() {
        let mut app = App::new();
        app.add_plugins(TaskPoolPlugin::default());
        let (by, played) = channel();
        let mut settings = Settings::default();
        settings.background_sound = BackgroundSound::Heard;
        let gain = settings.gain(Focus::Here);
        app.insert_resource(asked(HOUSE))
            .insert_resource(settings)
            .insert_resource(Output::heard(by))
            .init_resource::<Preview>()
            .init_resource::<Time<Real>>()
            .add_systems(Update, play);
        app.world_mut()
            .spawn((Onlooker::Engine, Transform::default()));
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let pass = |app: &mut App, ms| {
            let mut time = app.world_mut().resource_mut::<Time<Real>>();
            time.advance_by(Duration::from_millis(ms));
            app.update();
        };
        let show = |app: &mut App, tile| {
            let since = Duration::ZERO;
            app.insert_resource(Preview::Playing {
                pane: Pane::Tile(tile),
                since,
            });
        };
        let volume = |news: &Receiver<Scene>| last(news).unwrap().volume / gain;
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} {b}");

        pass(&mut app, 100);
        show(&mut app, Tile::Settings);
        pass(&mut app, 100);
        assert!(played.try_recv().is_err(), "no race is shown yet");

        show(&mut app, Tile::Play);
        pass(&mut app, 0);
        let news = played.try_recv().unwrap();
        pass(&mut app, 150);
        let scene = last(&news).unwrap();
        near(scene.volume, 0.5 * gain);
        assert_eq!(scene.through, BEHIND);
        assert_eq!(scene.karts.iter().flatten().count(), KARTS);
        show(&mut app, Tile::Online(Entrance::Join));
        pass(&mut app, 200);
        near(volume(&news), 1.0);

        let focus = |app: &mut App, focused| {
            app.world_mut().get_mut::<Window>(window).unwrap().focused = focused;
        };
        focus(&mut app, false);
        pass(&mut app, 150);
        near(volume(&news), 0.5);
        focus(&mut app, true);
        pass(&mut app, 60);
        near(volume(&news), 0.7);
        show(&mut app, Tile::Settings);
        pass(&mut app, 60);
        near(volume(&news), 0.5);
        pass(&mut app, 200);
        assert!(last(&news).is_none(), "nothing is left of it");
        assert!(played.try_recv().is_err(), "it was played twice");
    }
}
