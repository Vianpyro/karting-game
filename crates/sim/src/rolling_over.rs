#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use glam::{Quat, Vec3};
use input::{Button, DriveInput, DrivingMode, Pedal, Steer};
use proptest::prelude::*;
use track::Track;

use crate::{
    Entrant, Grid, GridSize, Kart, KartEvent, KartId, Motion, Race, TICKS_PER_SECOND, Tuning,
    Vehicle,
};

const GO: DriveInput = DriveInput {
    steer: Steer::STRAIGHT,
    pedal: Pedal::Accelerate,
    driving: DrivingMode::Automatic,
    drift: Button::Up,
    item: None,
};
const BRAKE: DriveInput = DriveInput {
    pedal: Pedal::Brake,
    ..GO
};

/// Almost straight and 30 metres wide, with its karts at rest on the road.
fn plain(karts: usize) -> Race {
    let points: String = (0..48)
        .map(|i| {
            let (z, x) = (i as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
            format!("{{ at = [{}, 0, {}], width = 30 }},", 400.0 * x, 400.0 * z)
        })
        .collect();
    let track = Track::curved(&format!("theme = \"test\"\npoints = [{points}]")).unwrap();
    let grid = GridSize::new(karts).unwrap();
    let mut race = Race::new(
        Arc::new(track),
        grid,
        Tuning::default(),
        crate::Items::PutAway,
    );
    while race.clock() < 0.1 {
        race.step(|_| DriveInput::default());
    }
    for id in grid.karts() {
        race.place(id, 100.0 + 20.0 * id.index() as f32);
    }
    race
}

fn change(race: &mut Race, index: usize, change: impl FnOnce(&mut Kart)) {
    let mut kart = race.karts[index];
    change(&mut kart);
    race.put_back(KartId(index), kart);
}

fn run(race: &mut Race, input: DriveInput, seconds: f32) -> Vec<KartEvent> {
    let ticks = (seconds * TICKS_PER_SECOND as f32) as u32;
    let events = (0..ticks).flat_map(|_| race.step(|_| input));
    events
        .filter_map(|event| match event {
            crate::Event::Kart(KartId(0), event) => Some(event),
            _ => None,
        })
        .collect()
}

fn leaning(race: &Race, index: usize) -> f32 {
    (race.karts[index].body.orientation * Vec3::Y).y
}

fn turned_over(kart: &mut Kart) {
    kart.body.position.y += 1.2;
    kart.body.orientation *= Quat::from_rotation_z(3.0);
}

/// At this speed, facing along the road.
fn fast(speed: f32) -> Race {
    fast_in(Vehicle::Clockwork, speed)
}

fn fast_in(vehicle: Vehicle, speed: f32) -> Race {
    let entrant = Entrant {
        vehicle,
        ..Entrant::of_place(0)
    };
    let mut race = plain(1).with(Grid::try_from(vec![entrant]).unwrap());
    while race.clock() < 0.1 {
        race.step(|_| DriveInput::default());
    }
    race.place(KartId(0), 100.0);
    change(&mut race, 0, |kart| {
        kart.body.velocity = kart.body.forward() * speed;
    });
    race
}

#[test]
fn a_kart_on_its_back_returns_after_a_while() {
    let mut race = plain(1);
    change(&mut race, 0, turned_over);
    run(&mut race, GO, 0.6);
    let kart = race.karts[0];
    assert!(matches!(kart.motion(), Motion::Stranded { .. }), "{kart:?}");

    let events = run(&mut race, GO, 1.0);
    assert!(events.contains(&KartEvent::PutBack), "{events:?}");
    let kart = race.karts[0];
    assert!(matches!(kart.motion(), Motion::Respawning { .. }));
    assert_eq!(kart.protection_left(race.tick()), None);
    assert!(leaning(&race, 0) > 0.999);

    assert_eq!(run(&mut race, GO, 1.2), [KartEvent::Returned]);
    let left = race.karts[0].protection_left(race.tick()).unwrap();
    assert!((1.0..=2.0).contains(&left), "{left}");
    run(&mut race, GO, 2.0);
    assert_eq!(race.karts[0].protection_left(race.tick()), None);
}

#[test]
fn a_kart_that_lands_on_its_wheels_drives_on() {
    let mut race = fast(15.0);
    change(&mut race, 0, |kart| {
        kart.body.position.y += 1.5;
        kart.body.orientation *= Quat::from_rotation_z(0.5);
    });
    let events = run(&mut race, GO, 3.0);
    assert!(!events.contains(&KartEvent::PutBack), "{events:?}");
    assert_eq!(race.karts[0].motion(), Motion::Rolling);
    assert!(race.karts[0].body.speed() > 20.0);
}

#[test]
fn a_kart_is_stranded_by_its_body_on_the_ground_and_no_wheel_that_drives() {
    let after = |input: DriveInput, lifted: f32, height: f32| {
        let mut race = plain(1);
        change(&mut race, 0, |kart| {
            kart.body.position.y += height;
            kart.body.orientation *= Quat::from_rotation_x(lifted);
        });
        race.step(|_| input);
        race.karts[0].motion()
    };
    for input in [GO, DriveInput::default()] {
        // On its four wheels, so low that it scrapes.
        assert_eq!(after(input, 0.0, -0.27), Motion::Rolling);
        // On its wheels in front, clear of the road.
        assert_eq!(after(input, -0.2, 0.15), Motion::Rolling);
        assert!(matches!(after(input, 3.0, 1.1), Motion::Stranded { .. }));
    }
}

#[test]
fn the_brake_stops_a_kart_that_turns_in_the_air() {
    let spin = |input| {
        let mut race = fast(10.0);
        change(&mut race, 0, |kart| {
            kart.body.position.y += 6.0;
            kart.body.spin = Vec3::new(3.0, 1.0, -2.0);
        });
        run(&mut race, input, 0.3);
        race.karts[0].body.spin.length()
    };
    let (alone, held) = (spin(GO), spin(BRAKE));
    assert!((1.0..2.0).contains(&alone), "{alone}");
    // 36 ticks, each one leaving 11 twelfths of it.
    let left = held / alone;
    assert!((left - (11.0_f32 / 12.0).powi(36)).abs() < 1e-3, "{left}");
}

#[test]
fn only_a_crooked_landing_rolls_a_kart_over() {
    let by_hand = DriveInput {
        driving: DrivingMode::Manual,
        ..GO
    };
    let lowest = |vehicle, turn: Quat| {
        let mut race = fast_in(vehicle, 28.0);
        change(&mut race, 0, |kart| {
            kart.body.position.y += 5.0;
            kart.body.orientation *= turn;
        });
        (0..3 * TICKS_PER_SECOND).fold(1.0, |lowest: f32, _| {
            race.step(|_| by_hand);
            lowest.min(leaning(&race, 0))
        })
    };
    for vehicle in Vehicle::ALL {
        for turn in [
            Quat::from_rotation_x(0.35),
            Quat::from_rotation_x(-0.35),
            Quat::from_rotation_z(0.35),
            Quat::from_rotation_y(0.15),
        ] {
            let lowest = lowest(*vehicle, turn);
            assert!(lowest > 0.8, "{vehicle:?} {turn}: {lowest}");
        }
        for turn in [Quat::from_rotation_z(1.3), Quat::from_rotation_x(-1.3)] {
            let lowest = lowest(*vehicle, turn);
            assert!(lowest < 0.3, "{vehicle:?} {turn}: {lowest}");
        }
    }
}

/// How far a kart leans while it turns right from the left of the road.
fn lowest(mut race: Race, input: DriveInput) -> f32 {
    change(&mut race, 0, |kart| {
        kart.body.position -= kart.body.orientation * Vec3::X * 12.0;
    });
    let ticks = (1.2 * TICKS_PER_SECOND as f32) as u32;
    (0..ticks).fold(1.0, |lowest: f32, _| {
        race.step(|_| input);
        lowest.min(leaning(&race, 0))
    })
}

/// Heavy or narrow enough for its height to roll over in a turn.
const TALL: [Vehicle; 2] = [Vehicle::Soapbox, Vehicle::Tractor];

#[test]
fn turning_at_top_speed_tips_only_tall_karts_with_a_boost() {
    let right = DriveInput {
        steer: Steer::new(1.0),
        driving: DrivingMode::Manual,
        ..GO
    };
    for vehicle in Vehicle::ALL {
        let calm = lowest(fast_in(*vehicle, 25.0), right);
        assert!(calm > 0.98, "{vehicle:?} {calm}");
        let mut race = fast_in(*vehicle, 33.0);
        change(&mut race, 0, |kart| kart.boost_for_test(1_000));
        let boosted = lowest(race, right);
        assert_eq!(
            boosted < 0.9,
            TALL.contains(vehicle),
            "{vehicle:?} {boosted}"
        );
    }
}

#[test]
fn a_drift_is_only_risky_in_a_tall_kart_with_the_accelerator_in_hand() {
    for vehicle in Vehicle::ALL {
        let tilt = |driving| {
            let drift = DriveInput {
                steer: Steer::new(1.0),
                drift: Button::Down,
                driving,
                ..GO
            };
            lowest(fast_in(*vehicle, 25.0), drift)
        };
        let (automatic, manual) = (tilt(DrivingMode::Automatic), tilt(DrivingMode::Manual));
        assert!(automatic > 0.98, "{vehicle:?} {automatic}");
        assert_eq!(manual < 0.9, TALL.contains(vehicle), "{vehicle:?} {manual}");
    }
}

#[test]
fn an_automatic_drift_catches_a_slide_that_would_tip_the_kart() {
    let tilt = |driving| {
        let mut race = fast_in(Vehicle::Tractor, 25.0);
        change(&mut race, 0, |kart| {
            kart.body.velocity += kart.body.orientation * Vec3::X * 25.0;
            kart.boost_for_test(1_000);
        });
        let drift = DriveInput {
            steer: Steer::new(1.0),
            drift: Button::Down,
            driving,
            ..GO
        };
        lowest(race, drift)
    };
    let (automatic, manual) = (tilt(DrivingMode::Automatic), tilt(DrivingMode::Manual));
    assert!(automatic > 0.98 && manual < 0.0, "{automatic} {manual}");
}

#[test]
fn a_contact_turns_a_kart_without_rolling_it_over() {
    let hit = |protected: bool| {
        let mut race = plain(2);
        let target = race.karts[0].body;
        change(&mut race, 1, |kart| {
            let right = target.orientation * Vec3::X;
            kart.body = target;
            kart.body.position += right * 2.0 - target.forward() * 0.8;
            kart.body.velocity = right * -20.0;
        });
        if protected {
            let until = race.tick().after(2.0);
            change(&mut race, 0, |kart| kart.protected_until = until);
        }
        let mut lowest = 1.0_f32;
        let mut spin = 0.0_f32;
        for _ in 0..120 {
            race.step(|_| GO);
            lowest = lowest.min(leaning(&race, 0));
            spin = spin.max(race.karts[0].body.spin.y.abs());
        }
        let moved = race.karts[0].body.position.distance(target.position);
        assert!(moved > 0.5, "{moved}");
        (lowest, spin)
    };
    let (free, protected) = (hit(false), hit(true));
    assert!(
        free.0 > 0.98 && protected.0 > 0.98,
        "{free:?} {protected:?}"
    );
    assert!(free.1 > 1.0 && protected.1 < 0.5, "{free:?} {protected:?}");
}

/// Seconds until a kart drives after being thrown, unless it never does.
fn drives_after(velocity: Vec3, spin: Vec3, turned: Quat, height: f32) -> Option<f32> {
    let mut race = plain(1);
    change(&mut race, 0, |kart| {
        kart.body.position.y += height;
        kart.body.velocity = velocity;
        kart.body.spin = spin;
        kart.body.orientation = turned;
    });
    (1..100).map(|n| n as f32 / 10.0).find(|_| {
        run(&mut race, GO, 0.1);
        let kart = race.karts[0];
        assert!(kart.body.position.is_finite() && kart.body.spin.length() < 60.0);
        kart.motion() == Motion::Rolling && kart.body.speed() > 3.0
    })
}

#[test]
fn a_hard_landing_does_not_sink_a_kart_into_the_road() {
    let (velocity, spin) = (Vec3::X * -28.85, Vec3::new(-9.66, 4.42, 0.0));
    let after = drives_after(velocity, spin, Quat::from_rotation_z(4.823), 0.612);
    assert!(after.is_some());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(100))]

    #[test]
    fn a_kart_always_drives_again(
        velocity in prop::array::uniform3(-30.0_f32..30.0),
        spin in prop::array::uniform3(-10.0_f32..10.0),
        axis in prop::array::uniform3(-1.0_f32..1.0),
        turned in 0.0_f32..6.3,
        height in 0.5_f32..3.0,
    ) {
        let axis = Vec3::from(axis).normalize_or(Vec3::X);
        let turned = Quat::from_axis_angle(axis, turned);
        prop_assert!(drives_after(velocity.into(), spin.into(), turned, height).is_some());
    }

    #[test]
    fn the_edge_of_the_road_does_not_throw_a_kart_up(
        angle in -1.5_f32..1.5,
        speed in 0.0_f32..27.0,
        offset in 15.0_f32..17.6,
        slide in -6.0_f32..10.0,
        steer in -1.0_f32..1.0,
    ) {
        /// In metres per second. Karts used to leave it at up to 27.
        const FASTEST: f32 = 8.0;
        let mut race = plain(1);
        change(&mut race, 0, |kart| {
            let right = kart.body.orientation * Vec3::X;
            kart.body.position += right * offset;
            kart.body.orientation = Quat::from_rotation_y(-angle) * kart.body.orientation;
            kart.body.velocity = kart.body.forward() * speed + right * slide;
        });
        let input = DriveInput { pedal: Pedal::Coast, steer: Steer::new(steer), ..GO };
        for _ in 0..300 {
            race.step(|_| input);
            let body = race.karts[0].body;
            let centre = race.chassis_of(KartId(0)).centre_of_gravity;
            let rising = body.speed_at(body.orientation * centre).y;
            prop_assert!(rising < FASTEST, "{rising}");
        }
    }
}

