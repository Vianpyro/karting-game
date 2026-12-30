#![allow(clippy::unwrap_used)]

use input::{Button, DriveInput, DrivingMode, Pedal, Steer, Throw};
use proptest::prelude::*;
use replay::{DecodeError, Divergence, Intervention, MAX_TICKS, Recording, Setup, Timeline};
use sim::{Entrant, Grid, GridSize, KartId, TICKS_PER_SECOND, Tuning, Values};

const HOUSE: &str = include_str!("../../../tracks/house.toml");
const SECOND: usize = TICKS_PER_SECOND as usize;

fn setup(karts: usize) -> Setup {
    let grid = GridSize::new(karts).unwrap();
    Setup::new(HOUSE, grid, Tuning::default(), sim::Items::Out).unwrap()
}

fn kart(timeline: &Timeline, index: usize) -> KartId {
    timeline.race().grid().karts().nth(index).unwrap()
}

/// Inputs that change often, different for each kart.
fn inputs(tick: usize, karts: usize) -> Vec<DriveInput> {
    let input = |kart: usize| {
        let phase = (tick / 40 + kart * 3) % 8;
        DriveInput {
            steer: Steer::new((phase as f32 - 3.5) / 5.0),
            pedal: match phase {
                0 => Pedal::Brake,
                1 => Pedal::Coast,
                _ => Pedal::Accelerate,
            },
            driving: if phase == 2 {
                DrivingMode::Manual
            } else {
                DrivingMode::Automatic
            },
            drift: if phase > 4 { Button::Down } else { Button::Up },
            item: match phase {
                2 => Some(Throw::Forward),
                3 => Some(Throw::Backward),
                _ => None,
            },
        }
    };
    (0..karts).map(input).collect()
}

fn slow() -> Tuning {
    Tuning::new(Values {
        top_speed: 12.0,
        ..Values::default()
    })
    .unwrap()
}

/// Drives for this long, with every kind of change made by hand.
fn driven(karts: usize, ticks: usize) -> Timeline {
    let mut timeline = Timeline::new(setup(karts));
    let last = kart(&timeline, karts - 1);
    for tick in 0..ticks {
        let changes: &[Intervention] = match tick {
            450 => &[Intervention::Tune(slow())],
            500 => &[Intervention::Place {
                kart: last,
                distance: 80.0,
            }],
            600..640 => &[Intervention::Hold(last)],
            _ => &[],
        };
        timeline.drive(&inputs(tick, karts), changes);
    }
    timeline
}

#[test]
fn every_tick_can_be_reached_again() {
    let mut timeline = Timeline::new(setup(4));
    let mut prints = vec![timeline.race().fingerprint()];
    for tick in 0..900 {
        timeline.drive(&inputs(tick, 4), &[]);
        prints.push(timeline.race().fingerprint());
    }
    for tick in [900, 0, 1, 119, 120, 121, 500, 899, 240, 900] {
        timeline.seek(tick);
        assert_eq!(timeline.tick(), tick);
        assert_eq!(timeline.race().fingerprint(), prints[tick], "tick {tick}");
    }
    timeline.seek(5000);
    assert_eq!(timeline.tick(), 900);
    assert!(timeline.replay().is_none());
}

#[test]
fn the_same_events_happen_when_playing_again() {
    let mut timeline = Timeline::new(setup(3));
    let mut events = Vec::new();
    for tick in 0..1200 {
        events.push(timeline.drive(&inputs(tick, 3), &[]));
    }
    assert!(events.iter().any(|e| !e.is_empty()));
    timeline.seek(0);
    let again: Vec<_> = std::iter::from_fn(|| timeline.replay())
        .take(1201)
        .collect();
    assert_eq!(events, again);
}

#[test]
fn driving_from_the_past_forgets_the_future() {
    let mut timeline = driven(2, 1000);
    timeline.seek(300);
    let forward = DriveInput {
        pedal: Pedal::Accelerate,
        ..DriveInput::default()
    };
    for _ in 0..200 {
        timeline.drive(&[forward; 2], &[]);
    }
    assert_eq!((timeline.tick(), timeline.recording().len()), (500, 500));
    assert!(timeline.recording().interventions().is_empty());
    assert_eq!(timeline.recording().inputs(299), inputs(299, 2));
    assert_eq!(timeline.recording().inputs(300), [forward; 2]);
    assert!(timeline.recording().inputs(500).is_empty());

    let end = timeline.race().fingerprint();
    timeline.seek(500);
    assert_eq!(timeline.race().fingerprint(), end);
    let (mut opened, divergence) = Timeline::open(timeline.recording().clone());
    assert_eq!(divergence, None);
    opened.seek(500);
    assert_eq!(opened.race().fingerprint(), end);
}

