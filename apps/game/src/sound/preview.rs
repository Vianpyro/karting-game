//! What to listen to while the sound is set, when no race can be heard.

use bevy::math::Vec3;
use sound::{
    Cue, Effect, Finish, GRAVEL, Hum, KARTS, Kart, Layer, Place, ROAD, Scene, Taste, Touch, Whose,
};

use super::murmur;
use crate::settings::Row;

/// Seconds before a line starts again.
const TURN: f32 = 6.0;

/// What is heard for a line of the screen, between two moments since it was chosen.
pub(super) fn scene(row: Row, from: f32, to: f32, volume: f32, taste: Taste) -> Scene {
    let t = to % TURN;
    let own = Kart {
        speed: 0.0,
        load: 0.25,
        hum: Hum::Rolling,
        on: &ROAD,
        place: Place::Around(Vec3::ZERO),
        whose: Whose::Player,
        view: 0,
    };
    let driving = Kart {
        speed: 0.8,
        load: 0.7,
        ..own
    };
    let accelerating = Kart {
        speed: (t / 3.5).min(1.0),
        load: if t < 5.0 { 1.0 } else { 0.0 },
        ..own
    };
    let drifting = Kart {
        hum: match t {
            ..1.0 => Hum::Rolling,
            1.0..2.5 => Hum::Drifting,
            2.5..4.0 => Hum::Charged,
            _ => Hum::FullyCharged,
        },
        ..driving
    };
    // Comes from behind, on the right, and goes away ahead.
    let ahead = 8.0 * (t - TURN / 2.0);
    let passing = Kart {
        place: Place::Around(Vec3::new(2.5, 0.0, ahead)),
        whose: Whose::Other(1.0 / (1.0 + ahead.abs() / 8.0)),
        ..driving
    };
    let own = match row {
        Row::Layer(layer) => match layer {
            Layer::OwnEngine | Layer::Tone | Layer::Life => accelerating,
            Layer::Menu | Layer::Previews | Layer::OtherEngines | Layer::Countdown => own,
            Layer::Rolling | Layer::Grains if t > TURN / 2.0 => Kart {
                on: &GRAVEL,
                ..driving
            },
            Layer::Rolling
            | Layer::Grains
            | Layer::Boosts
            | Layer::Impacts
            | Layer::Laps
            | Layer::Echoes => driving,
            Layer::Drift => drifting,
        },
        _ if t > 4.0 => Kart {
            hum: Hum::Charged,
            ..driving
        },
        _ => accelerating,
    };
    let mut karts = [None; KARTS];
    if !matches!(row, Row::Layer(Layer::Menu | Layer::Previews)) {
        karts[0] = Some(own);
    }
    if matches!(row, Row::Layer(Layer::OtherEngines | Layer::Previews))
        || !matches!(row, Row::Layer(_))
    {
        karts[1] = Some(passing);
    }
    let since = from % TURN;
    let is_now = |at: f32| match since <= t {
        true => since < at && at <= t,
        false => since < at || at <= t,
    };
    let cues = script(row).iter().filter(|(at, _)| is_now(*at));
    let cues = cues.map(|(_, effect)| Cue {
        kart: match effect {
            Effect::Count | Effect::Go | Effect::Menu(_) => None,
            _ => Some(0),
        },
        effect: *effect,
    });
    let (through, taste) = match row {
        Row::Layer(Layer::Previews) => (murmur::BEHIND, murmur::taste(taste)),
        _ => (1.0, taste),
    };
    Scene {
        views: 1,
        karts,
        cues: cues.collect(),
        volume,
        through,
        taste,
    }
}

/// When things happen to the kart.
fn script(row: Row) -> &'static [(f32, Effect)] {
    match row {
        Row::Layer(Layer::Menu) => &[
            (0.4, Effect::Menu(Touch::Move)),
            (0.7, Effect::Menu(Touch::Move)),
            (1.0, Effect::Menu(Touch::Move)),
            (1.6, Effect::Menu(Touch::Press)),
            (2.8, Effect::Menu(Touch::Back)),
            (3.8, Effect::Menu(Touch::Refused)),
            (4.8, Effect::Menu(Touch::Start)),
        ],
        Row::Layer(Layer::Boosts) => &[(0.5, Effect::Boost(0.6)), (3.0, Effect::Boost(1.4))],
        Row::Layer(Layer::Impacts) => &[
            (0.5, Effect::Hit(0.4)),
            (1.8, Effect::Landing),
            (3.0, Effect::Hit(1.0)),
            (4.0, Effect::Fall),
            (5.4, Effect::Return),
        ],
        Row::Layer(Layer::Countdown) => &[
            (0.5, Effect::Count),
            (1.5, Effect::Count),
            (2.5, Effect::Count),
            (3.5, Effect::Go),
        ],
        Row::Layer(Layer::Laps) => &[
            (0.3, Effect::Lap),
            (1.5, Effect::LastLap),
            (3.0, Effect::Finish(Finish::First)),
        ],
        Row::Layer(_) => &[],
        _ => &[(2.5, Effect::Hit(0.5)), (5.5, Effect::Boost(0.7))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::Page;

    fn effects(row: Row, turns: f32) -> Vec<Effect> {
        let frames = (turns * TURN * 60.0) as usize;
        let cues = (0..frames).flat_map(|n| {
            let [from, to] = [n, n + 1].map(|n| n as f32 / 60.0);
            scene(row, from, to, 1.0, Taste::NEUTRAL).cues
        });
        cues.map(|cue| cue.effect).collect()
    }

    #[test]
    fn each_turn_plays_the_script_once() {
        for &row in Page::Sound.rows() {
            let script: Vec<_> = script(row).iter().map(|(_, effect)| *effect).collect();
            assert_eq!(effects(row, 3.0), script.repeat(3), "{row:?}");
        }
    }

    #[test]
    fn each_layer_has_something_to_listen_to() {
        let karts = |layer| {
            let at = |n: u8| f32::from(n) * TURN / 60.0;
            let scenes = (0..60)
                .map(move |n| scene(Row::Layer(layer), at(n), at(n + 1), 1.0, Taste::NEUTRAL));
            scenes
                .map(|scene| (scene.karts[0], scene.karts[1]))
                .collect::<Vec<_>>()
        };
        let own = |layer| karts(layer).into_iter().filter_map(|(own, _)| own);
        assert!(own(Layer::OwnEngine).any(|kart| kart.speed == 1.0));
        for ground in [Layer::Rolling, Layer::Grains] {
            for on in [&ROAD, &GRAVEL] {
                assert!(own(ground).any(|kart| kart.on == on));
            }
        }
        for hum in [Hum::Drifting, Hum::Charged, Hum::FullyCharged] {
            assert!(own(Layer::Drift).any(|kart| kart.hum == hum));
        }
        let passing: Vec<_> = karts(Layer::OtherEngines)
            .into_iter()
            .filter_map(|(_, other)| other)
            .collect();
        let ahead = |kart: &Kart| match kart.place {
            Place::Around(from) => from.z,
            Place::Screen(_) => 0.0,
        };
        assert_eq!(
            karts(Layer::Previews),
            karts(Layer::OtherEngines)
                .into_iter()
                .map(|(_, other)| (None, other))
                .collect::<Vec<_>>()
        );
        assert!(ahead(&passing[0]) < -20.0 && ahead(&passing[58]) > 20.0);
        assert!(
            karts(Layer::OwnEngine)
                .iter()
                .all(|(_, other)| other.is_none())
        );
    }
}
