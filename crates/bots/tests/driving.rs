#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use input::{Button, DriveInput, DrivingMode, Pedal, Steer};
use proptest::prelude::*;
use sim::{BoostCause, Event, GridSize, KartEvent, LAPS, Motion, Race, TICKS_PER_SECOND, Tuning};
use track::{Track, Way};

const HOUSE: &str = include_str!("../../../tracks/house.toml");
const COASTER: &str = include_str!("../../../tracks/coaster.toml");
const STAIRS: &str = include_str!("../../../tracks/stairs.toml");

fn race(track: &str, karts: usize) -> Race {
    let track = Arc::new(Track::parse(track).unwrap());
    let grid = GridSize::new(karts).unwrap();
    Race::new(track, grid, Tuning::default(), sim::Items::PutAway)
}

fn step(race: &mut Race, asked: &[Option<DriveInput>]) -> Vec<Event> {
    let inputs = bots::complete(race, asked);
    race.step(|kart| inputs[kart.index()])
}

/// The events of a whole race between bots, and how many times a kart left the lap by a fork.
fn whole_race(race: &mut Race) -> (Vec<Event>, usize) {
    let (mut events, mut turnings) = (Vec::new(), 0);
    let ways = |race: &Race| -> Vec<_> { race.karts().map(|(_, k)| k.progress().way).collect() };
    while race.karts().any(|(_, kart)| kart.finished().is_none()) {
        let before = ways(race);
        events.extend(step(race, &[]));
        let moved = before.into_iter().zip(ways(race));
        turnings += moved.filter(|m| *m == (Way::Lap, Way::Fork(0))).count();
        assert!(race.clock() < 130.0, "{:?}", race.ranking());
    }
    (events, turnings)
}

fn falls(events: &[Event]) -> usize {
    let fell = |e: &&Event| matches!(e, Event::Kart(_, KartEvent::Fell | KartEvent::PutBack));
    events.iter().filter(fell).count()
}

#[test]
fn ten_bots_race_cleanly_and_not_alike() {
    let mut race = race(HOUSE, 10);
    let (events, _) = whole_race(&mut race);
    // Two karts may push a third one off the road.
    assert!(falls(&events) <= 1);

    let boosted = |cause: fn(BoostCause) -> bool| {
        let karts = events.iter().filter_map(|event| match event {
            Event::Kart(kart, KartEvent::Boosted(by)) if cause(*by) => Some(kart.index()),
            _ => None,
        });
        let mut karts: Vec<_> = karts.collect();
        karts.sort_unstable();
        karts.dedup();
        karts.len()
    };
    let start = boosted(|by| by == BoostCause::Start);
    assert!((3..=8).contains(&start), "{start} good starts");
    assert!(boosted(|by| matches!(by, BoostCause::Drift(_))) >= 8);

    let touching = events.iter().filter(|e| matches!(e, Event::Contact { .. }));
    let touching = touching.count();
    assert!(touching < 12 * TICKS_PER_SECOND as usize, "{touching}");

    // Every other bot accelerates by hand.
    let times = |bold: usize| {
        let karts = race.karts().filter(|(id, _)| id.index() % 2 == bold);
        let times = karts.map(|(_, kart)| race.time_of(kart).unwrap());
        times.fold((f32::MAX, 0.0), |(a, b), t| (t.min(a), t.max(b)))
    };
    let (steady, bold) = (times(0), times(1));
    for (first, last) in [steady, bold] {
        assert!((3.0..25.0).contains(&(last - first)), "{first} {last}");
    }
    assert!(bold.0 < steady.0 - 5.0, "{bold:?} {steady:?}");
}

#[test]
fn a_bot_that_accelerates_by_hand_holds_back_in_a_drift() {
    let mut race = race(HOUSE, 2);
    let mut seen = [0, 0];
    while race.clock() < 30.0 {
        let inputs = bots::complete(&race, &[]);
        assert_eq!(inputs[0].driving, DrivingMode::Automatic);
        let (_, bold) = race.karts().nth(1).unwrap();
        let drifts = matches!(bold.motion(), Motion::Drifting { .. });
        if matches!(bold.motion(), Motion::Rolling) || drifts {
            let by_hand = inputs[1].driving == DrivingMode::Manual;
            assert_eq!(by_hand, !drifts, "{:?}", bold.motion());
            seen[usize::from(drifts)] += 1;
        }
        race.step(|kart| inputs[kart.index()]);
    }
    assert!(seen.iter().all(|ticks| *ticks > 100), "{seen:?}");
}

#[test]
fn ten_bots_ride_the_roller_coaster_and_take_off() {
    let mut race = race(COASTER, 10);
    let (mut flown, mut fell) = ([0; 10], 0);
    while race.karts().any(|(_, kart)| kart.finished().is_none()) {
        let events = step(&mut race, &[]);
        fell += falls(&events);
        for (id, kart) in race.karts() {
            flown[id.index()] += u32::from(matches!(kart.motion(), Motion::Airborne { .. }));
        }
        assert!(race.clock() < 170.0, "{:?}", race.ranking());
    }
    // A kart that is pushed may roll over in the drop.
    assert!(fell <= 2, "{fell}");
    let flying = flown.iter().filter(|t| **t > TICKS_PER_SECOND / 2).count();
    assert!(flying >= 7, "{flown:?}");
}

