#![allow(clippy::unwrap_used)]

use std::sync::{Arc, LazyLock};

use input::DriveInput;
use proptest::prelude::*;
use replay::{DecodeError, Label, Playback, Setup, Standing, Tape};
use sim::{
    Bag, Brick, Drifter, Driver, Entrant, Event, Grid, GridSize, Item, KartEvent, Motion, Race,
    Slot, TICKS_PER_SECOND, Tick, Tuning, Vehicle,
};
use track::Track;

const HOUSE: &str = include_str!("../../../tracks/house.toml");
const STAIRS: &str = include_str!("../../../tracks/stairs.toml");
/// Each format. They must be read for ever, even once tracks are described another way.
const FORMATS: [&[u8]; 6] = [
    include_bytes!("tapes/1.tape"),
    include_bytes!("tapes/2.tape"),
    include_bytes!("tapes/3.tape"),
    include_bytes!("tapes/4.tape"),
    include_bytes!("tapes/5.tape"),
    include_bytes!("tapes/6.tape"),
];

fn start(karts: usize) -> Race {
    let track = Arc::new(Track::parse(HOUSE).unwrap());
    Race::new(
        track,
        GridSize::new(karts).unwrap(),
        Tuning::default(),
        sim::Items::Out,
    )
}

fn blank(race: &Race, players: usize) -> Tape {
    let setup = Setup::new(
        HOUSE,
        race.entrants().clone(),
        Tuning::default(),
        sim::Items::Out,
    );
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
        let (mut furthest, mut turned) = (0.0_f32, 0.0_f32);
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
                turned = turned.max((seen.body().steer - raced.body().steer).abs());
                if let (Motion::Drifting { charge: a, .. }, Motion::Drifting { charge: b, .. }) =
                    (seen.motion(), raced.motion())
                {
                    assert!(a.0.abs_diff(b.0) <= 6, "at tick {tick}");
                }
                assert!(seen.body().orientation.dot(raced.body().orientation).abs() > 0.99);
            }
        }
        assert!(furthest < 0.12, "{furthest}");
        assert!(turned < 0.05, "{turned}");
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
    assert!(minute < 850_000.0, "{minute} bytes for six karts");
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
fn a_tick_that_comes_again_replaces_the_first_one() {
    let mut race = start(2);
    let mut tape = blank(&race, 1);
    let asked = [DriveInput::default(); 2];
    let fell = Event::Kart(race.karts().next().unwrap().0, KartEvent::Fell);
    tape.watch(&race, &asked, &[fell]);
    assert_eq!(count(&tape), 0, "nothing happens on the grid");
    for _ in 0..3 {
        step(&mut race);
    }
    tape.watch(&race, &asked, &[]);
    for _ in 0..2 {
        tape.watch(&race, &asked, &[fell]);
        let bytes = tape.encode(&tape.label("house".into(), 0));
        assert_eq!(count(&Tape::decode(&bytes).unwrap().0), 1);
    }
}

#[test]
fn a_file_keeps_every_event_and_every_motion() {
    use sim::{Boost, BoostCause, Charge, Side};
    let mut race = start(2);
    let mut tape = blank(&race, 1);
    let [one, other] = [0, 1].map(|kart| race.grid().kart(kart).unwrap());
    let events = [
        KartEvent::Boosted(BoostCause::Start),
        KartEvent::Boosted(BoostCause::Drift(Boost::Small)),
        KartEvent::Boosted(BoostCause::Drift(Boost::Large)),
        KartEvent::Boosted(BoostCause::Pad),
        KartEvent::DriftStarted(Side::Left),
        KartEvent::DriftStarted(Side::Right),
        KartEvent::DriftEnded(None),
        KartEvent::DriftEnded(Some(Boost::Small)),
        KartEvent::DriftEnded(Some(Boost::Large)),
        KartEvent::LeftGround,
        KartEvent::Landed,
        KartEvent::Fell,
        KartEvent::PutBack,
        KartEvent::Returned,
        KartEvent::Lap(2),
        KartEvent::Finished,
        KartEvent::Struck(3.5),
    ];
    let contact = Event::Contact {
        karts: [one, other],
        normal: glam::Vec3::X,
        speed: 4.5,
    };
    let events = events.map(|event| Event::Kart(other, event)).into_iter();
    let events: Vec<_> = events.chain([contact]).collect();
    let since = Tick::new(1);
    let drifting = |by, side| Motion::Drifting {
        side,
        charge: Charge(40),
        by,
    };
    let motions = [
        Motion::OnGrid { pressed: None },
        Motion::OnGrid {
            pressed: Some(since),
        },
        Motion::Rolling,
        drifting(Drifter::Player, Side::Left),
        drifting(Drifter::Player, Side::Right),
        drifting(Drifter::Kart, Side::Left),
        drifting(Drifter::Kart, Side::Right),
        Motion::Settling,
        Motion::Airborne {
            left: race.karts().next().unwrap().1.progress().spot(),
        },
        Motion::Stranded { since },
        Motion::Respawning {
            until: Tick::new(90),
        },
        Motion::SpunOut {
            until: Tick::new(90),
        },
    ];
    for (motion, tick) in motions.iter().zip(50..) {
        let mut state = race.snapshot();
        state.tick = Tick::new(tick);
        state.karts[0].motion = *motion;
        race.restore(&state).unwrap();
        tape.watch(&race, &[DriveInput::default(); 2], &events);
    }
    let bytes = tape.encode(&tape.label("house".into(), 0));
    let mut playback = Playback::new(Arc::new(Tape::decode(&bytes).unwrap().0));
    playback.seek(Tick::new(49));
    for motion in motions {
        assert_eq!(playback.step(), events);
        assert_eq!(playback.race().karts().next().unwrap().1.motion(), motion);
    }
    assert!(playback.is_over());
}

