//! Karts that drift alone, with automatic driving.

#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use input::{Button, DriveInput, DrivingMode, Pedal, Steer};
use sim::{
    Boost, BoostCause, Drifter, Entrant, Event, Grid, KartEvent, Motion, Race, Side,
    TICKS_PER_SECOND, Tuning, Values, Vehicle,
};

const RIGHT: DriveInput = DriveInput {
    steer: Steer::STRAIGHT,
    pedal: Pedal::Accelerate,
    driving: DrivingMode::Automatic,
    drift: Button::Up,
    item: None,
};

fn steered(steer: f32) -> DriveInput {
    DriveInput {
        steer: Steer::new(steer),
        ..RIGHT
    }
}

/// At this speed, the fastest it goes without a boost, on the left of a wide road.
fn at(top_speed: f32, vehicle: Vehicle) -> Race {
    let entrant = Entrant {
        vehicle,
        ..Entrant::of_place(0)
    };
    let grid = Grid::try_from(vec![entrant]).unwrap();
    let values = Values {
        top_speed,
        ..Values::default()
    };
    let road = ring(400.0, 30.0, "", |_| 0.0);
    let mut race = Race::new(
        road,
        grid,
        Tuning::new(values).unwrap(),
        sim::Items::PutAway,
    );
    for _ in 0..6 * TICKS_PER_SECOND {
        let input = pilot(first(&race), race.track(), -12.0);
        race.step(|_| input);
    }
    race
}

/// Slow enough to turn in circles on the road.
fn rolling() -> Race {
    at(18.0, Vehicle::Clockwork)
}

fn run(race: &mut Race, seconds: f32, input: DriveInput) -> Vec<KartEvent> {
    let ticks = (seconds * TICKS_PER_SECOND as f32).round() as u32;
    let events = (0..ticks).flat_map(|_| race.step(|_| input));
    let of_karts = events.filter_map(|event| match event {
        Event::Kart(_, event) => Some(event),
        Event::Contact { .. } => None,
    });
    of_karts.collect()
}

fn drifter(race: &Race) -> Option<Drifter> {
    match first(race).motion() {
        Motion::Drifting { by, .. } => Some(by),
        _ => None,
    }
}

#[test]
fn a_kart_drifts_alone_once_steered_far_for_a_while() {
    for (steer, side) in [(-1.0, Side::Left), (0.85, Side::Right)] {
        let mut race = rolling();
        assert_eq!(run(&mut race, 0.23, steered(steer)), []);
        let events = run(&mut race, 0.05, steered(steer));
        assert_eq!(events, [KartEvent::DriftStarted(side)]);
        assert_eq!(drifter(&race), Some(Drifter::Kart));
    }
}

#[test]
fn a_kart_does_not_drift_alone_unless_all_of_it_asks_for_it() {
    let brakes = DriveInput {
        pedal: Pedal::Brake,
        ..steered(1.0)
    };
    let by_hand = DriveInput {
        driving: DrivingMode::Manual,
        ..steered(1.0)
    };
    for input in [steered(0.75), brakes, by_hand] {
        assert_eq!(run(&mut rolling(), 0.5, input), []);
    }
    let mut race = rolling();
    for steer in [1.0, -1.0, 1.0, -1.0] {
        assert_eq!(run(&mut race, 0.2, steered(steer)), []);
    }
}

#[test]
fn a_drift_of_the_kart_gives_the_small_boost_however_long_it_is() {
    for seconds in [1.6, 4.0] {
        let mut race = rolling();
        run(&mut race, seconds, steered(1.0));
        assert_eq!(drifter(&race), Some(Drifter::Kart));
        // It outlasts a short pause of the hands.
        assert_eq!(run(&mut race, 0.2, steered(0.0)), []);
        assert_eq!(run(&mut race, 0.2, steered(1.0)), []);
        let small = [
            KartEvent::DriftEnded(Some(Boost::Small)),
            KartEvent::Boosted(BoostCause::Drift(Boost::Small)),
        ];
        assert_eq!(run(&mut race, 0.3, steered(0.0)), small);
    }
}

#[test]
fn a_drift_of_the_kart_ends_at_once_on_the_brake_or_to_the_other_side() {
    let brakes = DriveInput {
        pedal: Pedal::Brake,
        ..steered(1.0)
    };
    for ends in [brakes, steered(-0.5)] {
        let mut race = rolling();
        run(&mut race, 0.6, steered(1.0));
        assert_eq!(drifter(&race), Some(Drifter::Kart));
        let events = run(&mut race, 0.02, ends);
        assert_eq!(events, [KartEvent::DriftEnded(None)]);
    }
}

#[test]
fn a_player_who_holds_the_button_takes_the_drift_over() {
    let held = DriveInput {
        drift: Button::Down,
        ..steered(1.0)
    };
    let mut race = rolling();
    run(&mut race, 1.6, steered(1.0));
    assert_eq!(run(&mut race, 1.5, held), []);
    assert_eq!(drifter(&race), Some(Drifter::Player));
    let events = run(&mut race, 0.02, steered(1.0));
    assert_eq!(events[0], KartEvent::DriftEnded(Some(Boost::Large)));
    assert_eq!(drifter(&race), None);
}

#[test]
fn a_drift_of_the_kart_never_tips_it() {
    for vehicle in Vehicle::ALL {
        let mut race = at(25.0, *vehicle);
        for _ in 0..TICKS_PER_SECOND * 6 / 5 {
            race.step(|_| steered(1.0));
            let up = first(&race).body().orientation * glam::Vec3::Y;
            assert!(up.y > 0.98, "{vehicle:?} {up}");
        }
        assert_eq!(drifter(&race), Some(Drifter::Kart));
    }
}

#[test]
fn the_wheels_behind_slide_more_in_a_drift_of_the_kart_with_less_grip() {
    let slide = |auto_drift_grip| {
        let mut race = rolling();
        let values = Values {
            auto_drift_grip,
            ..**race.tuning()
        };
        race.retune(Tuning::new(values).unwrap());
        run(&mut race, 1.0, steered(1.0));
        assert_eq!(drifter(&race), Some(Drifter::Kart));
        let body = first(&race).body();
        let forward = body.orientation * glam::Vec3::NEG_Z;
        body.velocity.angle_between(forward).to_degrees()
    };
    let slides = [12.0, 3.5].map(slide);
    assert!(slides[1] > slides[0] + 5.0, "{slides:?}");
}
