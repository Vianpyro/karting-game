#![allow(clippy::expect_used)]

use std::f32::consts::TAU;

use glam::Vec3;
use proptest::prelude::*;
use track::{GRID_PLACES, Track, TrackError};

const EXTRAS: &str =
    "item_rows = [{ distance = 30, boxes = 3 }]\nboost_pads = [{ distance = 60, offset = -1 }]\n";

fn file(points: &[[f32; 3]], width: f32, bank: f32, rest: &str) -> String {
    let points: String = points
        .iter()
        .map(|p| format!("  {{ at = {p:?}, width = {width}, bank = {bank} }},\n"))
        .collect();
    format!("theme = \"test\"\n{rest}points = [\n{points}]\n")
}

fn circle(radius: f32, count: usize) -> Vec<[f32; 3]> {
    (0..count)
        .map(|i| {
            let angle = i as f32 / count as f32 * TAU;
            [radius * angle.cos(), 0.0, radius * angle.sin()]
        })
        .collect()
}

fn ring(radius: f32, rest: &str) -> String {
    file(&circle(radius, 12), 10.0, 0.0, rest)
}

fn refused(source: &str) -> TrackError {
    Track::parse(source).expect_err("this track is invalid")
}

#[test]
fn every_track_of_the_game_is_valid() {
    let directory = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tracks");
    let mut found = 0;
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        let track = Track::parse(&std::fs::read_to_string(&path).unwrap())
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(!track.item_boxes().is_empty(), "{}", path.display());
        found += 1;
    }
    assert!(found > 0);
}

#[test]
fn a_circle_has_the_length_of_a_circle() {
    let track = Track::parse(&ring(50.0, EXTRAS)).unwrap();
    assert!(
        (track.length() - TAU * 50.0).abs() < 0.5,
        "{}",
        track.length()
    );
    assert_eq!(track.theme(), "test");
    assert_eq!(track.item_boxes().len(), 3);
    assert_eq!(track.boost_pads().len(), 1);

    let start = track.at(0.0);
    assert!(start.position.distance(Vec3::new(50.0, 0.0, 0.0)) < 1e-3);
    assert!(start.forward.distance(Vec3::Z) < 1e-3);
    // Y is up, so the right of +Z is -X, towards the centre of this lap.
    assert!(start.right.distance(Vec3::NEG_X) < 1e-3);
    assert!(start.up().distance(Vec3::Y) < 1e-3);
    assert_eq!(start.half_width, 5.0);
    let count = (track.length() * 2.0).ceil() as usize;
    assert_eq!(track.samples().len(), count);
}

#[test]
fn item_boxes_share_the_width_of_the_road() {
    let track = Track::parse(&ring(50.0, EXTRAS)).unwrap();
    let offsets: Vec<f32> = track
        .item_boxes()
        .iter()
        .map(|b| track.place(*b, 30.0).offset)
        .collect();
    for (offset, expected) in offsets.iter().zip([-8.0 / 3.0, 0.0, 8.0 / 3.0]) {
        assert!((offset - expected).abs() < 0.02, "{offsets:?}");
    }
    let pad = track.place(track.boost_pads()[0], 60.0);
    assert!((pad.offset + 1.0).abs() < 0.02 && (pad.distance - 60.0).abs() < 0.05);
}

#[test]
fn banking_lowers_the_right_side() {
    let track = Track::parse(&file(&circle(50.0, 12), 10.0, 20.0, "")).unwrap();
    let road = track.at(40.0);
    assert!((road.right.y + 20f32.to_radians().sin()).abs() < 1e-3);
    assert!(road.up().y > 0.9);
    let above = track.place(road.across(2.0) + road.up() * 0.7, 40.0);
    assert!((above.offset - 2.0).abs() < 0.02 && (above.height - 0.7).abs() < 0.02);
}

