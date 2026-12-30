#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use glam::{Quat, Vec3};
use input::{DriveInput, DrivingMode, Pedal, Steer};
use track::Track;

use crate::{Event, GridSize, Kart, KartEvent, Motion, Race, TICKS_PER_SECOND, Tuning};

/// A race of one kart, once it has started.
fn started(track: &Arc<Track>) -> Race {
    let grid = GridSize::new(1).unwrap();
    let mut race = Race::new(
        track.clone(),
        grid,
        Tuning::default(),
        crate::Items::PutAway,
    );
    while race.clock() < 0.1 {
        race.step(|_| DriveInput::default());
    }
    race
}

/// The same with the kart thrown from the middle of the road, at this angle to the right.
fn thrown(started: &Race, at: f32, angle: f32, speed: f32) -> Race {
    let mut race = started.clone();
    race.place(race.grid().kart(0).unwrap(), at);
    let track = race.track().clone();
    let body = &mut race.karts[0].body;
    body.orientation = Quat::from_axis_angle(track.at(at).up(), -angle) * body.orientation;
    body.velocity = body.forward() * speed;
    race
}

fn run(
    race: &mut Race,
    seconds: f32,
    input: impl Fn(&Kart, &Track) -> DriveInput,
) -> Vec<KartEvent> {
    let ticks = (seconds * TICKS_PER_SECOND as f32) as u32;
    let mut all = Vec::new();
    for _ in 0..ticks {
        let input = input(&race.karts[0], race.track());
        all.extend(
            race.step(|_| input)
                .into_iter()
                .filter_map(|event| match event {
                    Event::Kart(_, event) => Some(event),
                    Event::Contact { .. } => None,
                }),
        );
    }
    all
}

fn go(steer: f32) -> DriveInput {
    DriveInput {
        steer: Steer::new(steer),
        pedal: Pedal::Accelerate,
        ..DriveInput::default()
    }
}

/// Back to the middle of the road.
fn back(kart: &Kart, track: &Track) -> DriveInput {
    let mut ahead = kart.progress().spot();
    ahead.distance += 9.0;
    let aim = track.at(ahead).position - kart.body().position;
    let facing = kart.body().facing();
    go(3.0 * (facing.x * aim.z - facing.z * aim.x).atan2(facing.dot(aim)))
}

