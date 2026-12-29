//! What a race tells about itself, and how it can be altered by hand.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use glam::Vec3;
use input::{Button, DriveInput, Pedal, Steer};
use sim::{
    Boost, BoostCause, Event, GridSize, KartEvent, KartId, Motion, Race, Side, TICKS_PER_SECOND,
    Tuning, Values,
};

const TICK: f32 = 1.0 / TICKS_PER_SECOND as f32;

fn only(race: &Race) -> KartId {
    race.grid().karts().next().unwrap()
}

fn run(race: &mut Race, seconds: f32, input: impl Fn(&Race) -> DriveInput) -> Vec<KartEvent> {
    let mut events = Vec::new();
    for _ in 0..(seconds * TICKS_PER_SECOND as f32) as u32 {
        let input = input(race);
        events.extend(race.step(|_| input).into_iter().filter_map(|e| match e {
            Event::Kart(_, event) => Some(event),
            Event::Contact { .. } => None,
        }));
    }
    events
}

fn drive(race: &Race) -> DriveInput {
    pilot(first(race), race.track(), 0.0)
}

fn drift(race: &Race) -> DriveInput {
    DriveInput {
        steer: Steer::new(1.0),
        drift: Button::Down,
        ..drive(race)
    }
}

/// Wide enough for any drift.
fn plain() -> Race {
    race(&ring(400.0, 30.0, "", |_| 0.0), 1)
}

#[test]
fn a_drift_tells_its_start_its_end_and_its_boost() {
    let mut race = plain();
    run(&mut race, 6.0, drive);
    assert_eq!(
        run(&mut race, 1.1, drift),
        [KartEvent::DriftStarted(Side::Right)]
    );
    let Motion::Drifting { charge, .. } = first(&race).motion() else {
        panic!("not drifting");
    };
    assert!((1.0..1.1).contains(&charge.seconds()));
    assert_eq!(first(&race).boost_left(race.tick()), 0.0);
    assert_eq!(
        run(&mut race, 0.1, drive),
        [
            KartEvent::DriftEnded(Some(Boost::Small)),
            KartEvent::Boosted(BoostCause::Drift(Boost::Small))
        ]
    );
    assert!((first(&race).boost_left(race.tick()) - 0.5).abs() < 0.02);
}

#[test]
fn a_drift_too_slow_ends_without_a_boost() {
    let mut race = plain();
    run(&mut race, 6.0, drive);
    run(&mut race, 0.5, drift);
    let events = run(&mut race, 1.0, |race| DriveInput {
        pedal: Pedal::Brake,
        ..drift(race)
    });
    assert_eq!(events[0], KartEvent::DriftEnded(None));
}

#[test]
fn a_good_start_tells_its_boost() {
    let mut race = race(&house(), 1);
    let events = run(&mut race, 3.1, |race| DriveInput {
        drift: if race.clock() > -0.3 {
            Button::Down
        } else {
            Button::Up
        },
        ..DriveInput::default()
    });
    assert_eq!(events, [KartEvent::Boosted(BoostCause::Start)]);
}

#[test]
fn a_fall_tells_each_of_its_steps() {
    let mut race = race(&house(), 1);
    let events = run(&mut race, 12.0, |race| DriveInput {
        steer: Steer::STRAIGHT,
        ..drive(race)
    });
    let of_the_fall: Vec<_> = events
        .into_iter()
        .filter(|e| !matches!(e, KartEvent::Lap(_) | KartEvent::Boosted(_)))
        .take(3)
        .collect();
    assert_eq!(
        of_the_fall,
        [KartEvent::LeftGround, KartEvent::Fell, KartEvent::Returned]
    );
}

#[test]
fn a_whole_race_tells_each_pad_lap_and_finish_once() {
    let mut race = race(&house(), 1);
    let mut events = Vec::new();
    while first(&race).finished().is_none() {
        events.extend(run(&mut race, 0.1, drive));
    }
    let laps: Vec<_> = events
        .iter()
        .filter(|e| matches!(e, KartEvent::Lap(_) | KartEvent::Finished))
        .collect();
    assert_eq!(
        laps,
        [
            &KartEvent::Lap(0),
            &KartEvent::Lap(1),
            &KartEvent::Lap(2),
            &KartEvent::Lap(3),
            &KartEvent::Finished
        ]
    );
    let pads = events
        .iter()
        .filter(|e| **e == KartEvent::Boosted(BoostCause::Pad))
        .count();
    assert!(
        (1..=3 * race.track().boost_pads().len()).contains(&pads),
        "{pads}"
    );
}

#[test]
fn a_contact_names_both_karts() {
    let mut race = race(&house(), 2);
    let ids: Vec<_> = race.grid().karts().collect();
    race.place(ids[0], 20.0);
    race.place(ids[1], 21.0);
    let contacts: Vec<_> = race
        .step(|_| DriveInput::default())
        .into_iter()
        .filter_map(|event| match event {
            Event::Contact { karts, normal, .. } => Some((karts, normal)),
            Event::Kart(..) => None,
        })
        .collect();
    let [(karts, normal)] = contacts[..] else {
        panic!("{contacts:?}");
    };
    assert_eq!(karts, [ids[0], ids[1]]);
    assert!(normal.dot(race.track().at(20.0).forward) > 0.99);
}

