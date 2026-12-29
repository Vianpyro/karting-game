//! What a driver can feel, on flat rings that turn right.

#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::*;
use input::{Acceleration, Button, DriveInput, Pedal, Steer};
use sim::{Boost, Kart, Motion, Race, Side, TICKS_PER_SECOND, Tuning};
use track::Track;

/// Wide enough to be almost straight.
const WIDE: f32 = 400.0;
/// The turn of a drift steered out of its side, at full speed.
const BEND: f32 = 62.0;

fn flat() -> Arc<Track> {
    ring(WIDE, 30.0, "", |_| 0.0)
}

const GO: DriveInput = DriveInput {
    steer: Steer::STRAIGHT,
    pedal: Pedal::Accelerate,
    acceleration: Acceleration::Automatic,
    drift: Button::Up,
    item: None,
};

fn turning(steer: f32) -> DriveInput {
    DriveInput {
        steer: Steer::new(steer),
        ..GO
    }
}

/// Without a drift, however long it lasts.
fn rolling(steer: f32) -> DriveInput {
    DriveInput {
        acceleration: Acceleration::Manual,
        ..turning(steer)
    }
}

fn drifting(steer: f32) -> DriveInput {
    DriveInput {
        drift: Button::Down,
        ..turning(steer)
    }
}

fn hold(race: &mut Race, input: DriveInput, seconds: f32) -> Kart {
    for _ in 0..(seconds * TICKS_PER_SECOND as f32) as u32 {
        race.step(|_| input);
    }
    *first(race)
}

/// A race whose only kart drives at full speed.
fn at_speed(track: &Arc<Track>) -> Race {
    let mut race = race(track, 1);
    while race.clock() < 6.0 {
        let input = pilot(first(&race), track, 0.0);
        race.step(|_| input);
    }
    race
}

fn bend() -> Arc<Track> {
    ring(BEND, 30.0, "", |_| 0.0)
}

fn near(value: f32, expected: f32, margin: f32) {
    assert!(
        (value - expected).abs() <= margin,
        "{value}, not {expected}"
    );
}

#[test]
fn nobody_moves_during_the_countdown() {
    let mut race = race(&flat(), 1);
    near(race.clock(), -3.0, 1e-4);
    let before = *first(&race).body();
    let kart = hold(&mut race, turning(1.0), 3.0);
    assert_eq!(*kart.body(), before);
    near(race.clock(), 0.0, 1e-4);
    assert!(hold(&mut race, GO, 0.5).body().speed() > 5.0);
}

#[test]
fn speed_settles_on_each_target() {
    let mut race = at_speed(&flat());
    near(first(&race).body().speed(), 25.0, 0.1);
    let coasting = hold(
        &mut race,
        DriveInput {
            pedal: Pedal::Coast,
            ..GO
        },
        1.0,
    );
    near(coasting.body().speed(), 15.0, 0.2);
    let braking = hold(
        &mut race,
        DriveInput {
            pedal: Pedal::Brake,
            ..GO
        },
        0.25,
    );
    near(braking.body().speed(), 8.0, 0.3);
    let reversing = hold(
        &mut race,
        DriveInput {
            pedal: Pedal::Brake,
            ..GO
        },
        4.0,
    );
    near(reversing.body().speed(), -6.0, 0.1);
}

#[test]
fn a_start_takes_time() {
    let mut race = race(&flat(), 1);
    hold(&mut race, GO, 3.0);
    near(hold(&mut race, GO, 1.0).body().speed(), 13.0, 0.3);
    near(hold(&mut race, GO, 1.0).body().speed(), 22.3, 0.3);
}

/// Between two headings, the shorter way.
fn turned(from: &Kart, to: &Kart) -> f32 {
    use std::f32::consts::{PI, TAU};
    (to.body().heading() - from.body().heading() + PI).rem_euclid(TAU) - PI
}

fn turn_in_a_second(input: DriveInput) -> f32 {
    let mut race = at_speed(&flat());
    let before = hold(&mut race, input, 0.5);
    let after = hold(&mut race, input, 0.25);
    4.0 * turned(&before, &after)
}

#[test]
fn a_drift_can_be_tightened_or_widened() {
    near(turn_in_a_second(rolling(1.0)), 1.19, 0.03);
    near(turn_in_a_second(turning(-0.5)), -0.6, 0.02);
    near(turn_in_a_second(drifting(1.0)), 1.9, 0.1);
    near(turn_in_a_second(drifting(-1.0)), -1.9, 0.1);

    let mut race = at_speed(&flat());
    hold(&mut race, drifting(1.0), 0.1);
    let before = hold(&mut race, drifting(-1.0), 0.6);
    let after = hold(&mut race, drifting(-1.0), 0.5);
    near(turned(&before, &after), 0.2, 0.05);
    assert!(matches!(
        after.motion(),
        Motion::Drifting {
            side: Side::Right,
            ..
        }
    ));
}