/// It hung there for more than five seconds, with a driven wheel on the road.
#[test]
fn a_kart_caught_on_the_edge_is_put_back() {
    let axis = Vec3::new(0.136_422_49, -0.635_275_6, -0.935_889_5).normalize();
    let velocity = Vec3::new(-5.247_088, 20.054_619, -3.243_087);
    let spin = Vec3::new(0.090_395_67, 0.565_615_7, -2.688_319_7);
    let turned = Quat::from_axis_angle(axis, 5.171_561_2);
    let after = drives_after(velocity, spin, turned, 1.618_763_1);
    assert!(after.is_some_and(|seconds| seconds < 7.0), "{after:?}");
}

/// Each small hop used to start its second again, for more than ten seconds.
#[test]
fn a_kart_that_hops_on_its_side_is_put_back() {
    let axis = Vec3::new(0.980_510_7, 0.0, -0.872_650_7).normalize();
    let velocity = Vec3::new(-14.350_405, 17.328_4, 27.164_894);
    let spin = Vec3::new(-5.698_680_4, -0.731_188_7, 2.252_452_9);
    let turned = Quat::from_axis_angle(axis, 3.063_229_8);
    let after = drives_after(velocity, spin, turned, 2.253_490_7);
    assert!(after.is_some_and(|seconds| seconds < 7.0), "{after:?}");
}