#[test]
fn changes_made_by_hand_are_applied() {
    let mut timeline = driven(2, 1000);
    assert_eq!(timeline.recording().interventions().len(), 42);
    let last = kart(&timeline, 1);
    timeline.seek(450);
    assert_eq!(timeline.race().tuning(), &Tuning::default());
    timeline.replay();
    assert_eq!(timeline.race().tuning(), &slow());

    timeline.seek(501);
    let placed = timeline.race().kart(last).unwrap().progress().distance;
    assert!((placed - 80.0).abs() < 0.5, "{placed}");

    timeline.seek(600);
    let held = *timeline.race().kart(last).unwrap();
    timeline.seek(640);
    assert_eq!(timeline.race().kart(last), Some(&held));
    timeline.replay();
    assert_ne!(timeline.race().kart(last), Some(&held));
}

#[test]
fn a_placed_distance_is_brought_inside_the_track() {
    let mut timeline = Timeline::new(setup(1));
    let id = kart(&timeline, 0);
    let length = timeline.race().track().length();
    for (asked, kept) in [
        (length + 5.0, 5.0),
        (-5.0, length - 5.0),
        (f32::NAN, 0.0),
        (-1e-9, 0.0),
    ] {
        let change = Intervention::Place {
            kart: id,
            distance: asked,
        };
        timeline.drive(&[], &[change]);
        let (_, recorded) = timeline.recording().interventions().last().unwrap();
        let Intervention::Place { distance, .. } = recorded else {
            panic!("{recorded:?}");
        };
        assert!((distance - kept).abs() < 0.01, "{asked}: {distance}");
    }
    let bytes = timeline.recording().encode();
    assert!(Recording::decode(&bytes).is_ok());
}

#[test]
fn a_new_start_keeps_no_past() {
    let timeline = driven(2, 700).again();
    assert!(timeline.recording().is_empty());
    assert_eq!(timeline.tick(), 0);
    let fresh = Timeline::new(setup(2));
    assert_eq!(timeline.race().fingerprint(), fresh.race().fingerprint());
}

#[test]
fn a_file_gives_the_same_race() {
    let timeline = driven(3, 1000);
    assert!(!timeline.recording().is_empty());
    let bytes = timeline.recording().encode();
    let recording = Recording::decode(&bytes).unwrap();
    assert_eq!(recording.encode(), bytes);
    assert_eq!(recording.setup().source(), HOUSE);
    assert_eq!(recording.setup().grid().get(), 3);
    for tick in 0..=1000 {
        assert_eq!(recording.inputs(tick), timeline.recording().inputs(tick));
    }

    let (mut opened, divergence) = Timeline::open(recording);
    assert_eq!((opened.tick(), divergence), (0, None));
    opened.seek(1000);
    assert_eq!(opened.race().fingerprint(), timeline.race().fingerprint());
}

#[test]
fn a_file_tells_whether_there_were_items() {
    let grid = GridSize::new(1).unwrap();
    for items in [sim::Items::Out, sim::Items::PutAway] {
        let setup = Setup::new(HOUSE, grid, Tuning::default(), items).unwrap();
        let bytes = Timeline::new(setup).recording().encode();
        let read = Recording::decode(&bytes).unwrap();
        assert_eq!(read.setup().items(), items);
    }
}

/// Where the inputs start in a file.
fn head(karts: usize) -> usize {
    let tuning = sim::KNOBS.len() * 4;
    4 + 2 + 4 + HOUSE.len() + 1 + 3 * karts + 1 + tuning + 4 + 4
}

#[test]
fn a_race_that_differs_is_noticed() {
    let mut bytes = driven(2, 1000).recording().encode();
    let checkpoints = head(2) + 1000 * 2 * 5;
    bytes[checkpoints + 3 * 8] ^= 1;
    let (_, divergence) = Timeline::open(Recording::decode(&bytes).unwrap());
    assert_eq!(divergence, Some(Divergence { second: 3 }));
}