#[test]
fn a_lap_wraps_at_the_start_line() {
    let track = Track::parse(&ring(50.0, "")).unwrap();
    let (before, after) = (track.at(-1.0), track.at(track.length() - 1.0));
    assert!(before.position.distance(after.position) < 1e-3);
    assert!(
        track
            .place(track.at(2.0).position, track.length() - 1.0)
            .distance
            < 2.1
    );
    assert!(track.place(before.position, 1.0).distance > track.length() - 1.1);
}

#[test]
fn a_point_across_the_infield_does_not_gain_a_lap() {
    let track = Track::parse(&ring(50.0, "")).unwrap();
    let opposite = track.at(track.length() / 2.0).position;
    assert!(track.place(opposite, 20.0).distance < 30.1);
}

#[test]
fn the_grid_is_two_columns_behind_the_line() {
    let track = Track::parse(&ring(50.0, "")).unwrap();
    assert_eq!(track.grid().len(), GRID_PLACES);
    let first = track.place(track.grid()[0].position, 0.0);
    assert!((track.length() - first.distance - 3.0).abs() < 0.05);
    assert!((first.offset + 1.6).abs() < 0.02);
    let second = track.place(track.grid()[1].position, 0.0);
    assert!((track.length() - second.distance - 5.5).abs() < 0.05);
    assert!((second.offset - 1.6).abs() < 0.02);
}

/// A figure of eight whose second pass is `height` above the first.
fn crossing(base: f32, height: f32) -> String {
    let points: Vec<_> = (0..24)
        .map(|i| {
            let angle = i as f32 / 24.0 * TAU;
            let rise = (1.0 - angle.sin()) / 2.0;
            [
                90.0 * angle.cos(),
                base + height * rise,
                45.0 * (2.0 * angle).sin(),
            ]
        })
        .collect();
    file(&points, 8.0, 0.0, "")
}

#[test]
fn a_road_may_pass_over_itself_only_with_clearance() {
    let bridge = Track::parse(&crossing(10.0, 8.0)).unwrap();
    let quarter = bridge.length() / 4.0;
    let (low, high) = (bridge.at(quarter), bridge.at(3.0 * quarter));
    assert!(high.position.y - low.position.y > 4.0);
    // The same spot of the map belongs to two distances, told apart by the previous one.
    let below = bridge.place(low.position, quarter - 2.0).distance;
    let above = bridge.place(low.position, 3.0 * quarter - 2.0).distance;
    assert!((below - quarter).abs() < 1.0 && (above - 3.0 * quarter).abs() < 11.0);

    assert!(Track::parse(&crossing(10.0, 5.5)).is_ok());
    let TrackError::TouchesItself(first, second) = refused(&crossing(10.0, 3.9)) else {
        panic!("the bridge is too low");
    };
    assert!((first - quarter).abs() < 12.0 && (second - 3.0 * quarter).abs() < 12.0);
}

/// Two straights of 60 m whose centres are `gap` apart, joined by wide loops.
fn side_by_side(gap: f32) -> String {
    let points = [
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 20.0],
        [0.0, 0.0, 40.0],
        [0.0, 0.0, 60.0],
        [-20.0, 0.0, 90.0],
        [gap / 2.0, 0.0, 115.0],
        [gap + 20.0, 0.0, 90.0],
        [gap, 0.0, 60.0],
        [gap, 0.0, 40.0],
        [gap, 0.0, 20.0],
        [gap, 0.0, 0.0],
        [gap + 20.0, 0.0, -30.0],
        [gap / 2.0, 0.0, -55.0],
        [-20.0, 0.0, -30.0],
    ];
    file(&points, 10.0, 0.0, "")
}

#[test]
fn two_roads_side_by_side_need_room() {
    let apart = Track::parse(&side_by_side(13.0));
    assert!(apart.is_ok(), "{:?}", apart.err());
    assert!(matches!(
        refused(&side_by_side(12.5)),
        TrackError::TouchesItself(..)
    ));
}