#[test]
fn a_kart_on_its_side_stays_down_while_it_hops_slowly() {
    let after = |speed: f32| {
        let mut race = plain(1);
        let since = race.tick();
        change(&mut race, 0, |kart| {
            kart.motion = Motion::Stranded { since };
            kart.body.position.y += 2.0;
            kart.body.orientation *= Quat::from_rotation_z(1.6);
            kart.body.velocity = Vec3::Y * speed;
        });
        race.step(|_| GO);
        race.karts[0].motion()
    };
    assert!(matches!(after(3.0), Motion::Stranded { .. }));
    assert!(matches!(after(12.0), Motion::Airborne { .. }));
}

#[test]
fn a_kart_lands_until_it_rests_on_its_wheels() {
    let mut race = fast(20.0);
    change(&mut race, 0, |kart| {
        kart.body.position.y += 1.5;
        kart.body.orientation *= Quat::from_rotation_z(0.3);
    });
    let kart = race.grid().kart(0).unwrap();
    let mut ticks = 0;
    while race.karts[0].motion() != Motion::Landing {
        race.step(|_| GO);
        assert!(race.clock() < 10.0);
    }
    while race.karts[0].motion() == Motion::Landing {
        assert!(race.forces(kart, GO).is_some());
        race.step(|_| GO);
        ticks += 1;
    }
    assert!((2..TICKS_PER_SECOND / 2).contains(&ticks), "{ticks}");
    assert_eq!(race.karts[0].motion(), Motion::Rolling);
}

#[test]
fn only_a_rough_contact_leaves_the_wheels_free_to_tip_a_kart() {
    let after = |speed: f32| {
        let mut race = plain(2);
        let target = race.karts[0].body;
        change(&mut race, 1, |kart| {
            let right = target.orientation * Vec3::X;
            kart.body = target;
            kart.body.position += right * 1.35;
            kart.body.velocity = right * -speed;
        });
        race.step(|_| GO);
        race.karts[0].motion()
    };
    assert_eq!(after(8.0), Motion::Settling);
    assert_eq!(after(12.0), Motion::Rolling);
}