#[test]
fn a_file_keeps_what_karts_hold() {
    let mut race = start(1);
    let mut tape = blank(&race, 1);
    let until = Tick::new(200);
    let brick = Brick {
        spot: 30.0.into(),
        offset: -1.5,
        lands: until,
    };
    let slots = Item::ALL.map(Slot::Holding);
    let slots = slots
        .into_iter()
        .chain([Slot::Empty, Slot::Drawing { until }]);
    let bags = slots.zip([None, Some(brick)].into_iter().cycle());
    let bags: Vec<_> = bags
        .map(|(slot, brick)| Bag {
            slot,
            bubble_until: until,
            brick,
        })
        .collect();
    // A tape keeps a state out of six.
    let ticks = || (48..).step_by(6).map(Tick::new);
    for (bag, tick) in bags.iter().zip(ticks()) {
        let mut state = race.snapshot();
        state.tick = tick;
        state.karts[0].bag = *bag;
        race.restore(&state).unwrap();
        tape.watch(&race, &[DriveInput::default()], &[]);
    }
    let bytes = tape.encode(&tape.label("house".into(), 0));
    let mut playback = Playback::new(Arc::new(Tape::decode(&bytes).unwrap().0));
    for (bag, tick) in bags.into_iter().zip(ticks()) {
        playback.seek(tick);
        assert_eq!(playback.race().karts().next().unwrap().1.bag, bag);
    }
}

/// How many events a tape tells.
fn count(tape: &Tape) -> usize {
    let mut playback = Playback::new(Arc::new(tape.clone()));
    let mut events = 0;
    while !playback.is_over() {
        events += playback.step().len();
    }
    events
}

#[test]
fn half_an_hour_is_kept() {
    let mut race = start(1);
    let mut tape = blank(&race, 1);
    let last = 30 * 60 * 120;
    for tick in [last, last + 1, last + 6] {
        let mut state = race.snapshot();
        state.tick = Tick::new(tick);
        race.restore(&state).unwrap();
        tape.watch(&race, &[DriveInput::default()], &[]);
        assert_eq!(tape.last(), Tick::new(last));
    }
}

#[test]
fn a_kart_stays_on_its_fork() {
    let mut race = start(1);
    let mut tape = blank(&race, 1);
    let mut state = race.snapshot();
    state.tick = Tick::new(6);
    state.karts[0].progress.way = track::Way::Fork(0);
    state.karts[0].progress.distance = 1.0;
    race.restore(&state).unwrap();
    tape.watch(&race, &[DriveInput::default()], &[]);
    let (tape, _) = Tape::decode(&tape.encode(&tape.label("house".into(), 0))).unwrap();
    let mut playback = Playback::new(Arc::new(tape));
    playback.seek(Tick::new(6));
    let way = playback.race().karts().next().unwrap().1.progress().way;
    assert_eq!(way, track::Way::Fork(0));
}

