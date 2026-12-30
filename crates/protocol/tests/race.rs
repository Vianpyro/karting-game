#![allow(clippy::unwrap_used)]

use std::sync::{Arc, LazyLock};

use input::{Button, DriveInput, DrivingMode, Pedal, Steer, Throw};
use proptest::prelude::*;
use protocol::race::{
    Inputs, MAX_DATAGRAM, MAX_LEAD, RaceId, State, WireInput, WireInputError, decode, encode,
};
use sim::{Bag, Brick, GridSize, Race, Slot, SnapshotError, Tick, Tuning};
use track::Track;

fn race(karts: usize) -> Race {
    static HOUSE: LazyLock<Arc<Track>> = LazyLock::new(|| {
        let house = include_str!("../../../tracks/house.toml");
        Arc::new(Track::parse(house).unwrap())
    });
    Race::new(
        HOUSE.clone(),
        GridSize::new(karts).unwrap(),
        Tuning::default(),
        sim::Items::Out,
    )
}

fn input() -> impl Strategy<Value = DriveInput> {
    (
        -1.0_f32..=1.0,
        prop::sample::select(vec![Pedal::Coast, Pedal::Accelerate, Pedal::Brake]),
        prop::sample::select(vec![DrivingMode::Automatic, DrivingMode::Manual]),
        prop::sample::select(vec![Button::Up, Button::Down]),
        prop::sample::select(vec![None, Some(Throw::Forward), Some(Throw::Backward)]),
    )
        .prop_map(|(steer, pedal, driving, drift, item)| DriveInput {
            steer: Steer::new(steer),
            pedal,
            driving,
            drift,
            item,
        })
}

fn state(race: &Race) -> State {
    State {
        race: RaceId(u32::MAX),
        awaited: Tick::new(u32::MAX),
        snapshot: race.snapshot(),
        inputs: vec![Some(DriveInput::default()).into(); race.grid().get()],
    }
}

/// Ten karts that fly, fall, drift and collide.
fn busy_race(inputs: &[DriveInput]) -> Race {
    let mut race = race(10);
    for tick in 0..900 {
        race.step(|kart| inputs[(kart.index() + tick / 120) % inputs.len()]);
    }
    race
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    #[test]
    fn an_input_keeps_its_meaning(input in input()) {
        let wire = WireInput::from(Some(input));
        let back = Option::<DriveInput>::from(wire).unwrap();
        prop_assert!((back.steer.get() - input.steer.get()).abs() < 1e-4);
        prop_assert_eq!(DriveInput { steer: input.steer, ..back }, input);
        prop_assert_eq!(WireInput::from(Some(back)), wire);
        prop_assert_eq!(WireInput::try_from(<[u8; 3]>::from(wire)), Ok(wire));
        prop_assert_eq!(decode(&encode(&wire)), Ok(wire));
    }

    #[test]
    fn a_race_goes_on_alike_from_its_state(inputs in prop::collection::vec(input(), 10)) {
        let mut server = busy_race(&inputs);
        let bytes = encode(&state(&server));
        prop_assert!(bytes.len() <= MAX_DATAGRAM, "{} bytes", bytes.len());
        let state: State = decode(&bytes).unwrap();
        let mut station = race(10);
        station.restore(&state.snapshot).unwrap();
        for _ in 0..120 {
            server.step(|kart| inputs[kart.index()]);
            station.step(|kart| inputs[kart.index()]);
        }
        prop_assert_eq!(server.fingerprint(), station.fingerprint());
    }

    #[test]
    fn a_damaged_state_is_refused_or_harmless(
        inputs in prop::collection::vec(input(), 10),
        damage in prop::collection::vec((0..600_usize, any::<u8>()), 1..6),
    ) {
        let mut bytes = encode(&state(&busy_race(&inputs)));
        for (at, byte) in damage {
            if let Some(place) = bytes.get_mut(at) {
                *place = byte;
            }
        }
        if let Ok(state) = decode::<State>(&bytes) {
            let mut station = race(10);
            if station.restore(&state.snapshot).is_ok() {
                (0..60).for_each(|_| { station.step(|kart| inputs[kart.index()]); });
            }
        }
    }
}

#[test]
fn a_race_where_everything_is_thrown_fits_in_one_datagram() {
    let mut race = race(10);
    let mut snapshot = race.snapshot();
    let far = Tick::new(3_000_000);
    snapshot.tick = far;
    for back in &mut snapshot.boxes {
        *back = far;
    }
    for kart in &mut snapshot.karts {
        kart.bag = Bag {
            slot: Slot::Drawing { until: far },
            bubble_until: far,
            brick: Some(Brick {
                spot: kart.progress.spot(),
                offset: 1.0,
                lands: far,
            }),
        };
    }
    race.restore(&snapshot).unwrap();
    let bytes = encode(&state(&race));
    assert!(bytes.len() <= MAX_DATAGRAM, "{} bytes", bytes.len());
}

#[test]
fn a_full_station_fits_in_one_datagram() {
    let inputs = Inputs {
        race: RaceId(u32::MAX),
        first: Tick::new(u32::MAX),
        rows: vec![vec![WireInput::from(None); 10]; MAX_LEAD],
    };
    let bytes = encode(&inputs);
    assert!(bytes.len() <= MAX_DATAGRAM, "{} bytes", bytes.len());
    assert_eq!(decode(&bytes), Ok(inputs));
    assert!(decode::<Inputs>(&bytes[..bytes.len() - 1]).is_err());
    assert!(decode::<Inputs>(&[&bytes[..], &[0]].concat()).is_err());
}

#[test]
fn unknown_input_bytes_are_refused() {
    for bytes in [
        [0, 0, 0b111],
        [1, 0, 0b11],
        [0, 0, 0b1_1000],
        [0, 0, 0x40],
        [0, 0x80, 0],
    ] {
        assert_eq!(WireInput::try_from(bytes), Err(WireInputError));
    }
    assert!(WireInput::try_from([1, 0x80, 0b11_0110]).is_ok());
}

#[test]
fn nobody_is_told_from_someone_who_asks_nothing() {
    let wires = [None, Some(DriveInput::default())].map(WireInput::from);
    let read: [Option<DriveInput>; 2] =
        wires.map(|wire| decode::<WireInput>(&encode(&wire)).unwrap().into());
    assert_eq!(read, [None, Some(DriveInput::default())]);
}

#[test]
fn a_state_for_another_grid_is_refused() {
    let mut three = race(3);
    let two = race(2).snapshot();
    assert_eq!(three.restore(&two), Err(SnapshotError::Grid(2)));
}
