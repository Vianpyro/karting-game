#![allow(clippy::unwrap_used, dead_code)]

use std::sync::Arc;

use glam::Vec3;
use input::{DriveInput, Pedal, Steer};
use sim::{GridSize, Kart, KartId, Race, Tuning};
use track::Track;

pub(crate) fn house() -> Arc<Track> {
    let source = include_str!("../../../../tracks/house.toml");
    Arc::new(Track::parse(source).unwrap())
}

/// The house with a shortcut inside its widest turn.
pub(crate) fn forked_house() -> Arc<Track> {
    let source = include_str!("../../../../tracks/house.toml");
    let fork = r#"
[[forks]]
leaves = 408
joins = 556
points = [
  { at = [149, 3.8, 27], width = 9, bank = 8 },
  { at = [150, 3, 52], width = 7 },
  { at = [142, 2, 80], width = 8, bank = 6 },
]
boost_pads = [{ distance = 45, offset = 0 }]
"#;
    Arc::new(Track::parse(&format!("{source}{fork}")).unwrap())
}

pub(crate) fn ring(
    radius: f32,
    width: f32,
    extra: &str,
    height: impl Fn(usize) -> f32,
) -> Arc<Track> {
    let points: String = (0..48)
        .map(|i| {
            let angle = i as f32 / 48.0 * std::f32::consts::TAU;
            let (x, z) = (radius * angle.cos(), radius * angle.sin());
            format!("{{ at = [{x}, {}, {z}], width = {width} }},", height(i))
        })
        .collect();
    let source = format!("theme = \"test\"\n{extra}\npoints = [{points}]");
    Arc::new(Track::parse(&source).unwrap())
}

pub(crate) fn race(track: &Arc<Track>, karts: usize) -> Race {
    Race::new(
        track.clone(),
        GridSize::new(karts).unwrap(),
        Tuning::default(),
    )
}

pub(crate) fn first(race: &Race) -> &Kart {
    race.karts().next().unwrap().1
}

/// Follows the road `offset` metres to the right of its centre.
pub(crate) fn pilot(kart: &Kart, track: &Track, offset: f32) -> DriveInput {
    towards(
        kart,
        track.at(kart.progress().distance + 9.0).across(offset),
    )
}

pub(crate) fn towards(kart: &Kart, point: Vec3) -> DriveInput {
    let aim = point - kart.body().position;
    let facing = kart.body().facing();
    let error = (facing.x * aim.z - facing.z * aim.x).atan2(facing.x * aim.x + facing.z * aim.z);
    DriveInput {
        steer: Steer::new(error * 3.0),
        pedal: Pedal::Accelerate,
        ..DriveInput::default()
    }
}

/// Drives every kart along its own line.
pub(crate) fn step_with_pilots(race: &mut Race) {
    let inputs: Vec<_> = race
        .karts()
        .map(|(id, kart)| {
            let offset = (id.index() % 5) as f32 * 1.6 - 3.2;
            pilot(kart, race.track(), offset)
        })
        .collect();
    race.step(|id: KartId| inputs[id.index()]);
}
