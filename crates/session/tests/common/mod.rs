#![allow(clippy::unwrap_used)]

use std::sync::{Arc, LazyLock};

use input::{DriveInput, Pedal};
use session::{Lots, Racing, Session};
use sim::{GridSize, Player};
use track::Track;

pub(crate) static HOUSE: LazyLock<Arc<Track>> = LazyLock::new(|| {
    let house = include_str!("../../../../tracks/house.toml");
    Arc::new(Track::parse(house).unwrap())
});

pub(crate) fn session() -> Session {
    Session::new(HOUSE.clone(), Lots::new(1))
}

pub(crate) fn crew(players: usize) -> Vec<Player> {
    vec![Player::default(); players]
}

pub(crate) fn grid(karts: usize) -> GridSize {
    GridSize::new(karts).unwrap()
}

/// Steps with the first `racers` karts following the road, and the others standing still.
pub(crate) fn advance(racing: &mut Racing, racers: usize) {
    let race = racing.race();
    let inputs: Vec<_> = race
        .karts()
        .take(racers)
        .map(|(_, kart)| {
            let aim = race.track().at(kart.progress().distance + 9.0).position;
            let (to, facing) = (aim - kart.body().position, kart.body().facing());
            let turn = (facing.x * to.z - facing.z * to.x).atan2(facing.dot(to));
            DriveInput {
                steer: input::Steer::new(turn * 3.0),
                pedal: Pedal::Accelerate,
                ..DriveInput::default()
            }
        })
        .collect();
    racing.step(|kart| inputs.get(kart.index()).copied().unwrap_or_default());
}
