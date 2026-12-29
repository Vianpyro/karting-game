#![allow(clippy::unwrap_used)]

use std::sync::{Arc, LazyLock};

use input::DriveInput;
use proptest::prelude::*;
use replay::{DecodeError, Label, Playback, Setup, Standing, Tape};
use sim::{Driver, Entrant, Event, Grid, GridSize, KartEvent, Motion, Race, Tick, Tuning, Vehicle};
use track::Track;

const HOUSE: &str = include_str!("../../../tracks/house.toml");
/// The first format, from version 0.28 on. It must be read for ever, even once tracks are described
/// another way.
const FIRST: &[u8] = include_bytes!("tapes/1.tape");

fn start(karts: usize) -> Race {
    let track = Arc::new(Track::parse(HOUSE).unwrap());
    Race::new(track, GridSize::new(karts).unwrap(), Tuning::default())
}

fn blank(race: &Race, players: usize) -> Tape {
    let setup = Setup::new(HOUSE, race.entrants().clone(), Tuning::default());
    Tape::new(&setup.unwrap(), 0..players)
}

/// Every kart steers late and hard, so that they drift, touch and fall.
fn step(race: &mut Race) -> (Vec<DriveInput>, Vec<Event>) {
    let tick = race.tick().count() as usize;
    let mut inputs = bots(race);
    for (kart, input) in inputs.iter_mut().enumerate() {
        if (tick / 90 + kart).is_multiple_of(5) {
            input.drift = input::Button::Down;
            input.steer = input::Steer::new(if kart % 2 == 0 { 1.0 } else { -1.0 });
        }
    }
    let events = race.step(|kart| inputs[kart.index()]);
    (inputs, events)
}

/// Full speed along the road.
fn bots(race: &Race) -> Vec<DriveInput> {
    let steer = |kart: &sim::Kart| {
        let ahead = race.track().at(kart.progress().distance + 12.0);
        let to = (ahead.position - kart.body().position).normalize();
        to.dot(race.track().at(kart.progress().distance).right) * 2.0
    };
    let input = |kart| DriveInput {
        steer: input::Steer::new(steer(kart)),
        pedal: input::Pedal::Accelerate,
        ..Default::default()
    };
    race.karts().map(|(_, kart)| input(kart)).collect()
}

/// A tape, each state of its race and what happened during each tick.
struct Raced {
    tape: Tape,
    races: Vec<Race>,
    asked: Vec<Vec<DriveInput>>,
    events: Vec<Vec<Event>>,
}

static RACED: LazyLock<Raced> = LazyLock::new(|| {
    let mut race = start(6);
    let mut tape = blank(&race, 2);
    let (mut races, mut events) = (vec![race.clone()], vec![Vec::new()]);
    let mut asked = vec![vec![DriveInput::default(); 6]];
    for _ in 0..60 * 120 {
        let (inputs, now) = step(&mut race);
        tape.watch(&race, &inputs, &now);
        races.push(race.clone());
        asked.push(inputs);
        events.push(now);
    }
    Raced {
        tape,
        races,
        asked,
        events,
    }
});

fn label() -> Label {
    RACED.tape.label("house".into(), 1_798_500_000)
}

#[test]
fn a_tape_looks_like_its_race() {
    let raced = &*RACED;
    let bytes = raced.tape.encode(&label());
    for tape in [raced.tape.clone(), Tape::decode(&bytes).unwrap().0] {
        let mut playback = Playback::new(Arc::new(tape));
        let mut furthest = 0.0_f32;
        while !playback.is_over() {
            let events = playback.step();
            let tick = playback.race().tick().count() as usize;
            assert_eq!(events.len(), raced.events[tick].len());
            assert_eq!(playback.asked().len(), 6);
            let is_known = |ago: usize| {
                let mut pairs = raced.asked[tick - ago].iter().zip(playback.asked());
                pairs.all(|(raced, seen)| {
                    let turned = raced.steer.get() - seen.steer.get();
                    turned.abs() < 1e-3 && (raced.pedal, raced.drift) == (seen.pedal, seen.drift)
                })
            };
            assert!((0..6.min(tick + 1)).any(is_known), "at tick {tick}");
            for ((_, seen), (_, raced)) in playback.race().karts().zip(raced.races[tick].karts()) {
                let is_waiting =
                    |kart: &sim::Kart| matches!(kart.motion(), Motion::Respawning { .. });
                assert_eq!(is_waiting(seen), is_waiting(raced));
                let away = seen.body().position.distance(raced.body().position);
                furthest = furthest.max(away);
                assert!(seen.body().orientation.dot(raced.body().orientation).abs() > 0.99);
            }
        }
        assert!(furthest < 0.12, "{furthest}");
        let fell = |event: &Event| matches!(event, Event::Kart(_, KartEvent::Fell));
        assert!(raced.events.iter().flatten().any(fell));
    }
}

#[test]
fn a_file_is_small_and_keeps_its_label() {
    let bytes = RACED.tape.encode(&label());
    let (tape, read) = Tape::decode(&bytes).unwrap();
    assert_eq!(read, label());
    assert_eq!(Label::decode(&bytes).unwrap(), label());
    assert_eq!(tape.encode(&read).len(), bytes.len());
    let minute = bytes.len() as f32;
    assert!(minute < 700_000.0, "{minute} bytes for six karts");
}