#[test]
fn ten_bots_go_down_the_stairs() {
    let mut race = race(STAIRS, 10);
    let (events, _) = whole_race(&mut race);
    assert_eq!(falls(&events), 0);
    let jumps = events
        .iter()
        .filter(|e| matches!(e, Event::Kart(_, KartEvent::Landed)));
    assert!(jumps.count() >= 30);
    // They race it once.
    assert!((35.0..60.0).contains(&race.clock()), "{}", race.clock());
}

#[test]
fn a_bot_that_accelerates_by_hand_lands_on_its_wheels() {
    let mut race = race(STAIRS, 2);
    let (mut braked, mut dived) = (0, 0);
    let mut landings = Vec::new();
    while race.karts().any(|(_, kart)| kart.finished().is_none()) {
        let inputs = bots::complete(&race, &[]);
        let (_, bold) = race.karts().nth(1).unwrap();
        let road = race.track().at(bold.progress().spot());
        let upright = (bold.body().orientation * glam::Vec3::Y).dot(road.up());
        if let Motion::Airborne { .. } = bold.motion() {
            // The game helps the others.
            assert_eq!(inputs[1].driving, DrivingMode::Manual);
            let brakes = inputs[1].pedal == Pedal::Brake;
            braked += u32::from(brakes);
            dived += u32::from(!brakes);
        }
        for event in race.step(|kart| inputs[kart.index()]) {
            if matches!(event, Event::Kart(kart, KartEvent::Landed) if kart.index() == 1) {
                landings.push(upright);
            }
        }
        assert!(race.clock() < 60.0);
    }
    assert!(braked > 30 && dived > 30, "{braked} {dived}");
    assert!(landings.len() >= 3);
    assert!(landings.iter().all(|up| *up > 0.97), "{landings:?}");
}

#[test]
fn bots_go_by_both_roads_of_a_fork() {
    let mut race = race(HOUSE, 10);
    let (_, turnings) = whole_race(&mut race);
    let all = 10 * LAPS as usize;
    assert!((all / 4..all * 3 / 4).contains(&turnings), "{turnings}");
}

#[test]
fn a_bot_goes_round_a_kart_that_stands_still() {
    for standing in 0..10 {
        let mut race = race(HOUSE, 10);
        let mut asked = [Some(DriveInput::default()); 10];
        for (kart, bot) in race.grid().karts().zip(&mut asked) {
            race.place(kart, 60.0 + 12.0 * kart.index() as f32);
            if kart.index() == standing {
                *bot = None;
            }
        }
        for _ in 0..12 * TICKS_PER_SECOND {
            for event in step(&mut race, &asked) {
                let is_quiet = !matches!(event, Event::Contact { .. });
                assert!(is_quiet, "bot {standing}: {event:?}");
            }
        }
        let (_, bot) = race.karts().nth(standing).unwrap();
        assert!(bot.progress().distance > 200.0, "bot {standing}");
    }
}

#[test]
fn a_bot_in_the_air_stops_its_kart_from_tumbling() {
    let brake = DriveInput {
        pedal: Pedal::Brake,
        ..DriveInput::default()
    };
    let mut seen = [0, 0];
    for steer in [-1.0, -0.5, 0.0, 0.5, 1.0] {
        let mut race = race(HOUSE, 1);
        let player = DriveInput {
            steer: Steer::new(steer),
            pedal: Pedal::Accelerate,
            ..DriveInput::default()
        };
        for _ in 0..12 * TICKS_PER_SECOND {
            let (_, kart) = race.karts().next().unwrap();
            let flies = matches!(kart.motion(), Motion::Airborne { .. });
            if flies {
                let tumbles = kart.body().spin.length() > 1.0;
                assert_eq!(bots::complete(&race, &[])[0] == brake, tumbles);
                seen[usize::from(tumbles)] += 1;
            }
            race.step(|_| if flies { brake } else { player });
        }
    }
    assert!(seen.iter().all(|ticks| *ticks > 10), "{seen:?}");
}

#[test]
fn only_karts_that_nobody_drives_are_given_to_bots() {
    let race = race(HOUSE, 3);
    let player = DriveInput {
        steer: Steer::new(-0.5),
        pedal: Pedal::Brake,
        drift: Button::Down,
        ..DriveInput::default()
    };
    let inputs = bots::complete(&race, &[None, Some(player)]);
    assert_eq!(inputs.len(), 3);
    assert_eq!(inputs[1], player);
    assert!(
        [0, 2]
            .iter()
            .all(|bot| inputs[*bot].pedal == Pedal::Accelerate)
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Whatever its player did before leaving.
    #[test]
    fn a_bot_takes_over_from_any_state(
        steers in prop::collection::vec((-1.0_f32..1.0, any::<bool>(), any::<bool>()), 1..12),
        on_fork in any::<bool>(),
    ) {
        let mut race = race(HOUSE, 1);
        let kart = race.grid().kart(0).unwrap();
        (0..4 * TICKS_PER_SECOND).for_each(|_| { step(&mut race, &[]); });
        race.place(kart, if on_fork { 415.0 } else { 30.0 });
        for (steer, drifts, brakes) in steers {
            let input = DriveInput {
                steer: Steer::new(steer),
                pedal: if brakes { Pedal::Brake } else { Pedal::Accelerate },
                drift: if drifts { Button::Down } else { Button::Up },
                ..DriveInput::default()
            };
            (0..60).for_each(|_| { step(&mut race, &[Some(input)]); });
        }
        let laps = race.kart(kart).unwrap().progress().laps;
        let taken = race.clock();
        while race.kart(kart).unwrap().progress().laps < laps + 2 {
            step(&mut race, &[]);
            prop_assert!(race.clock() < taken + 90.0);
        }
    }
}