#[test]
fn the_players_are_among_the_karts() {
    let tape = blank(&start(2), 2);
    assert_eq!(tape.source(), HOUSE);
    let read = |players| {
        let mut label = tape.label("house".into(), 0);
        label.standings = vec![label.standings[0]; players];
        Tape::decode(&tape.encode(&label)).map(|(tape, _)| tape.players())
    };
    assert_eq!(read(2).unwrap(), 0..2);
    for players in [0, 3] {
        assert_eq!(read(players), Err(DecodeError::Invalid("players")));
    }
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

/// Everyone in every vehicle, for eleven seconds after the start of a track with storeys.
fn everyone() -> (Tape, Label) {
    let entrants = Driver::ALL.iter().zip(Vehicle::ALL.iter().cycle());
    let entrants = entrants.map(|(driver, vehicle)| Entrant {
        driver: *driver,
        vehicle: *vehicle,
    });
    let grid = Grid::try_from(entrants.collect::<Vec<_>>()).unwrap();
    let setup = Setup::new(STAIRS, grid, Tuning::default(), sim::Items::Out).unwrap();
    let mut race = setup.race();
    let mut tape = Tape::new(&setup, 0..2);
    let struck = Event::Kart(race.karts().next().unwrap().0, KartEvent::Struck(3.5));
    for tick in 0..14 * 120 {
        let (inputs, mut events) = step(&mut race);
        if tick == 700 {
            events.push(struck);
        }
        tape.watch(&race, &inputs, &events);
    }
    let label = tape.label("stairs".into(), 1_798_500_000);
    (tape, label)
}

/// Only when a format is added, for its own file.
#[test]
#[ignore = "writes the file that the next test reads"]
fn write_the_file_of_this_format() {
    let (tape, label) = everyone();
    std::fs::write("tests/tapes/6.tape", tape.encode(&label)).unwrap();
}

#[test]
fn every_format_is_still_read() {
    let news = [
        ("house", false, false, false),
        ("house", true, false, false),
        ("house", true, true, false),
        ("house", true, true, false),
        ("stairs", true, true, false),
        ("stairs", true, true, true),
    ];
    for (file, news) in FORMATS.into_iter().zip(news) {
        let (track, struck, alone, found) = read(file);
        assert_eq!((track.as_str(), struck, alone, found), news);
    }
}

/// The track of the file, whether karts hit walls in it, whether they drift alone, and
/// whether they find items.
fn read(file: &[u8]) -> (String, bool, bool, bool) {
    let (tape, label) = Tape::decode(file).unwrap();
    assert_eq!(label.raced_at, 1_798_500_000);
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
    let (mut happened, mut drifts_alone, mut finds) = (Vec::new(), false, false);
    let is_alone = |kart: &sim::Kart| {
        matches!(
            kart.motion(),
            Motion::Drifting {
                by: Drifter::Kart,
                ..
            }
        )
    };
    while !playback.is_over() {
        happened.extend(playback.step());
        drifts_alone |= playback.race().karts().any(|(_, kart)| is_alone(kart));
        let mut karts = playback.race().karts();
        finds |= karts.any(|(_, kart)| matches!(kart.bag.slot, Slot::Holding(_)));
    }
    let gone = playback
        .race()
        .karts()
        .zip(from)
        .map(|((_, kart), from)| kart.body().position.distance(from));
    let gone: Vec<_> = gone.collect();
    assert!(length > 400.0, "{length}");
    assert!(gone.iter().all(|gone| *gone > 4.0), "{gone:?}");
    assert!(!happened.is_empty());
    let struck = |event: &Event| matches!(event, Event::Kart(_, KartEvent::Struck(3.5)));
    (
        label.track,
        happened.iter().any(struck),
        drifts_alone,
        finds,
    )
}

/// Two karts at the start, which is quick to read.
static SHORT: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut race = start(2);
    let mut early = race.snapshot();
    early.tick = Tick::new(330);
    race.restore(&early).unwrap();
    let mut tape = blank(&race, 1);
    for _ in 0..90 {
        let (inputs, events) = step(&mut race);
        tape.watch(&race, &inputs, &events);
    }
    tape.encode(&tape.label("house".into(), 1))
});

proptest! {
    // The fuzz target of the tape tries many more.
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn a_damaged_file_is_refused_or_played(
        at in 0..SHORT.len(),
        byte: u8,
        cut in 0..SHORT.len(),
    ) {
        let mut bytes = SHORT.clone();
        bytes[at] = byte;
        if let Ok((tape, label)) = Tape::decode(&bytes) {
            tape.label(label.track, 0);
            let mut playback = Playback::new(Arc::new(tape));
            playback.seek(Tick::new(320));
            for _ in 0..100 {
                playback.step();
            }
        }
        prop_assert!(Tape::decode(&SHORT[..cut]).is_err());
    }
}

#[test]
fn a_file_longer_than_half_an_hour_is_refused() {
    let half_an_hour = 30 * 60 * TICKS_PER_SECOND;
    let ending_at = |tick: u32| {
        let mut bytes = SHORT.clone();
        let (tape, _) = Tape::decode(&bytes).unwrap();
        let last = tape.last().count().to_le_bytes();
        let at = bytes.windows(4).rposition(|four| four == last).unwrap();
        bytes[at..at + 4].copy_from_slice(&tick.to_le_bytes());
        Tape::decode(&bytes).map(|(tape, _)| tape.last())
    };
    assert_eq!(ending_at(half_an_hour).unwrap(), Tick::new(half_an_hour));
    assert_eq!(
        ending_at(half_an_hour + 1).err(),
        Some(DecodeError::Invalid("length of the race"))
    );
}

#[test]
fn another_file_is_refused() {
    let refused = |bytes: &[u8]| Tape::decode(bytes).err();
    assert_eq!(refused(b"KART\x05\x00"), Some(DecodeError::NotARecording));
    for format in [0, 7] {
        let mut unknown = FORMATS[0].to_vec();
        unknown[4] = format;
        assert_eq!(refused(&unknown), Some(DecodeError::Format(format.into())));
    }
    let longer = [FORMATS[0], &[0]].concat();
    assert_eq!(refused(&longer), Some(DecodeError::Trailing));
}
