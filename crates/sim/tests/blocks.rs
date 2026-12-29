#![allow(clippy::unwrap_used)]

mod common;

use std::sync::Arc;

use common::{first, pilot, race};
use glam::Vec3;
use input::{DriveInput, Pedal, Steer};
use sim::{Event, KartEvent, KartId, LAPS, Motion, Race, TICKS_PER_SECOND};
use track::Track;

fn track(pieces: &str) -> Arc<Track> {
    let from = "from = { cell = [0, 0], facing = \"north\" }";
    let source = format!("theme = \"test\"\n[lap]\n{from}\npieces = [{pieces}]");
    Arc::new(Track::parse(&source).unwrap())
}

fn cells(count: usize, rest: &str) -> String {
    format!("{{ shape = \"straight\"{rest} }},").repeat(count)
}

const JUMP: &str = "{ shape = { jump = { cells = 1 } }, rise = -2 },";

fn go(steer: f32) -> DriveInput {
    DriveInput {
        steer: Steer::new(steer),
        pedal: Pedal::Accelerate,
        ..DriveInput::default()
    }
}

/// After the countdown, with one kart placed at this distance.
fn ready(track: &Arc<Track>, distance: f32) -> Race {
    let mut race = race(track, 1);
    while race.clock() < 0.0 {
        race.step(|_| DriveInput::default());
    }
    race.place(race.grid().kart(0).unwrap(), distance);
    race
}

/// What happens to the only kart during a tick.
fn step(race: &mut Race, input: DriveInput) -> Vec<KartEvent> {
    let events = race.step(|_| input).into_iter();
    let of_kart = events.filter_map(|event| match event {
        Event::Kart(_, event) => Some(event),
        Event::Contact { .. } => None,
    });
    of_kart.collect()
}

fn is_lost(event: &KartEvent) -> bool {
    matches!(event, KartEvent::Fell | KartEvent::PutBack)
}

fn ticks(seconds: f32) -> u32 {
    (seconds * TICKS_PER_SECOND as f32) as u32
}

#[test]
fn a_kart_that_steers_into_a_wall_slides_along_it() {
    for (side, sign) in [("left", -1.0), ("right", 1.0)] {
        let track = track(&cells(14, &format!(", {side} = \"wall\"")));
        for steer in [0.1, 0.3, 0.6, 1.0] {
            let mut race = ready(&track, 10.0);
            for _ in 0..ticks(1.0) {
                step(&mut race, go(0.0));
            }
            let (mut struck, mut drifts) = (0.0_f32, 0);
            for _ in 0..ticks(5.0) {
                for event in step(&mut race, go(sign * steer)) {
                    match event {
                        KartEvent::Struck(speed) => struck = struck.max(speed),
                        KartEvent::DriftStarted(_) => drifts += 1,
                        KartEvent::Lap(_) | KartEvent::DriftEnded(None) => {}
                        event => panic!("{side} {steer}: {event:?}"),
                    }
                }
                let kart = first(&race);
                assert!(kart.body().position.x * sign < 8.5, "{side} {steer}");
                assert!(
                    matches!(
                        kart.motion(),
                        Motion::Rolling | Motion::Settling | Motion::Drifting { .. }
                    ),
                    "{side} {steer}"
                );
            }
            assert!(struck > 1.0, "{side} {steer}: {struck}");
            assert_eq!(drifts, u32::from(steer > 0.8), "{side} {steer}");
            let speed = first(&race).body().velocity.dot(track.at(0.0).forward);
            assert!(speed > 5.0, "{side} {steer}: {speed}");
        }
    }
}

#[test]
fn a_wall_costs_more_when_it_is_hit_harder() {
    let track = track(&cells(14, ", right = \"wall\""));
    let lost = [0.05, 0.3, 1.0].map(|steer| {
        let mut race = ready(&track, 10.0);
        for _ in 0..ticks(2.5) {
            step(&mut race, go(0.0));
        }
        loop {
            let before = first(&race).body().velocity.length();
            let events = step(&mut race, go(steer));
            if events.iter().any(|e| matches!(e, KartEvent::Struck(_))) {
                return before - first(&race).body().velocity.length();
            }
        }
    });
    assert!(lost[0] < lost[1] && lost[1] < lost[2], "{lost:?}");
    assert!(lost[0] < 2.0 && lost[2] > 2.0, "{lost:?}");
}