#[test]
fn a_drift_slides_more_than_a_turn() {
    let slide = |input| {
        let mut race = at_speed(&flat());
        let body = *hold(&mut race, input, 0.9).body();
        let facing = body.facing();
        body.velocity.cross(facing).length() / body.velocity.length()
    };
    near(slide(rolling(1.0)), 0.02, 0.02);
    near(slide(drifting(1.0)), 0.49, 0.05);
}

#[test]
fn a_slow_kart_turns_less_and_a_stopped_one_does_not() {
    let mut race = race(&flat(), 1);
    let idle = DriveInput {
        pedal: Pedal::Coast,
        ..turning(1.0)
    };
    let before = first(&race).body().heading();
    assert_eq!(hold(&mut race, idle, 4.0).body().heading(), before);

    let reverse = DriveInput {
        pedal: Pedal::Brake,
        ..turning(1.0)
    };
    let from = hold(&mut race, reverse, 3.0);
    let to = hold(&mut race, reverse, 1.0);
    near(turned(&from, &to), -1.15 * 6.0 / 7.0, 0.07);
}

#[test]
fn a_drift_needs_speed_and_a_turn() {
    let mut fast = at_speed(&flat());
    assert_eq!(
        hold(&mut fast, drifting(0.2), 0.5).motion(),
        Motion::Rolling
    );
    assert!(matches!(
        hold(&mut fast, drifting(-0.3), 0.1).motion(),
        Motion::Drifting {
            side: Side::Left,
            ..
        }
    ));

    let mut slow = race(&flat(), 1);
    hold(&mut slow, GO, 3.8);
    assert_eq!(
        hold(&mut slow, drifting(1.0), 0.1).motion(),
        Motion::Rolling
    );

    let braking = DriveInput {
        pedal: Pedal::Brake,
        ..drifting(-1.0)
    };
    let slowed = hold(&mut fast, braking, 0.6).motion();
    assert!(!matches!(slowed, Motion::Drifting { .. }), "{slowed:?}");
}

#[test]
fn a_kart_that_leaves_a_drift_goes_straight_again() {
    for steer in [-1.0, 0.0] {
        for pedal in [Pedal::Accelerate, Pedal::Coast, Pedal::Brake] {
            let mut race = at_speed(&flat());
            hold(&mut race, drifting(1.0), 0.5);
            let released = DriveInput {
                pedal,
                ..rolling(steer)
            };
            let motion = hold(&mut race, released, 0.05).motion();
            assert_eq!(motion, Motion::Settling);
            for _ in 0..TICKS_PER_SECOND * 2 / 3 {
                race.step(|_| released);
                let up = first(&race).body().orientation * glam::Vec3::Y;
                assert!(up.y > 0.95, "{steer} {pedal:?} {up}");
            }
            assert_eq!(first(&race).motion(), Motion::Rolling, "{steer} {pedal:?}");
        }
    }
}

/// Starts to the right, then steers out to follow the bend.
fn drift_wide(race: &mut Race, seconds: f32) -> Kart {
    hold(race, drifting(0.3), 0.05);
    hold(race, drifting(-1.0), seconds - 0.05)
}

/// Drifts for a time, then returns the kart when released and how long its boost lasts.
fn release_after(seconds: f32) -> (Kart, f32) {
    let mut race = at_speed(&bend());
    let held = drift_wide(&mut race, seconds);
    let mut lasted = 0;
    while hold(&mut race, GO, 0.0085).is_boosted(race.tick()) {
        lasted += 1;
    }
    (held, lasted as f32 / TICKS_PER_SECOND as f32)
}

#[test]
fn a_long_drift_gives_a_long_boost() {
    let boost = |kart: Kart| match kart.motion() {
        Motion::Drifting { charge, .. } => charge.boost(&Tuning::default()),
        other => panic!("{other:?}"),
    };
    for (held, expected, duration) in [
        (0.8, None, 0.0),
        (1.0, Some(Boost::Small), 0.6),
        (1.9, Some(Boost::Small), 0.6),
        (2.1, Some(Boost::Large), 1.3),
    ] {
        let (kart, lasted) = release_after(held);
        assert_eq!(boost(kart), expected);
        near(lasted, duration, 0.02);
    }
}