#[test]
fn the_tightest_turns_do_not_touch_themselves() {
    let track = Track::parse(&file(&circle(18.0, 24), 30.0, 0.0, ""));
    assert!(track.is_ok(), "{:?}", track.err());
}

#[test]
fn width_and_banking_change_smoothly_between_points() {
    let points: String = circle(50.0, 12)
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let (width, bank) = if i % 2 == 0 { (8.0, 0.0) } else { (12.0, 10.0) };
            format!("  {{ at = {p:?}, width = {width:?}, bank = {bank:?} }},\n")
        })
        .collect();
    let track = Track::parse(&format!("theme = \"test\"\npoints = [\n{points}]\n")).unwrap();
    let segment = track.length() / 12.0;
    let bank = |road: track::Sample| (-road.right.y).asin().to_degrees();
    for (at, half_width, degrees) in [
        (0.0, 4.0, 0.0),
        (0.25, 4.3125, 1.5625),
        (0.5, 5.0, 5.0),
        (1.0, 6.0, 10.0),
        (1.5, 5.0, 5.0),
        (2.0, 4.0, 0.0),
    ] {
        let road = track.at(at * segment);
        assert!(
            (road.half_width - half_width).abs() < 0.03,
            "{at}: {road:?}"
        );
        assert!((bank(road) - degrees).abs() < 0.15, "{at}: {}", bank(road));
    }

    let step = track.length() / track.samples().len() as f32;
    let rising = (segment / step) as usize;
    for i in 0..rising {
        let (from, to) = (track.samples()[i], track.samples()[i + 1]);
        assert!(to.half_width >= from.half_width, "sample {i}");
        assert!(bank(to) >= bank(from) - 1e-4, "sample {i}");
        let between = track.at((i as f32 + 0.25) * step).half_width;
        let expected = from.half_width * 0.75 + to.half_width * 0.25;
        assert!((between - expected).abs() < 1e-4, "sample {i}");
    }
}

#[test]
fn a_place_is_searched_ten_metres_each_way() {
    let track = Track::parse(&ring(50.0, "")).unwrap();
    for near in [0.0, 1.0, 100.0, track.length() - 1.0] {
        for away in [-9.0, -4.0, 0.0, 0.2, 4.0, 9.0] {
            let expected = (near + away).rem_euclid(track.length());
            let found = track.place(track.at(near + away).position, near).distance;
            let error = (found - expected).abs();
            assert!(
                error.min(track.length() - error) < 0.02,
                "{near} {away}: {found}"
            );
        }
        for beyond in [-15.0, 15.0f32] {
            let found = track.place(track.at(near + beyond).position, near).distance;
            let moved = (found - near + 50.0).rem_euclid(track.length()) - 50.0;
            assert!(
                (moved - beyond.signum() * 10.0).abs() < 0.6,
                "{near} {beyond}: {moved}"
            );
        }
    }
}