#[test]
fn a_damaged_file_is_refused() {
    let bytes = driven(1, 700).recording().encode();
    let refused = |bytes: &[u8]| Recording::decode(bytes).unwrap_err();
    for length in (0..4)
        .chain(4..head(1))
        .chain([head(1) + 7, bytes.len() - 1])
    {
        let expected = if length < 4 {
            DecodeError::NotARecording
        } else {
            DecodeError::Truncated
        };
        assert_eq!(refused(&bytes[..length]), expected, "{length} bytes");
    }
    let with = |at: usize, new: &[u8]| {
        let mut changed = bytes.clone();
        changed[at..at + new.len()].copy_from_slice(new);
        refused(&changed)
    };
    assert_eq!(with(0, b"C"), DecodeError::NotARecording);
    assert_eq!(with(4, &[13, 0]), DecodeError::Format(13));
    assert_eq!(with(6, &[255; 4]), DecodeError::Invalid("track length"));
    assert_eq!(with(10, &[255]), DecodeError::Invalid("track text"));
    assert!(matches!(with(10, b"?"), DecodeError::Track(_)));
    let grid = 10 + HOUSE.len();
    assert_eq!(with(grid, &[11]), DecodeError::Invalid("grid"));
    assert_eq!(with(grid + 1, &[99]), DecodeError::Invalid("vehicle"));
    assert_eq!(with(grid + 2, &[99]), DecodeError::Invalid("driver"));
    assert_eq!(with(grid + 3, &[1]), DecodeError::Invalid("grid"));
    assert_eq!(
        with(grid + 4, &[7]),
        DecodeError::Invalid("choice of items")
    );
    let nan = f32::NAN.to_le_bytes();
    assert!(matches!(with(grid + 5, &nan), DecodeError::Tuning(_)));
    assert_eq!(
        with(head(1) - 8, &[255; 4]),
        DecodeError::Invalid("duration")
    );
    assert_eq!(with(head(1) - 4, &[255; 4]), DecodeError::Truncated);
    assert_eq!(with(head(1), &nan), DecodeError::Invalid("steering"));
    let two = 2.0_f32.to_le_bytes();
    assert_eq!(with(head(1), &two), DecodeError::Invalid("steering"));
    assert_eq!(with(head(1) + 4, &[0b11]), DecodeError::Invalid("pedal"));
    assert_eq!(with(head(1) + 4, &[3 << 3]), DecodeError::Invalid("item"));

    let changes = head(1) + 700 * 5 + 5 * 8;
    assert_eq!(with(changes, &[255; 4]), DecodeError::Invalid("tick"));
    let after = 700_u32.to_le_bytes();
    assert_eq!(with(changes, &after), DecodeError::Invalid("tick"));
    assert_eq!(with(changes + 4, &[7]), DecodeError::Invalid("change"));
    let place = changes + 5 + sim::KNOBS.len() * 4;
    let early = 3_u32.to_le_bytes();
    assert_eq!(
        with(place, &early),
        DecodeError::Invalid("order of changes")
    );
    assert_eq!(with(place + 5, &[1]), DecodeError::Invalid("kart"));
    assert_eq!(with(place + 6, &nan), DecodeError::Invalid("distance"));

    let mut longer = bytes.clone();
    longer.push(0);
    assert_eq!(refused(&longer), DecodeError::Trailing);
}

#[test]
fn driving_from_a_change_forgets_it() {
    let mut timeline = driven(1, 460);
    assert_eq!(timeline.recording().interventions().len(), 1);
    timeline.seek(450);
    timeline.drive(&[], &[]);
    assert!(timeline.recording().interventions().is_empty());
}

#[test]
fn a_file_keeps_the_tuning_of_the_start() {
    let setup = Setup::new(
        HOUSE,
        GridSize::new(1).unwrap(),
        slow(),
        sim::Items::PutAway,
    )
    .unwrap();
    let bytes = Timeline::new(setup).recording().encode();
    let recording = Recording::decode(&bytes).unwrap();
    assert_eq!(recording.setup().tuning(), &slow());
}