#[test]
fn a_boost_exceeds_the_top_speed_then_fades() {
    let track = bend();
    let mut race = at_speed(&track);
    drift_wide(&mut race, 2.1);
    near(hold(&mut race, GO, 1.0).body().speed(), 31.4, 0.4);
    while race.clock() < 13.0 {
        let input = pilot(first(&race), &track, 0.0);
        race.step(|_| input);
    }
    near(first(&race).body().speed(), 25.0, 0.5);
}

const OPEN: DriveInput = DriveInput {
    acceleration: Acceleration::Manual,
    ..GO
};

/// Speeds after each of these numbers of seconds, one after the other.
fn speeds<const N: usize>(track: &Arc<Track>, input: DriveInput, waits: [f32; N]) -> [f32; N] {
    let mut race = at_speed(track);
    waits.map(|seconds| {
        for _ in 0..(seconds * TICKS_PER_SECOND as f32) as u32 {
            let steer = pilot(first(&race), track, 0.0).steer;
            race.step(|_| DriveInput { steer, ..input });
        }
        first(&race).body().speed()
    })
}

#[test]
fn only_manual_acceleration_goes_on_gaining_speed() {
    let [held] = speeds(&flat(), GO, [6.0]);
    near(held, 25.0, 0.3);
    let [soon, later, last] = speeds(&flat(), OPEN, [2.0, 4.0, 14.0]);
    near(soon, 30.0, 1.0);
    near(later, 35.0, 1.0);
    near(last, 38.0, 0.7);
}

#[test]
fn a_boost_takes_a_fast_kart_further_and_the_air_alone_slows_it() {
    let track = ring(
        WIDE,
        30.0,
        "boost_pads = [{ distance = 600, offset = 0 }]",
        |_| 0.0,
    );
    let mut race = at_speed(&track);
    let (mut before, mut most) = (None, 0.0_f32);
    let mut after = Vec::new();
    while race.clock() < 30.0 {
        let steer = pilot(first(&race), &track, 0.0).steer;
        race.step(|_| DriveInput { steer, ..OPEN });
        let speed = first(&race).body().speed();
        if first(&race).is_boosted(race.tick()) {
            before.get_or_insert(speed);
            most = most.max(speed);
        } else if before.is_some() {
            after.push(speed);
        }
    }
    let before = before.unwrap();
    assert!(before > 33.0, "already faster than a boost: {before}");
    assert!(most > before + 5.0, "{before} to {most}");
    let second = after[TICKS_PER_SECOND as usize];
    assert!((most - 3.0..most).contains(&second), "{most} to {second}");
}

#[test]
fn a_slope_gives_speed_to_manual_acceleration_only() {
    // Down and up again, once around.
    let height = |i: usize| 60.0 * (i as f32 / 48.0 * std::f32::consts::TAU).cos();
    let hill = || ring(WIDE, 30.0, "", height);
    let [held] = speeds(&hill(), GO, [18.0]);
    near(held, 25.0, 0.5);
    let [fast] = speeds(&hill(), OPEN, [18.0]);
    assert!(fast > 39.0, "{fast}");
}

#[test]
fn drift_pressed_at_the_right_moment_boosts_the_start() {
    let start = |wait: f32, held: f32| {
        let mut race = race(&flat(), 1);
        hold(&mut race, GO, wait);
        hold(&mut race, drifting(0.0), held);
        hold(&mut race, GO, 3.02 - wait - held);
        first(&race).is_boosted(race.tick())
    };
    assert!(start(2.6, 0.41));
    assert!(!start(2.4, 0.61), "too early");
    assert!(!start(2.6, 0.2), "released before the start");
    assert!(!start(0.0, 0.0));
}

#[test]
fn a_boost_pad_boosts() {
    let track = ring(
        WIDE,
        30.0,
        "boost_pads = [{ distance = 60, offset = 5 }]",
        |_| 0.0,
    );
    let fastest = |offset: f32| {
        let mut race = race(&track, 1);
        let mut fastest: f32 = 0.0;
        while race.clock() < 8.0 {
            let input = pilot(first(&race), &track, offset);
            race.step(|_| input);
            fastest = fastest.max(first(&race).body().speed());
        }
        fastest
    };
    assert!(fastest(5.0) > 30.0);
    assert!(fastest(6.4) > 30.0);
    assert!(fastest(7.0) < 25.5);
}

