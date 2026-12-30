#![no_main]

use std::sync::{Arc, LazyLock};

use input::DriveInput;
use libfuzzer_sys::fuzz_target;
use protocol::race::{Inputs, State, decode, encode};
use protocol::room::{RoomView, StationMessage};
use sim::{GridSize, Race, Tuning};
use track::Track;

static START: LazyLock<Race> = LazyLock::new(|| {
    let track = Track::parse(include_str!("../../tracks/house.toml")).unwrap();
    let grid = GridSize::new(2).unwrap();
    Race::new(Arc::new(track), grid, Tuning::default(), sim::Items::PutAway)
});

fuzz_target!(|bytes: &[u8]| {
    if let Ok(inputs) = decode::<Inputs>(bytes) {
        assert_eq!(decode(&encode(&inputs)), Ok(inputs));
    }
    if let Ok(state) = decode::<State>(bytes) {
        let mut race = START.clone();
        if race.restore(&state.snapshot).is_ok() {
            for _ in 0..30 {
                race.step(|kart| {
                    state
                        .inputs
                        .get(kart.index())
                        .and_then(|i| Option::<DriveInput>::from(*i))
                        .unwrap_or_default()
                });
            }
        }
    }
    let _ = decode::<RoomView>(bytes);
    let _ = decode::<StationMessage>(bytes);
});
