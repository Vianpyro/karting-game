#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use glam::{Quat, Vec3};
use input::{Acceleration, Button, DriveInput, Pedal, Steer};
use proptest::prelude::*;
use track::Track;

use crate::{GridSize, Kart, KartEvent, KartId, Motion, Race, TICKS_PER_SECOND, Tuning};

const GO: DriveInput = DriveInput {
    steer: Steer::STRAIGHT,
    pedal: Pedal::Accelerate,
    acceleration: Acceleration::Automatic,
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
    let track = Track::parse(&format!("theme = \"test\"\npoints = [{points}]")).unwrap();
    let grid = GridSize::new(karts).unwrap();
    let mut race = Race::new(Arc::new(track), grid, Tuning::default());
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

/// At top speed, facing along the road.
fn fast(speed: f32) -> Race {
    let mut race = plain(1);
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
    println!(
        "{:?}",
        race.karts[0].protected_until.seconds_since(race.tick())
    );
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
    assert!(spin(BRAKE) < 0.3);
    assert!((spin(GO) - 14.0_f32.sqrt()).abs() < 1e-3);
}

fn lowest(race: &mut Race, input: DriveInput, seconds: f32) -> f32 {
    let mut lowest = 1.0_f32;
    for _ in 0..(seconds * TICKS_PER_SECOND as f32) as u32 {
        race.step(|_| input);
        lowest = lowest.min(leaning(race, 0));
    }
    lowest
}

#[test]
fn turning_at_top_speed_tips_only_with_a_boost() {
    let right = DriveInput {
        steer: Steer::new(1.0),
        ..GO
    };
    let calm = lowest(&mut fast(25.0), right, 1.0);
    assert!(calm > 0.98, "{calm}");
    let mut race = fast(33.0);
    change(&mut race, 0, |kart| kart.boost_for_test(1_000));
    let boosted = lowest(&mut race, right, 1.0);
    assert!(boosted < 0.9, "{boosted}");
}

#[test]
fn a_drift_is_only_risky_with_the_accelerator_in_hand() {
    let tilt = |acceleration| {
        let drift = DriveInput {
            steer: Steer::new(1.0),
            drift: Button::Down,
            acceleration,
            ..GO
        };
        lowest(&mut fast(25.0), drift, 1.0)
    };
    let (automatic, manual) = (tilt(Acceleration::Automatic), tilt(Acceleration::Manual));
    assert!(automatic > 0.98, "{automatic}");
    assert!(manual < automatic - 0.01, "{manual} {automatic}");
}

#[test]
fn a_contact_turns_and_tilts_a_kart_that_is_not_protected() {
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
    let (tilt, spin) = hit(false);
    assert!(tilt < 0.995 && spin > 1.0, "{tilt} {spin}");
    let (tilt, _) = hit(true);
    assert!(tilt > 0.98, "{tilt}");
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
        let mut race = plain(1);
        change(&mut race, 0, |kart| {
            kart.body.position.y += height;
            kart.body.velocity = velocity.into();
            kart.body.spin = spin.into();
            let axis = Vec3::from(axis).normalize_or(Vec3::X);
            kart.body.orientation = Quat::from_axis_angle(axis, turned);
        });
        let mut waited = 0.0;
        let drives = |race: &Race| {
            race.karts[0].motion() == Motion::Rolling && race.karts[0].body.speed() > 3.0
        };
        while !drives(&race) {
            run(&mut race, GO, 0.1);
            let body = race.karts[0].body;
            prop_assert!(body.position.is_finite() && body.spin.length() < 60.0, "{body:?}");
            waited += 0.1;
            prop_assert!(waited < 10.0, "{:?}", race.karts[0]);
        }
    }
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
