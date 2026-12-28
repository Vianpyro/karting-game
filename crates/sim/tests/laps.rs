#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use input::{DriveInput, Pedal};
use sim::{LAPS, Motion, Progress, Race, Snapshot};
use track::{Spot, Way};

/// The state of every kart at every tick of a race of ten.
fn recorded(seconds: f32) -> Vec<Vec<sim::Kart>> {
    let mut race = race(&house(), 10);
    let mut states = Vec::new();
    while race.clock() < seconds {
        step_with_pilots(&mut race);
        states.push(race.karts().map(|(_, k)| *k).collect());
    }
    states
}

#[test]
fn the_same_inputs_give_the_same_race() {
    assert_eq!(recorded(20.0), recorded(20.0));
}

#[test]
fn a_full_grid_finishes_the_house() {
    let track = house();
    let mut race = race(&track, 10);
    while race.karts().any(|(_, k)| k.finished().is_none()) {
        step_with_pilots(&mut race);
        assert!(race.clock() < 150.0, "a kart is stuck");
        for (_, kart) in race.karts() {
            assert!(kart.body().position.is_finite());
            assert!(kart.body().speed().abs() < 34.0);
        }
    }
    let times: Vec<f32> = race
        .ranking()
        .iter()
        .map(|id| race.karts().nth(id.index()).unwrap().1)
        .map(|kart| race.time_of(kart).unwrap())
        .collect();
    assert!(times.is_sorted(), "{times:?}");
    assert!((90.0..120.0).contains(&times[0]), "{times:?}");
}

#[test]
fn a_finished_kart_coasts_to_a_stop() {
    let track = house();
    let mut race = race(&track, 1);
    let mut beside = 0.0;
    while first(&race).finished().is_none() {
        step_with_pilots(&mut race);
        // The slopes of the house are gentle, so a kart only leaves the ground past the road.
        let kart = first(&race);
        let place = track.place(kart.body().position, kart.progress().distance);
        let road = track.at(place.distance).half_width;
        let flying = matches!(kart.motion(), Motion::Airborne { .. });
        if place.offset.abs() > road {
            beside = race.clock();
        }
        // One that tumbles may come back over the road.
        assert!(!flying || race.clock() - beside < 2.0);
    }
    assert_eq!(first(&race).progress().laps, LAPS);
    let at = first(&race).finished();
    for _ in 0..1200 {
        race.step(|_| unreachable!("a finished kart is not asked"));
    }
    assert_eq!(first(&race).finished(), at);
    assert!(first(&race).body().speed().abs() < 0.1);
}

#[test]
fn reversing_over_the_line_does_not_gain_a_lap() {
    let track = house();
    let mut race = race(&track, 1);
    assert_eq!(first(&race).progress().laps, -1);
    while first(&race).progress().laps < 0 {
        step_with_pilots(&mut race);
    }
    assert!(first(&race).progress().distance < 1.0);
    let brake = DriveInput {
        pedal: Pedal::Brake,
        ..DriveInput::default()
    };
    while first(&race).progress().laps == 0 {
        race.step(|_| brake);
    }
    let Progress { laps, distance, .. } = first(&race).progress();
    assert!(laps == -1 && distance > track.length() - 1.0);
    assert_eq!(first(&race).motion(), Motion::Rolling);
}

#[test]
fn the_ranking_follows_the_road() {
    let track = house();
    let mut race = race(&track, 3);
    let order =
        |race: &sim::Race| -> Vec<usize> { race.ranking().iter().map(|id| id.index()).collect() };
    assert_eq!(order(&race), [0, 1, 2]);
    // Only the last kart drives.
    while first(&race).finished().is_none() && race.clock() < 6.0 {
        let last = *race.karts().nth(2).unwrap().1;
        let input = pilot(&last, &track, 4.0);
        race.step(|id| {
            if id.index() == 2 {
                input
            } else {
                DriveInput::default()
            }
        });
    }
    assert_eq!(order(&race), [2, 0, 1]);
}

const FORK: Way = Way::Fork(0);

/// Drives one kart, which takes the fork when it comes to it.
fn step_through_the_fork(race: &mut Race) {
    let kart = *first(race);
    let track = race.track();
    // From where it leaves to a little before it joins the lap again.
    let distance = kart.progress().distance;
    let input = if (400.0..547.0).contains(&distance) {
        let ahead = Spot {
            distance: distance + 12.0,
            way: FORK,
        };
        let pedal = if distance < 430.0 && kart.body().speed() > 16.0 {
            Pedal::Brake
        } else {
            Pedal::Accelerate
        };
        DriveInput {
            pedal,
            ..towards(&kart, track.at(ahead).position)
        }
    } else {
        pilot(&kart, track, 0.0)
    };
    race.step(|_| input);
}

#[test]
fn a_shortcut_is_faster() {
    let track = house();
    let lap = |drive: fn(&mut Race)| {
        let mut race = race(&track, 1);
        let mut ways = Vec::new();
        let mut before = first(&race).progress();
        while before.laps < 0 || before.distance < 600.0 {
            drive(&mut race);
            let now = first(&race).progress();
            assert!(race.clock() < 60.0, "stuck at {now:?}");
            // The same place is not worth quite the same on two roads.
            let back = if now.way == before.way { 0.0 } else { 4.0 };
            assert!(
                now.laps > before.laps || now.distance >= before.distance - back,
                "{before:?} then {now:?}"
            );
            let motion = first(&race).motion();
            assert!(!matches!(motion, Motion::Respawning { .. }), "{now:?}");
            ways.push(now.way);
            before = now;
        }
        (race.clock(), ways.contains(&FORK))
    };
    let (long, lap_only) = lap(|race| {
        let input = pilot(first(race), race.track(), 0.0);
        race.step(|_| input);
    });
    let (short, forked) = lap(step_through_the_fork);
    assert!(!lap_only && forked);
    assert!(short < long, "{long} then {short}");
}

#[test]
fn a_kart_that_falls_from_a_fork_returns_to_it() {
    let mut race = race(&house(), 1);
    while first(&race).progress().way != FORK {
        step_through_the_fork(&mut race);
    }
    for _ in 0..60 {
        step_through_the_fork(&mut race);
    }
    let go = DriveInput {
        pedal: Pedal::Accelerate,
        ..DriveInput::default()
    };
    while !matches!(first(&race).motion(), Motion::Airborne { .. }) {
        race.step(|_| go);
    }

    // Another copy of the race goes on from there, on the same road.
    let snapshot: Snapshot = race.snapshot();
    let mut other = race.again();
    other.restore(&snapshot).unwrap();
    let mut left = None;
    while !matches!(first(&race).motion(), Motion::Respawning { .. }) {
        if let Motion::Airborne { left: spot } = first(&race).motion() {
            left = Some(spot);
        }
        race.step(|_| go);
        other.step(|_| go);
    }
    let left = left.unwrap();
    assert_eq!(left.way, FORK);
    assert_eq!(first(&race).progress().spot(), left);
    assert!(
        first(&race)
            .body()
            .position
            .distance(race.track().at(left).position)
            < 1e-3
    );
    assert_eq!(race.fingerprint(), other.fingerprint());
}