#[test]
fn a_label_tells_the_place_and_the_time_of_each_player() {
    let race = start(3);
    let mut tape = blank(&race, 2);
    let mut last = race.snapshot();
    last.tick = Tick::new(4000);
    for (kart, (laps, finished)) in [(1, None), (3, Some(3900)), (3, Some(3700))]
        .into_iter()
        .enumerate()
    {
        last.karts[kart].progress.laps = laps;
        last.karts[kart].finished = finished.map(Tick::new);
    }
    let mut race = race;
    race.restore(&last).unwrap();
    tape.watch(&race, &[DriveInput::default(); 3], &[]);
    let label = tape.label("house".into(), 7);
    let second = race.time_of(race.karts().nth(1).unwrap().1);
    assert!(second.is_some());
    let expected = [
        Standing {
            place: 3,
            time: None,
        },
        Standing {
            place: 2,
            time: second,
        },
    ];
    assert_eq!(label.standings, expected);
}

#[test]
fn what_the_server_takes_back_is_forgotten() {
    let mut race = start(2);
    let mut tape = blank(&race, 1);
    let early = race.snapshot();
    let run = |race: &mut Race, tape: &mut Tape, ticks: usize| {
        for _ in 0..ticks {
            let (inputs, events) = step(race);
            tape.watch(race, &inputs, &events);
        }
    };
    run(&mut race, &mut tape, 600);
    let once = tape.encode(&label());
    race.restore(&early).unwrap();
    run(&mut race, &mut tape, 600);
    assert!(tape.encode(&label()) == once);
}

#[test]
fn a_playback_goes_to_any_tick_and_stays_at_the_end() {
    let mut playback = Playback::new(Arc::new(RACED.tape.clone()));
    playback.seek(Tick::new(1003));
    let there = playback.race().fingerprint();
    playback.seek(Tick::new(1000));
    (0..3).for_each(|_| _ = playback.step());
    assert_eq!(playback.race().fingerprint(), there);
    playback.seek(Tick::new(u32::MAX));
    assert!(playback.is_over());
    let last = playback.race().tick();
    assert!(playback.step().is_empty());
    assert_eq!(playback.race().tick(), last);
}

/// Everyone in every vehicle, for three seconds after the start.
fn first() -> (Tape, Label) {
    let entrants = Driver::ALL.iter().zip(Vehicle::ALL.iter().cycle());
    let entrants = entrants.map(|(driver, vehicle)| Entrant {
        driver: *driver,
        vehicle: *vehicle,
    });
    let grid = Grid::try_from(entrants.collect::<Vec<_>>()).unwrap();
    let mut race = start(10).with(grid);
    let mut tape = blank(&race, 2);
    for _ in 0..6 * 120 {
        let (inputs, events) = step(&mut race);
        tape.watch(&race, &inputs, &events);
    }
    let label = tape.label("house".into(), 1_798_500_000);
    (tape, label)
}

/// Only when a format is added, for its own file.
#[test]
#[ignore = "writes the file that the next test reads"]
fn write_the_file_of_this_format() {
    let (tape, label) = first();
    std::fs::write("tests/tapes/1.tape", tape.encode(&label)).unwrap();
}

#[test]
fn the_first_format_is_still_read() {
    let (tape, label) = Tape::decode(FIRST).unwrap();
    assert_eq!(
        (label.raced_at, label.track.as_str()),
        (1_798_500_000, "house")
    );
    assert_eq!(label.standings.len(), 2);
    assert_eq!(tape.players(), 0..2);
    let mut playback = Playback::new(Arc::new(tape));
    let race = playback.race();
    let names = race.entrants().entrants().iter();
    let names: Vec<_> = names
        .map(|one| format!("{:?} {:?}", one.driver, one.vehicle))
        .collect();
    let expected = [
        "Helmet Clockwork",
        "Aviator Soapbox",
        "Chef Racer",
        "Crown Tractor",
        "Beanie Clockwork",
        "Straw Soapbox",
        "Buns Racer",
        "Curls Tractor",
        "Wizard Clockwork",
        "Propeller Soapbox",
    ];
    assert_eq!(names, expected);
    let length = race.track().length();
    let from: Vec<_> = race.karts().map(|(_, kart)| kart.body().position).collect();
    let mut happened = 0;
    while !playback.is_over() {
        happened += playback.step().len();
    }
    let gone = playback
        .race()
        .karts()
        .zip(from)
        .map(|((_, kart), from)| kart.body().position.distance(from));
    let gone: Vec<_> = gone.collect();
    assert!(length > 400.0, "{length}");
    assert!(gone.iter().all(|gone| *gone > 5.0), "{gone:?}");
    assert!(happened > 0);
}

proptest! {
    #[test]
    fn a_damaged_file_is_refused_or_played(at in 0..FIRST.len(), byte: u8, cut in 0..FIRST.len()) {
        let mut bytes = FIRST.to_vec();
        bytes[at] = byte;
        if let Ok((tape, label)) = Tape::decode(&bytes) {
            tape.label(label.track, 0);
            let mut playback = Playback::new(Arc::new(tape));
            while !playback.is_over() {
                playback.step();
            }
        }
        prop_assert!(Tape::decode(&bytes[..cut]).is_err());
    }
}

#[test]
fn another_file_is_refused() {
    let refused = |bytes: &[u8]| Tape::decode(bytes).err();
    assert_eq!(refused(b"KART\x05\x00"), Some(DecodeError::NotARecording));
    let mut later = FIRST.to_vec();
    later[4] = 2;
    assert_eq!(refused(&later), Some(DecodeError::Format(2)));
    let longer = [FIRST, &[0]].concat();
    assert_eq!(refused(&longer), Some(DecodeError::Trailing));
}