/// Narrow, wide and so on, with a turn in the middle.
fn uneven(sides: &str) -> Arc<Track> {
    let straight = |width: &str| format!(r#"{{ shape = "straight", width = "{width}"{sides} }},"#);
    let pair = straight("narrow") + &straight("wide");
    let turn =
        r#"{ shape = { turn = { to = "left", size = 3, lean = "slight" } }, width = "narrow""#;
    let pieces = format!("{}{turn}{sides} }},{}", pair.repeat(3), pair.repeat(4));
    let from = r#"{ cell = [0, 0], facing = "north" }"#;
    let source = format!("theme = \"test\"\n[lap]\nfrom = {from}\npieces = [{pieces}]");
    Arc::new(Track::parse(&source).unwrap())
}

#[test]
fn a_kart_leaves_a_wall_however_it_came_to_it() {
    let mut struck = 0;
    for sides in [
        r#", left = "wall", right = "wall""#,
        r#", cover = "tunnel""#,
    ] {
        let track = uneven(sides);
        let started = started(&track);
        let throws = [
            (0.15, 25.0),
            (0.15, 40.0),
            (0.6, 8.0),
            (0.6, 25.0),
            (1.2, 12.0),
            (1.5, 6.0),
        ];
        for (i, (angle, speed)) in throws.into_iter().enumerate() {
            // Not from the same places each time.
            for at in (25 + 8 * i..220).step_by(48) {
                for side in [-1.0, 1.0] {
                    let case = format!("{sides} at {at} m, {angle} rad, {speed} m/s, {side}");
                    let is_lost =
                        |event: &KartEvent| matches!(event, KartEvent::Fell | KartEvent::PutBack);
                    // One that faces the wall would turn round.
                    let steer = if angle > 1.0 { 0.0 } else { 0.5 * side };
                    let mut race = thrown(&started, at as f32, side * angle, speed);
                    let events = run(&mut race, 1.5, |_, _| go(steer));
                    assert!(!events.iter().any(is_lost), "{case}: {events:?}");
                    struck += usize::from(events.iter().any(|e| matches!(e, KartEvent::Struck(_))));
                    let from = race.karts[0].progress().distance;
                    let events = run(&mut race, 1.5, back);
                    assert!(!events.iter().any(is_lost), "{case}: {events:?}");
                    let kart = &race.karts[0];
                    let gone = kart.progress().distance - from;
                    // One that hit the wall square may have been turned either way.
                    assert!(gone.abs() > 3.0, "{case}: {gone} m in 1.5 s");
                    let place = track.place(kart.body().position, kart.progress().spot());
                    let road = track.at(place.spot());
                    assert!(place.offset.abs() < road.half_width, "{case}: {place:?}");
                }
            }
        }
    }
    // The others go round the turn.
    assert!(struck > 60, "{struck}");
}

#[test]
fn a_kart_that_leans_on_a_wall_does_not_roll_over() {
    let track = uneven(r#", left = "wall", right = "wall""#);
    let started = started(&track);
    for (at, angle, speed) in [
        (85.0, -0.15, 40.0),
        (90.0, -0.15, 40.0),
        (94.0, -0.15, 25.0),
        (121.0, 0.15, 40.0),
        (130.0, -0.6, 25.0),
    ] {
        let mut race = thrown(&started, at, angle, speed);
        for _ in 0..30 {
            run(&mut race, 0.1, |_, _| go(0.5_f32.copysign(angle)));
            let kart = &race.karts[0];
            let road = track.at(kart.progress().spot());
            let upright = (kart.body().orientation * Vec3::Y).dot(road.up());
            assert!(upright > 0.9, "{at} m, {angle} rad, {speed} m/s: {upright}");
        }
    }
}

/// The lip of the second jump of the stairs.
const LIP: f32 = 452.0;

fn stairs() -> Arc<Track> {
    Arc::new(Track::parse(include_str!("../../../tracks/stairs.toml")).unwrap())
}

/// Crosses the second jump at this speed. The least it stood upright, None when it fell.
fn crossed(speed: f32, input: impl Fn(&Kart, &Track) -> DriveInput) -> Option<f32> {
    let mut race = thrown(&started(&stairs()), LIP - 1.5, 0.0, speed);
    let mut upright = 1.0_f32;
    while race.karts[0].progress().distance < LIP + 100.0 {
        let events = run(&mut race, 0.02, &input);
        if events
            .iter()
            .any(|e| matches!(e, KartEvent::Fell | KartEvent::PutBack))
        {
            return None;
        }
        let kart = &race.karts[0];
        let road = race.track().at(kart.progress().spot());
        upright = upright.min((kart.body().orientation * Vec3::Y).dot(road.up()));
        assert!(race.clock() < 15.0, "stuck at {:?}", kart.progress());
    }
    Some(upright)
}

#[test]
fn a_jump_is_missed_without_speed_and_cleared_with_it() {
    for speed in [12.0, 18.0, 21.0] {
        assert_eq!(crossed(speed, back), None, "{speed} m/s");
    }
    for speed in [23.5, 25.0, 33.0] {
        assert!(crossed(speed, back).is_some(), "{speed} m/s");
    }
}

#[test]
fn who_accelerates_by_hand_balances_the_kart_in_the_air() {
    let by_hand = |kart: &Kart, track: &Track| DriveInput {
        driving: DrivingMode::Manual,
        ..back(kart, track)
    };
    let balanced = |kart: &Kart, track: &Track| {
        let flies = matches!(kart.motion(), Motion::Airborne { .. });
        // Once it dives as the road where it lands does, or when a bounce lifts its nose.
        let landing = kart.progress().distance + 0.4 * kart.body().speed();
        let body = kart.body();
        let dives = body.forward().y < track.at(landing).forward.y;
        let rears = body.spin.dot(body.orientation * Vec3::X) > 0.5;
        DriveInput {
            pedal: if flies && (dives || rears) {
                Pedal::Brake
            } else {
                Pedal::Accelerate
            },
            ..by_hand(kart, track)
        }
    };
    for speed in [25.0, 30.0, 38.0] {
        let helped = crossed(speed, back).unwrap();
        assert!(helped > 0.9, "{speed} m/s: {helped}");
        let left_alone = crossed(speed, by_hand).unwrap_or(-1.0);
        assert!(left_alone < 0.5, "{speed} m/s: {left_alone}");
        let held = crossed(speed, balanced).unwrap();
        assert!(held > 0.8, "{speed} m/s: {held}");
    }
}

#[test]
fn a_kart_that_misses_a_jump_starts_far_enough_to_clear_it() {
    for jump in [121.0, LIP, 886.0] {
        for driving in [DrivingMode::Automatic, DrivingMode::Manual] {
            let input = |kart: &Kart, track: &Track| DriveInput {
                driving,
                ..back(kart, track)
            };
            let mut race = thrown(&started(&stairs()), jump - 1.5, 0.0, 10.0);
            let events = run(&mut race, 3.0, input);
            assert!(events.contains(&KartEvent::Fell), "{jump}: {events:?}");
            let events = run(&mut race, 6.0, input);
            let kart = &race.karts[0];
            // By hand, it still has to be balanced.
            let far = kart.progress().distance > jump + 22.0;
            assert!(
                far && !events.contains(&KartEvent::Fell),
                "{jump} {driving:?}: {events:?}"
            );
        }
    }
}
