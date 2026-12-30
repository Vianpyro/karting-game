#![allow(clippy::unwrap_used)]

use std::f32::consts::{PI, TAU};
use std::sync::Arc;

use glam::{Quat, Vec3, Vec3Swizzles};
use input::DriveInput;
use track::Track;

use crate::{Body, Driver, Entrant, Grid, GridSize, Race, Tuning, Vehicle};

/// Walls beside a road that goes north, this far from it.
fn fenced<const N: usize>(offsets: [f32; N], thickness: f32) -> Arc<Track> {
    let points: String = [
        [0, 100],
        [0, 0],
        [0, -100],
        [0, -200],
        [100, -300],
        [200, -200],
        [200, 0],
        [100, 200],
    ]
    .map(|[x, z]| format!("{{ at = [{x}.0, 0.0, {z}.0], width = 12.0 }},"))
    .concat();
    let walls = offsets.map(|offset| {
        format!("[[walls]]\nfrom = 120.0\nto = 180.0\noffset = {offset:?}\nthickness = {thickness:?}\nheight = 8.0\n")
    });
    let source = format!("theme = \"test\"\npoints = [{points}]\n{}", walls.concat());
    Arc::new(Track::curved(&source).unwrap())
}

/// The thinnest walls.
const THIN: f32 = 0.05;

fn turned(body: Body, angle: f32) -> Body {
    Body {
        orientation: Quat::from_rotation_y(angle) * body.orientation,
        ..body
    }
}

/// How far a point is inside a kart, seen from above. Negative outside.
fn pierced(body: &Body, vehicle: Vehicle, point: Vec3) -> f32 {
    let at = (point - body.middle(vehicle.chassis())).xz();
    let (mut nearest, mut is_inside) = (f32::MAX, true);
    for [from, to] in body.silhouette(vehicle.chassis()) {
        let (along, away) = (to - from, at - from);
        let share = (away.dot(along) / along.length_squared()).clamp(0.0, 1.0);
        nearest = nearest.min(away.distance(along * share));
        is_inside &= along.perp_dot(away) > 0.0;
    }
    if is_inside { nearest } else { -nearest }
}

/// On its wheels, on its side and on its roof.
const ROLLS: [f32; 3] = [0.0, PI / 2.0, 2.8];

