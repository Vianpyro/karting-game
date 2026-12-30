#![allow(clippy::unwrap_used)]

mod common;

use sim::{Grid, GridSize, KNOBS, Race, Tuning, TuningError, Values};

fn changed(change: impl Fn(&mut Values)) -> Result<Tuning, TuningError> {
    let mut values = Values::default();
    change(&mut values);
    Tuning::new(values)
}

#[test]
fn the_default_values_are_valid() {
    assert_eq!(Tuning::new(Values::default()).unwrap(), Tuning::default());
}

#[test]
fn each_knob_reads_and_writes_its_own_value() {
    for (index, knob) in KNOBS.iter().enumerate() {
        let mut values = Values::default();
        (knob.set)(&mut values, 1234.0);
        for (other, reader) in KNOBS.iter().enumerate() {
            let read = (reader.get)(&values);
            assert_eq!(read == 1234.0, other == index, "{}", reader.name);
        }
        assert!(!knob.help.is_empty());
    }
}

#[test]
fn a_value_out_of_its_range_is_refused() {
    for knob in KNOBS {
        for value in [
            knob.range.start() - 0.01,
            knob.range.end() + 0.01,
            f32::NAN,
            f32::INFINITY,
        ] {
            let refused = changed(|values| (knob.set)(values, value)).unwrap_err();
            assert!(
                matches!(refused, TuningError::OutOfRange { name, .. } if name == knob.name),
                "{refused}"
            );
        }
    }
    assert_eq!(
        changed(|v| v.grip = 0.0).unwrap_err().to_string(),
        "grip must be between 0.1 and 60, not 0"
    );
}

#[test]
fn values_that_contradict_each_other_are_refused() {
    type Change = fn(&mut Values);
    let cases: [(Change, &str, &str); 5] = [
        (
            |v| v.verge_speed = v.top_speed + 1.0,
            "verge_speed",
            "top_speed",
        ),
        (
            |v| v.top_speed = v.boost_speed + 1.0,
            "top_speed",
            "boost_speed",
        ),
        (
            |v| v.drift_keep_speed = v.drift_start_speed + 1.0,
            "drift_keep_speed",
            "drift_start_speed",
        ),
        (
            |v| v.small_charge = v.large_charge + 0.1,
            "small_charge",
            "large_charge",
        ),
        (
            |v| v.small_boost = v.large_boost + 0.1,
            "small_boost",
            "large_boost",
        ),
    ];
    for (change, lower, upper) in cases {
        assert_eq!(
            changed(change),
            Err(TuningError::WrongOrder { lower, upper })
        );
    }
    let equal = changed(|v| {
        v.verge_speed = v.top_speed;
        v.boost_speed = v.top_speed;
        v.drift_keep_speed = v.drift_start_speed;
        v.small_charge = v.large_charge;
        v.small_boost = v.large_boost;
    });
    assert!(equal.is_ok());
}

#[test]
fn a_knob_is_equal_to_itself_only() {
    let [first, second, ..] = KNOBS else {
        panic!("too few knobs");
    };
    assert_eq!(KNOBS.first(), Some(first));
    assert_ne!(first, second);
}

#[test]
fn a_grid_keeps_its_size() {
    let sizes = [1, 7, 10].map(|karts| GridSize::new(karts).unwrap().get());
    assert_eq!(sizes, [1, 7, 10]);
}

#[test]
fn each_kart_drives_with_the_character_of_its_vehicle() {
    let grid = Grid::filled([], GridSize::FULL);
    let race = Race::new(
        common::house(),
        grid,
        Tuning::default(),
        sim::Items::PutAway,
    );
    for (id, entrant) in race.grid().karts().zip(race.entrants().entrants()) {
        let tuning = race.tuning_of(id);
        let wanted = Tuning::default().suited(entrant.vehicle.character());
        assert_eq!(*tuning, wanted, "{entrant:?}");
    }
}