#[test]
fn a_file_keeps_the_entrants() {
    let entrants: Vec<_> = (3..10).map(Entrant::of_place).collect();
    let grid = Grid::try_from(entrants).unwrap().shuffled(|_| 0);
    let setup = Setup::new(HOUSE, grid.clone(), Tuning::default(), sim::Items::PutAway).unwrap();
    let bytes = Timeline::new(setup).recording().encode();
    let recording = Recording::decode(&bytes).unwrap();
    assert_eq!(recording.setup().entrants(), &grid);
    assert_eq!(recording.setup().race().entrants(), &grid);

    let place = 4 + 2 + 4 + HOUSE.len() + 1 + 2;
    let mut twice = bytes;
    twice[place] = twice[place + 3];
    let refused = Recording::decode(&twice).unwrap_err();
    assert_eq!(refused, DecodeError::Invalid("grid"));
}

#[test]
fn a_race_run_elsewhere_is_recorded() {
    let setup = setup(3);
    let mut race = setup.race();
    let mut recording = Recording::new(setup);
    for tick in 0..3 * SECOND {
        let mut asked = inputs(tick, 3);
        race.step(|kart| asked[kart.index()]);
        if asked[2] == DriveInput::default() {
            asked.pop();
        }
        recording.add(&asked, &race);
    }
    assert_eq!(recording.len(), 3 * SECOND);
    let (mut again, divergence) = Timeline::open(recording.clone());
    assert_eq!(divergence, None);
    again.seek(usize::MAX);
    assert_eq!(again.race().fingerprint(), race.fingerprint());

    let other = Setup::new(
        HOUSE,
        GridSize::new(3).unwrap(),
        slow(),
        sim::Items::PutAway,
    )
    .unwrap();
    let mut wrong = Recording::new(other);
    let mut race = recording.setup().race();
    for tick in 0..4 * SECOND {
        let asked = inputs(tick, 3);
        race.step(|kart| asked[kart.index()]);
        wrong.add(&asked, &race);
    }
    assert!(Timeline::open(wrong).1.is_some(), "every second is checked");
}

#[test]
fn half_an_hour_is_recorded_at_most() {
    assert_eq!(MAX_TICKS, 30 * 60 * SECOND);
    let mut timeline = Timeline::new(setup(1));
    for _ in 0..MAX_TICKS + SECOND {
        timeline.drive(&[], &[]);
    }
    assert_eq!(timeline.tick(), MAX_TICKS + SECOND);
    assert_eq!(timeline.recording().len(), MAX_TICKS);
    timeline.seek(usize::MAX);
    assert_eq!(timeline.tick(), MAX_TICKS);
}

#[test]
fn an_empty_race_has_no_changes() {
    let bytes = Timeline::new(setup(1)).recording().encode();
    assert!(Recording::decode(&bytes).unwrap().is_empty());
    let mut changed = bytes.clone();
    changed[head(1) - 4] = 1;
    changed.extend([0; 6]);
    assert_eq!(
        Recording::decode(&changed).unwrap_err(),
        DecodeError::Invalid("tick")
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn going_back_and_driving_on_never_breaks_a_recording(
        karts in 1..=4_usize,
        moves in prop::collection::vec((0..400_usize, 1..300_usize, -2000.0..2000.0_f32), 1..6),
    ) {
        let mut timeline = Timeline::new(setup(karts));
        for (seek, ticks, distance) in moves {
            timeline.seek(seek);
            let last = kart(&timeline, karts - 1);
            for tick in 0..ticks {
                let place = Intervention::Place { kart: last, distance };
                let changes: &[_] = if tick == ticks / 2 { &[place] } else { &[] };
                timeline.drive(&inputs(tick, karts), changes);
            }
        }
        let end = timeline.race().fingerprint();
        let decoded = Recording::decode(&timeline.recording().encode()).unwrap();
        prop_assert_eq!(decoded.len(), timeline.recording().len());
        prop_assert_eq!(decoded.len() / SECOND, timeline.recording().len() / SECOND);
        let (mut opened, divergence) = Timeline::open(decoded);
        prop_assert_eq!(divergence, None);
        opened.seek(usize::MAX);
        prop_assert_eq!(opened.race().fingerprint(), end);
    }

    #[test]
    fn no_bytes_crash_the_reader(bytes in prop::collection::vec(any::<u8>(), 0..200)) {
        let mut file = b"KART\x02\x00".to_vec();
        file.extend(&bytes);
        prop_assert!(Recording::decode(&file).is_err());
        prop_assert!(Recording::decode(&bytes).is_err());
    }
}