/// A ramp of 6 m, a jump to a road 4 m lower, then one more slope down.
fn over_a_jump() -> Arc<Track> {
    let (before, after) = (cells(5, ""), cells(3, ""));
    let (up, down) = (
        cells(1, ", rise = 3"),
        format!("{}{}", cells(1, ", rise = -1"), cells(1, "")),
    );
    track(&format!("{before}{up}{JUMP}{down}{after}"))
}

#[test]
fn a_fast_kart_clears_a_jump() {
    let mut race = ready(&over_a_jump(), 10.0);
    let mut events = Vec::new();
    while first(&race).progress().distance < 190.0 && race.clock() < 15.0 {
        let input = pilot(first(&race), race.track(), 0.0);
        events.extend(step(&mut race, input));
        let up = first(&race).body().orientation * Vec3::Y;
        assert!(up.y > 0.8, "{up}");
        // The bounces of the landing do not make it dive.
        let spot = first(&race).progress().distance;
        if spot > 145.0 && matches!(first(&race).motion(), Motion::Airborne { .. }) {
            let dive = up.dot(race.track().at(spot).forward);
            assert!(dive < 0.2, "{dive} at {spot} m");
        }
    }
    assert!(events.contains(&KartEvent::LeftGround), "{events:?}");
    assert!(!events.iter().any(is_lost), "{events:?}");
    assert!(first(&race).progress().distance >= 190.0);
}

#[test]
fn a_kart_that_misses_a_jump_gets_a_run_up_and_makes_it() {
    let track = over_a_jump();
    let mut race = ready(&track, 114.0);
    let mut events = Vec::new();
    while !events.iter().any(is_lost) && race.clock() < 10.0 {
        let input = pilot(first(&race), race.track(), 0.0);
        events.extend(step(&mut race, input));
    }
    let kart = first(&race);
    assert!(
        matches!(kart.motion(), Motion::Respawning { .. }),
        "{events:?}"
    );
    let back = kart.progress().distance;
    assert!(
        track.has_ground(back.into()) && (35.0..45.0).contains(&back),
        "{back}"
    );
    let mut events = Vec::new();
    while first(&race).progress().distance < 190.0 && race.clock() < 20.0 {
        let input = pilot(first(&race), race.track(), 0.0);
        events.extend(step(&mut race, input));
    }
    assert!(!events.iter().any(is_lost), "{events:?}");
    assert!(first(&race).progress().distance >= 190.0);
}

#[test]
fn a_stage_is_raced_once_in_three_parts() {
    let mut race = race(&track(&cells(27, "")), 2);
    let mut laps = Vec::new();
    let mut before = first(&race).progress();
    assert_eq!(before.laps, -1);
    while first(&race).finished().is_none() && race.clock() < 40.0 {
        let input = pilot(first(&race), race.track(), 0.0);
        let events = race.step(|kart| {
            if kart.index() == 0 {
                input
            } else {
                DriveInput::default()
            }
        });
        laps.extend(events.into_iter().filter_map(|event| match event {
            Event::Kart(_, KartEvent::Lap(laps)) => {
                Some((laps, first(&race).progress().distance.round()))
            }
            _ => None,
        }));
        let progress = first(&race).progress();
        assert!(progress >= before, "{progress:?}");
        before = progress;
    }
    // Between 40 m and 460.
    assert_eq!(laps, [(0, 40.0), (1, 180.0), (2, 320.0), (LAPS, 460.0)]);
    assert_eq!(race.ranking()[0].index(), 0);
    let time = race.time_of(first(&race)).unwrap();
    assert!((15.0..25.0).contains(&time), "{time}");
}

#[test]
fn a_kart_goes_back_and_forth_over_the_lines_of_a_stage() {
    let track = track(&cells(27, ""));
    let mut race = ready(&track, 38.0);
    let laps = |race: &Race| first(race).progress().laps;
    assert_eq!(laps(&race), -1);
    let kart: KartId = race.grid().kart(0).unwrap();
    for (distance, expected) in [(41.0, 0), (181.0, 1), (170.0, 0), (330.0, 2), (30.0, -1)] {
        race.place(kart, distance);
        assert_eq!(laps(&race), expected, "{distance}");
    }
}

#[test]
fn a_kart_that_backs_off_the_start_of_a_stage_comes_back() {
    let mut race = ready(&track(&cells(12, "")), 6.0);
    let back = DriveInput {
        pedal: Pedal::Brake,
        ..DriveInput::default()
    };
    let mut events = Vec::new();
    while !events.iter().any(is_lost) && race.clock() < 10.0 {
        events.extend(step(&mut race, back));
    }
    assert!(events.iter().any(is_lost), "{events:?}");
    assert!((first(&race).progress().distance - 10.0).abs() < 0.1);
}