#[test]
fn refuses_each_invalid_file() {
    use TrackError as E;
    let with = |index: usize, point: [f32; 3]| {
        let mut points = circle(50.0, 12);
        points[index] = point;
        file(&points, 10.0, 0.0, "")
    };
    let ring_of = |width: f32, bank: f32| file(&circle(50.0, 12), width, bank, "");

    assert!(matches!(refused("theme = 3"), E::Syntax(_)));
    assert!(matches!(refused(&ring(50.0, "laps = 3\n")), E::Syntax(_)));
    assert_eq!(
        refused(&file(&circle(50.0, 3), 10.0, 0.0, "")),
        E::PointCount(3)
    );
    assert_eq!(
        refused(&file(&circle(50.0, 257), 10.0, 0.0, "")),
        E::PointCount(257)
    );
    assert_eq!(
        refused(&with(2, [0.0, 1001.0, 0.0])),
        E::PointOutOfBounds(2)
    );
    assert_eq!(
        refused(&with(2, [0.0, f32::NAN, 0.0]).replace("NaN", "nan")),
        E::PointOutOfBounds(2)
    );
    assert_eq!(refused(&with(1, [50.0, 0.0, 0.5])), E::PointsTooClose(0));
    assert_eq!(refused(&ring_of(5.9, 0.0)), E::Width(0));
    assert_eq!(refused(&ring_of(30.1, 0.0)), E::Width(0));
    assert_eq!(refused(&ring_of(10.0, 45.5)), E::Bank(0));
    assert_eq!(refused(&ring_of(10.0, -45.5)), E::Bank(0));
    assert!(matches!(refused(&ring(12.0, "")), E::Length(l) if l < 100.0));
    assert!(matches!(refused(&ring(500.0, "")), E::Length(l) if l > 3000.0));
    assert!(matches!(
        refused(&with(6, [-50.0, 40.0, 0.0])),
        E::TooSteep(d) if (128.0..160.0).contains(&d)
    ));
    assert!(matches!(
        refused(&file(&circle(17.0, 12), 30.0, 0.0, "")),
        E::TurnTooTight(_)
    ));

    assert!(matches!(
        refused(&with(6, [-75.0, 0.0, 0.0])),
        E::TurnTooTight(d) if (150.0..220.0).contains(&d)
    ));

    let row = |distance: f32, boxes: u8| {
        refused(&ring(
            50.0,
            &format!("item_rows = [{{ distance = {distance:?}, boxes = {boxes} }}]\n"),
        ))
    };
    assert_eq!(row(-1.0, 3), E::ItemRow(-1.0));
    assert_eq!(row(400.0, 3), E::ItemRow(400.0));
    assert_eq!(row(10.0, 0), E::ItemRow(10.0));
    assert_eq!(row(10.0, 9), E::ItemRow(10.0));

    let pad = |distance: f32, offset: f32| {
        refused(&ring(
            50.0,
            &format!("boost_pads = [{{ distance = {distance:?}, offset = {offset:?} }}]\n"),
        ))
    };
    assert_eq!(pad(400.0, 0.0), E::BoostPad(400.0));
    assert_eq!(pad(10.0, 4.5), E::BoostPad(10.0));
    assert_eq!(pad(10.0, -4.5), E::BoostPad(10.0));
}

fn loops() -> impl Strategy<Value = String> {
    let radii = prop::collection::vec((35.0f32..70.0, 0.0f32..6.0), 6..14);
    (radii, 6.0f32..12.0, -20.0f32..20.0).prop_map(|(radii, width, bank)| {
        let n = radii.len() as f32;
        let points: Vec<_> = radii
            .iter()
            .enumerate()
            .map(|(i, &(r, y))| {
                let angle = i as f32 / n * TAU;
                [r * angle.cos(), y, r * angle.sin()]
            })
            .collect();
        file(&points, width, bank, "")
    })
}

proptest! {
    #[test]
    fn accepted_tracks_keep_their_promises(source in loops(), at in 0.0f32..1.0, across in -1.0f32..1.0) {
        let track = Track::parse(&source);
        prop_assume!(track.is_ok());
        let track = track.unwrap();

        let step = track.length() / track.samples().len() as f32;
        for (i, pair) in track.samples().windows(2).enumerate() {
            let gap = pair[0].position.distance(pair[1].position);
            prop_assert!((gap - step).abs() < 0.02, "gap {gap} at sample {i}");
            prop_assert!(pair[0].forward.dot(pair[0].right).abs() < 1e-4);
        }

        let distance = at * track.length();
        let road = track.at(distance);
        let point = road.across(across * road.half_width);
        let place = track.place(point, distance + 3.0);
        prop_assert!((place.offset - across * road.half_width).abs() < 0.3, "{place:?}");
        prop_assert!(place.height.abs() < 0.3, "{place:?}");

        for spot in track.grid() {
            let place = track.place(spot.position, -10.0);
            prop_assert!(place.offset.abs() < spot.half_width);
        }
    }
}