#[test]
fn a_kart_that_falls_returns_where_it_left() {
    let track = flat();
    let mut race = at_speed(&flat());
    while !matches!(first(&race).motion(), Motion::Airborne { .. }) {
        race.step(|_| GO);
        assert!(race.clock() < 30.0);
    }
    let edge = track.place(
        first(&race).body().position,
        first(&race).progress().distance,
    );
    near(edge.offset.abs(), 15.5 + track::VERGE, 0.6);
    let left = first(&race).progress().distance;

    while matches!(first(&race).motion(), Motion::Airborne { .. }) {
        race.step(|_| GO);
    }
    let back = *first(&race);
    assert!(matches!(back.motion(), Motion::Respawning { .. }));
    assert_eq!(back.body().speed(), 0.0);
    near(back.progress().distance, left, 0.3);
    assert!(back.body().position.distance(track.at(left).position) < 0.3);
    assert!(back.body().facing().distance(track.at(left).forward) < 0.01);

    assert_eq!(hold(&mut race, GO, 1.1).body(), back.body());
    assert!(matches!(first(&race).motion(), Motion::Respawning { .. }));
    assert!(hold(&mut race, GO, 0.6).body().speed() > 3.0);
}

#[test]
fn a_sharp_crest_throws_the_kart_which_lands() {
    let track = ring(BEND, 12.0, "", |i| if i == 12 { 2.5 } else { 0.0 });
    let mut race = race(&track, 1);
    let (mut flown, mut highest) = (0, 0.0_f32);
    while race.clock() < 12.0 {
        let kart = *first(&race);
        if matches!(kart.motion(), Motion::Airborne { .. }) {
            flown += 1;
            let place = track.place(kart.body().position, kart.progress().distance);
            highest = highest.max(place.height);
            race.step(|_| turning(0.0));
        } else {
            step_with_pilots(&mut race);
        }
    }
    assert!(flown > 20 && highest > 0.5, "{flown} {highest}");
    assert_eq!(first(&race).motion(), Motion::Rolling);
    let place = track.place(
        first(&race).body().position,
        first(&race).progress().distance,
    );
    assert!(place.height.abs() < 0.05);
}

#[test]
fn a_kart_gives_part_of_its_speed_to_the_one_it_hits() {
    // On the grid, the third kart is right behind the first.
    let mut race = race(&flat(), 3);
    let speeds = |race: &Race| {
        let karts: Vec<&Kart> = race.karts().map(|(_, k)| k).collect();
        let gap = karts[2].body().position.distance(karts[0].body().position);
        (karts[0].body().speed(), karts[2].body().speed(), gap)
    };
    loop {
        let (_, before, _) = speeds(&race);
        race.step(|id| {
            if id.index() == 2 {
                GO
            } else {
                DriveInput::default()
            }
        });
        let (front, back, gap) = speeds(&race);
        assert!(race.clock() < 3.0, "no contact");
        assert!(gap > 2.0 * sim::KART_RADIUS - 1e-3);
        if front > 0.1 {
            near(front / before, 0.8, 0.1);
            near(back / before, 0.3, 0.1);
            break;
        }
    }
    let side = race.karts().nth(1).unwrap().1;
    near(side.body().speed(), 0.0, 1e-3);
}

#[test]
fn steering_does_nothing_in_the_air() {
    let mut race = at_speed(&flat());
    while !matches!(first(&race).motion(), Motion::Airborne { .. }) {
        race.step(|_| GO);
    }
    let [left, right] = [-1.0, 1.0].map(|steer| {
        let mut race = race.clone();
        *hold(&mut race, turning(steer), 0.4).body()
    });
    assert_eq!(left.position, right.position);
    assert_eq!(left.orientation, right.orientation);
    assert!(left.velocity.y < -28.0 * 0.4);
}

#[test]
fn a_drift_held_to_its_side_does_not_spin() {
    for side in [-1.0, 1.0] {
        let mut race = at_speed(&flat());
        for _ in 0..4 {
            let kart = hold(&mut race, drifting(side), 0.3);
            let body = kart.body();
            let across = body.velocity.cross(body.facing()).length();
            assert!(across < 0.6 * body.velocity.length(), "{body:?}");
        }
    }
}

#[test]
fn a_drift_charges_only_while_the_wheels_behind_slide() {
    let charge = |kart: Kart| match kart.motion() {
        Motion::Drifting { charge, .. } => charge.seconds(),
        other => panic!("{other:?}"),
    };
    let mut race = at_speed(&flat());
    let first = charge(hold(&mut race, drifting(1.0), 0.0085));
    assert_eq!(first, 0.0);
    assert!(charge(hold(&mut race, drifting(1.0), 0.5)) > 0.3);
}