#[test]
fn the_thinnest_wall_stops_every_kart_at_any_speed() {
    let track = fenced([-3.0, 3.0], THIN);
    let road = track.at(150.0);
    let mut struck = 0;
    for vehicle in Vehicle::ALL {
        let chassis = vehicle.chassis();
        for speed in [5.0, 60.0, 200.0, 400.0] {
            for way in (0..16).map(|n| n as f32 * TAU / 16.0) {
                for (angle, spin, roll) in [
                    (0.0, 0.0, 0.0),
                    (0.7, 0.0, PI / 2.0),
                    (PI / 2.0, 6.0, 0.0),
                    (3.0, -20.0, 2.8),
                ] {
                    let mut body = turned(Body::at_rest(&road), angle);
                    body.position.y += 1.5;
                    body.orientation *= Quat::from_rotation_z(roll);
                    body.velocity = Quat::from_rotation_y(way) * road.forward * speed;
                    body.spin.y = spin;
                    let start = body.middle(chassis);
                    assert!(start.y > road.position.y + 0.2, "{start}");
                    let case =
                        format!("{vehicle:?} at {speed} m/s, {way} rad, {angle}, {spin}, {roll}");
                    for _ in 0..240 {
                        let before = body;
                        body.move_by(Vec3::ZERO, Vec3::ZERO, chassis);
                        struck +=
                            usize::from(body.hit_barriers(&before, chassis, &track).is_some());
                        if (body.position - road.position).dot(road.forward).abs() > 20.0 {
                            break;
                        }
                        let middle = body.middle(chassis);
                        for barrier in track.barriers() {
                            assert_eq!(barrier.way_back(start, middle), None, "{case}");
                            for corner in chassis.corners {
                                let at = body.position + body.orientation * corner;
                                let out = barrier.way_back(middle, at);
                                let depth = out.map_or(0.0, |out| out.depth);
                                assert!(depth < 0.05, "{case}: {depth} m through");
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(struck > 1000, "{struck}");
}

#[test]
fn the_end_of_a_wall_does_not_enter_a_kart() {
    let tracks = [THIN, 1.0, 3.0].map(|thickness| fenced([4.0], thickness));
    let mut struck = 0;
    for (track, barrier) in tracks
        .iter()
        .flat_map(|track| track.barriers().iter().map(move |one| (track, one)))
    {
        let end = barrier.ends()[0];
        for vehicle in Vehicle::ALL {
            let chassis = vehicle.chassis();
            for speed in [12.0, 90.0, 400.0] {
                for aside in (-5..=5).map(|n| n as f32 * 0.2) {
                    for (angle, roll) in [0.0, 0.4, PI / 2.0, PI]
                        .into_iter()
                        .flat_map(|angle| ROLLS.map(|roll| (angle, roll)))
                    {
                        let road = track.at(110.0);
                        let mut body = turned(Body::at_rest(&road), angle);
                        body.position = end - road.forward * 3.5 + road.right * aside;
                        body.position.y = road.position.y + 1.5;
                        body.orientation *= Quat::from_rotation_z(roll);
                        body.velocity = road.forward * speed;
                        let case =
                            format!("{vehicle:?} at {speed} m/s, {aside} m, {angle} rad, {roll}");
                        for _ in 0..30 {
                            let before = body;
                            body.move_by(Vec3::ZERO, Vec3::ZERO, chassis);
                            struck +=
                                usize::from(body.hit_barriers(&before, chassis, track).is_some());
                            let depth = pierced(&body, *vehicle, end) + barrier.half_thickness();
                            assert!(depth < 0.05, "{case}: {depth} m inside");
                            if body.position.xz().distance(end.xz()) > 6.0 {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(struck > 300, "{struck}");
}

#[test]
fn a_kart_between_two_walls_too_close_for_it_stays_there() {
    let track = fenced([3.0, 3.7], THIN);
    let road = track.at(150.0);
    let chassis = Vehicle::USUAL.chassis();
    for speed in [0.0, 5.0, 60.0, 200.0] {
        for angle in [0.0, 0.8, PI / 2.0] {
            let mut body = turned(Body::at_rest(&road), angle);
            body.position = road.across(6.0 + 3.35);
            body.velocity = (road.right + road.forward) * speed;
            let start = body.middle(chassis);
            for _ in 0..240 {
                let before = body;
                body.move_by(Vec3::ZERO, Vec3::ZERO, chassis);
                body.hit_barriers(&before, chassis, &track);
                let middle = body.middle(chassis);
                assert!(
                    middle.distance(before.middle(chassis)) < 4.0,
                    "{speed} m/s, {angle}"
                );
                if (middle - start).dot(road.forward).abs() > 25.0 {
                    break;
                }
                for barrier in track.barriers() {
                    assert_eq!(
                        barrier.way_back(start, middle),
                        None,
                        "{speed} m/s, {angle}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_kart_is_not_pushed_through_a_wall_by_another() {
    let track = fenced([-3.0, 3.0], THIN);
    let karts = [Vehicle::Soapbox, Vehicle::Tractor].map(|vehicle| Entrant {
        driver: Driver::Helmet,
        vehicle,
    });
    let size = GridSize::new(2).unwrap();
    let race = Race::new(
        track.clone(),
        size,
        Tuning::default(),
        crate::Items::PutAway,
    );
    let mut race = race.with(Grid::try_from(karts.to_vec()).unwrap());
    while race.clock() < 0.1 {
        race.step(|_| DriveInput::default());
    }
    let road = track.at(150.0);
    let start = road.position + Vec3::Y * 0.5;
    for speed in [0.0, 30.0, 90.0, 250.0] {
        let mut race = race.clone();
        let ids: Vec<_> = race.grid().karts().collect();
        for (id, aside) in ids.iter().zip([8.1, 7.9]) {
            race.place(*id, 150.0);
            race.karts[id.index()].body.position = road.across(aside);
        }
        race.karts[1].body.velocity = road.right * speed;
        for _ in 0..60 {
            race.step(|_| DriveInput::default());
            for id in &ids {
                let kart = race.kart(*id).unwrap();
                let middle = kart.body.middle(race.chassis_of(*id));
                for barrier in track.barriers() {
                    assert_eq!(barrier.way_back(start, middle), None, "{speed} m/s");
                }
            }
        }
    }
}