/// The speed of the centre of gravity.
fn of_the_weight(race: &Race) -> Vec3 {
    let body = first(race).body();
    let centre = race.chassis_of(only(race)).centre_of_gravity;
    body.velocity + body.spin.cross(body.orientation * centre)
}

#[test]
fn forces_are_those_that_move_the_kart() {
    // A kart that slides off the road rubs its body, which is a blow and not a force.
    let hills = ring(80.0, 24.0, "", |i| {
        (i as f32 / 48.0 * std::f32::consts::TAU).sin() * 3.0
    });
    let mut race = race(&hills, 1);
    let id = only(&race);
    assert_eq!(race.forces(id, DriveInput::default()), None, "on the grid");
    run(&mut race, 3.5, drive);
    let (mut compared, mut worst) = (0, 0.0_f32);
    for tick in 0..2400 {
        let input = DriveInput {
            drift: if tick % 300 < 120 {
                Button::Down
            } else {
                Button::Up
            },
            ..drive(&race)
        };
        let before = of_the_weight(&race);
        let forces = race.forces(id, input);
        let calm = race.step(|_| input).is_empty();
        let kart = first(&race);
        let rolling = matches!(
            kart.motion(),
            Motion::Rolling | Motion::Drifting { .. } | Motion::Settling
        );
        let Some(forces) = forces.filter(|_| calm && rolling) else {
            continue;
        };
        let change = (of_the_weight(&race) - before) / TICK;
        worst = worst.max(change.distance(forces.total()));
        assert!(forces.gravity.y < 0.0 && forces.wheels.iter().flatten().count() > 0);
        assert!(forces.right.dot(forces.forward).abs() < 1e-3);
        compared += 1;
    }
    assert!(compared > 2000, "{compared}");
    assert!(worst < 2.0, "{worst}");
}

#[test]
fn a_finished_kart_is_pulled_by_nothing_but_drag() {
    let mut race = race(&house(), 1);
    while first(&race).finished().is_none() {
        run(&mut race, 0.1, drive);
    }
    let forces = race.forces(only(&race), drive(&race)).unwrap();
    assert_eq!(forces.target, 0.0);
    assert!(
        (forces.push + race.tuning().rolling_drag).abs() < 0.01,
        "{forces:?}"
    );
}

#[test]
fn a_kart_can_be_placed_along_the_road() {
    let mut race = race(&house(), 1);
    let id = only(&race);
    let length = race.track().length();
    race.place(id, 30.0);
    assert!(matches!(first(&race).motion(), Motion::OnGrid { .. }));
    run(&mut race, 5.0, drive);

    let laps = first(&race).progress().laps;
    race.place(id, length + 50.0);
    let kart = *race.kart(id).unwrap();
    assert_eq!(kart.motion(), Motion::Rolling);
    assert_eq!(kart.body().velocity, Vec3::ZERO);
    assert_eq!(kart.progress().laps, laps);
    assert!((kart.progress().distance - 50.0).abs() < 0.01);
    assert!(
        kart.body()
            .position
            .distance(race.track().at(50.0).position)
            < 0.01
    );

    run(&mut race, 1.0, drive);
    race.put_back(id, kart);
    assert_eq!(race.kart(id), Some(&kart));
}

#[test]
fn other_values_change_the_race_and_stay_when_it_starts_again() {
    let mut race = race(&house(), 1);
    race.retune(
        Tuning::new(Values {
            top_speed: 10.0,
            verge_speed: 9.0,
            ..Values::default()
        })
        .unwrap(),
    );
    run(&mut race, 8.0, drive);
    assert!((first(&race).body().speed() - 10.0).abs() < 0.5);
    assert_eq!(race.again().tuning().top_speed, 10.0);
    assert_eq!(race.again().grid(), GridSize::new(1).unwrap());
    assert_eq!(race.grid().get(), 1);
}

#[test]
fn a_fingerprint_changes_with_the_state() {
    let mut a = race(&house(), 3);
    let mut b = a.clone();
    for tick in 0..600 {
        assert_eq!(a.fingerprint(), b.fingerprint(), "at {tick}");
        let before = a.fingerprint();
        step_with_pilots(&mut a);
        step_with_pilots(&mut b);
        assert_ne!(a.fingerprint(), before);
    }
    let last = a.grid().karts().nth(2).unwrap();
    let distance = a.kart(last).unwrap().progress().distance;
    b.place(last, distance + 0.01);
    assert_ne!(a.fingerprint(), b.fingerprint());
    let bits = a.fingerprint().to_bits();
    assert_eq!(sim::Fingerprint::from_bits(bits), a.fingerprint());
}
