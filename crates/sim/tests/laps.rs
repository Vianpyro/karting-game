#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use input::DriveInput;
use sim::{LAPS, Motion, Progress};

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
    while first(&race).finished().is_none() {
        step_with_pilots(&mut race);
        // The slopes of the house are gentle, so only leaving the road makes a kart fall.
        let kart = first(&race);
        let place = track.place(kart.body().position, kart.progress().distance);
        let ground = track.at(place.distance).half_width + track::VERGE;
        let flying = matches!(kart.motion(), Motion::Airborne { .. });
        assert!(!flying || place.offset.abs() > ground);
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
        pedal: input::Pedal::Brake,
        ..DriveInput::default()
    };
    while first(&race).progress().laps == 0 {
        race.step(|_| brake);
    }
    let Progress { laps, distance } = first(&race).progress();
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
