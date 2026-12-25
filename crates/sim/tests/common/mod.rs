#![allow(clippy::unwrap_used, dead_code)]

use std::sync::Arc;

use input::{DriveInput, Pedal, Steer};
use sim::{GridSize, Kart, KartId, Race};
use track::Track;

pub(crate) fn house() -> Arc<Track> {
    let source = include_str!("../../../../tracks/house.toml");
    Arc::new(Track::parse(source).unwrap())
}

pub(crate) fn race(track: &Arc<Track>, karts: usize) -> Race {
    Race::new(track.clone(), GridSize::new(karts).unwrap())
}

pub(crate) fn first(race: &Race) -> &Kart {
    race.karts().next().unwrap().1
}

/// Follows the road `offset` metres to the right of its centre.
pub(crate) fn pilot(kart: &Kart, track: &Track, offset: f32) -> DriveInput {
    let ahead = track.at(kart.progress().distance + 9.0).across(offset);
    let aim = ahead - kart.body().position;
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
