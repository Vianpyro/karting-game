//! The race of a tile, heard as from behind a wall until the player joins one.

use std::time::Duration;

use bevy::prelude::*;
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
        now.karts = filmed(race, camera);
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
mod tests {
    use super::*;

    #[test]
    fn a_preview_fades_in_and_out_and_can_be_silenced() {
        let at = Duration::from_millis;
        let half = fade(0.0, true, at(150));
        assert!((half - 0.5).abs() < 1e-6);
        assert_eq!(fade(half, true, at(400)), 1.0);
        assert!((fade(1.0, false, at(150)) - 0.5).abs() < 1e-6);
        assert_eq!(fade(half, false, at(400)), 0.0);

        assert_eq!([0.0, 1.0].map(opening), [BEHIND, 1.0]);
        let of = |level| {
            let only = |layer| if layer == Layer::Previews { level } else { 1.0 };
            taste(Taste::new(only))
        };
        assert_eq!(of(0.0)[Layer::OtherEngines], 0.0);
        assert_eq!(of(2.0)[Layer::Impacts], 2.0 * LOUDER);
        assert_eq!(
            [Layer::Tone, Layer::Life].map(|layer| of(0.0)[layer]),
            [1.0; 2]
        );
    }
}
