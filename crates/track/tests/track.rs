#![allow(clippy::expect_used)]

use std::f32::consts::TAU;

use glam::Vec3;
use proptest::prelude::*;
use track::{GRID_PLACES, Place, Spot, Track, TrackError, VERGE, Way};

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
    Track::curved(source).expect_err("this track is invalid")
}

#[test]
fn a_circle_has_the_length_of_a_circle() {
    let track = Track::curved(&ring(50.0, EXTRAS)).unwrap();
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
    let track = Track::curved(&ring(50.0, EXTRAS)).unwrap();
    let offsets: Vec<f32> = track
        .item_boxes()
        .iter()
        .map(|b| track.place(*b, 30.0).offset)
        .collect();
    for (offset, expected) in offsets.iter().zip([-8.0 / 3.0, 0.0, 8.0 / 3.0]) {
        assert!((offset - expected).abs() < 0.02, "{offsets:?}");
    }
    let pad = track.place(track.boost_pads()[0].position, 60.0);
    assert!((pad.offset + 1.0).abs() < 0.02 && (pad.distance - 60.0).abs() < 0.05);
}

#[test]
fn banking_lowers_the_right_side() {
    let track = Track::curved(&file(&circle(50.0, 12), 10.0, 20.0, "")).unwrap();
    let road = track.at(40.0);
    assert!((road.right.y + 20f32.to_radians().sin()).abs() < 1e-3);
    assert!(road.up().y > 0.9);
    let above = track.place(road.across(2.0) + road.up() * 0.7, 40.0);
    assert!((above.offset - 2.0).abs() < 0.02 && (above.height - 0.7).abs() < 0.02);
}

#[test]
fn a_lap_wraps_at_the_start_line() {
    let track = Track::curved(&ring(50.0, "")).unwrap();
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
    let track = Track::curved(&ring(50.0, "")).unwrap();
    let opposite = track.at(track.length() / 2.0).position;
    assert!(track.place(opposite, 20.0).distance < 30.1);
}

#[test]
fn the_grid_is_two_columns_behind_the_line() {
    let track = Track::curved(&ring(50.0, "")).unwrap();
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
    let bridge = Track::curved(&crossing(10.0, 8.0)).unwrap();
    let quarter = bridge.length() / 4.0;
    let (low, high) = (bridge.at(quarter), bridge.at(3.0 * quarter));
    assert!(high.position.y - low.position.y > 4.0);
    // The same spot of the map belongs to two distances, told apart by the previous one.
    let below = bridge.place(low.position, quarter - 2.0).distance;
    let above = bridge.place(low.position, 3.0 * quarter - 2.0).distance;
    assert!((below - quarter).abs() < 1.0 && (above - 3.0 * quarter).abs() < 11.0);

    assert!(Track::curved(&crossing(10.0, 5.5)).is_ok());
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
    let apart = Track::curved(&side_by_side(16.0));
    assert!(apart.is_ok(), "{:?}", apart.err());
    assert!(matches!(
        refused(&side_by_side(15.5)),
        TrackError::TouchesItself(..)
    ));
}

#[test]
fn the_tightest_turns_do_not_touch_themselves() {
    let track = Track::curved(&file(&circle(18.0, 24), 30.0, 0.0, ""));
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
    let track = Track::curved(&format!("theme = \"test\"\npoints = [\n{points}]\n")).unwrap();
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
    let track = Track::curved(&ring(50.0, "")).unwrap();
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
    assert_eq!(refused(&with(11, [50.0, 0.0, -0.5])), E::PointsTooClose(11));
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

/// Two straights of 200 m along z, joined by half circles. Karts start towards +z.
fn stadium(forks: &str) -> String {
    stadium_of(40.0, forks)
}

fn stadium_of(radius: f32, forks: &str) -> String {
    let bend = |z: f32, from: f32| {
        (0..=6).map(move |i| {
            let angle = from + i as f32 / 6.0 * TAU / 2.0;
            [radius * angle.cos(), 0.0, z + radius * angle.sin()]
        })
    };
    let points: Vec<_> = [0.0, 20.0, 60.0, 130.0, 180.0]
        .map(|z| [radius, 0.0, z])
        .into_iter()
        .chain(bend(200.0, 0.0))
        .chain([[-radius, 0.0, 130.0], [-radius, 0.0, 60.0]])
        .chain(bend(0.0, TAU / 2.0).take(6))
        .collect();
    file(&points, 12.0, 0.0, "") + forks
}

fn fork(leaves: f32, joins: f32, points: &[[f32; 3]], rest: &str) -> String {
    let points: String = points
        .iter()
        .map(|p| format!("{{ at = {p:?}, width = 8 }}, "))
        .collect();
    format!("[[forks]]\nleaves = {leaves:?}\njoins = {joins:?}\npoints = [{points}]\n{rest}")
}

/// Outside the first straight, 26 m from its centre and 3 m above it.
const BYPASS: [[f32; 3]; 2] = [[66.0, 3.0, 70.0], [66.0, 3.0, 110.0]];

fn on(way: Way, distance: f32) -> Spot {
    Spot { distance, way }
}

/// Goes along a road from end to end, `across` metres from its centre.
fn followed(track: &Track, road: &[track::Sample], from: Spot, across: f32) -> Vec<Place> {
    let mut near = from;
    road.iter()
        .map(|sample| {
            let place = track.place(sample.across(across), near);
            near = place.spot();
            place
        })
        .collect()
}

#[test]
fn a_fork_leaves_the_lap_and_joins_it_again() {
    let rest = "item_rows = [{ distance = 60, boxes = 2 }]\nboost_pads = [{ distance = 70, offset = 1 }]\n";
    let track = Track::curved(&stadium(&fork(20.0, 160.0, &BYPASS, rest))).unwrap();
    let road: Vec<_> = track.forks().next().unwrap().to_vec();
    assert_eq!(track.forks().count(), 1);
    assert!(track.has(Way::Lap) && track.has(Way::Fork(0)) && !track.has(Way::Fork(1)));

    let way = Way::Fork(0);
    for (end, distance) in [(road[0], 20.0), (road[road.len() - 1], 160.0)] {
        let lap = track.at(distance);
        assert!(end.position.distance(lap.position) < 1e-3);
        assert!(end.forward.dot(lap.forward) > 0.999);
        assert_eq!(end.half_width, 4.0);
        assert!(track.at(on(way, distance)).position.distance(lap.position) < 1e-3);
    }
    assert!((track.at(on(way, 90.0)).position.y - 3.0).abs() < 0.3);
    // Beyond its ends it goes no further.
    assert_eq!(track.at(on(way, 500.0)), road[road.len() - 1]);
    assert_eq!(track.at(on(way, 0.0)), road[0]);
    assert_eq!(track.at(on(Way::Fork(9), 90.0)), track.at(90.0));

    // Boxes and pads are measured from where the fork leaves.
    let step = road[0].position.distance(road[1].position);
    let sixty = road[(60.0 / step).round() as usize];
    let [a, b] = [0, 1].map(|i| track.item_boxes()[i]);
    assert!(((a + b) / 2.0).distance(sixty.position) < 0.5);
    let seventy = road[(70.0 / step).round() as usize];
    let pad = track.boost_pads()[0];
    assert!(pad.position.distance(seventy.across(1.0)) < 0.5);
    assert!(pad.up().dot(seventy.up()) > 0.999 && pad.forward.dot(seventy.forward) > 0.99);
}

#[test]
fn a_point_changes_road_only_where_they_meet() {
    let track = Track::curved(&stadium(&fork(20.0, 160.0, &BYPASS, ""))).unwrap();
    let road: Vec<_> = track.forks().next().unwrap().to_vec();
    let way = Way::Fork(0);

    let places = followed(&track, &road, 20.0.into(), 0.0);
    assert_eq!(places[4].way, Way::Lap, "still within the lap");
    let entered = places.iter().position(|p| p.way == way).unwrap();
    let left = places.iter().rposition(|p| p.way == way).unwrap();
    assert!(places[entered..=left].iter().all(|p| p.way == way));
    assert!((5.0..40.0).contains(&(entered as f32 / 2.0)));
    let (last, end) = (places[places.len() - 1], road.len() - 1);
    assert!(last.way == Way::Lap && left < end, "back on the lap");
    assert!((last.distance - 160.0).abs() < 0.5);
    for (i, pair) in places.windows(2).enumerate() {
        let step = pair[1].distance - pair[0].distance;
        assert!((0.0..1.5).contains(&step), "{step} m at sample {i}");
        assert!(pair[1].height.abs() < 0.1, "a step at sample {i}");
        let ground = track.at(pair[1].spot()).half_width;
        assert!(pair[1].offset.abs() <= ground + 0.1, "sample {i}");
    }

    // Off the fork while the two meet, towards the lap or away from it.
    let near = places[entered].spot();
    let beside = road[entered];
    let inwards = track.place(beside.across(5.0), near);
    let outwards = track.place(beside.across(-5.0), near);
    assert_eq!((inwards.way, outwards.way), (Way::Lap, way));

    // Backwards too.
    let back: Vec<_> = road.iter().rev().copied().collect();
    let places = followed(&track, &back, 160.0.into(), 0.0);
    assert!(places.iter().any(|p| p.way == way));
    let last = places[places.len() - 1];
    assert!(last.way == Way::Lap && (last.distance - 20.0).abs() < 0.5);

    // Beside the middle of a road, the other one is out of reach.
    let middle = track.at(90.0);
    let fallen = track.place(middle.across(-26.0), 90.0);
    assert_eq!((fallen.way, fallen.offset.round()), (Way::Lap, -26.0));
    let lost = track.place(middle.position, on(way, 90.0));
    assert_eq!(lost.way, way);
    assert!(lost.offset.abs() > 20.0);
}

#[test]
fn a_place_on_a_fork_is_searched_ten_metres_each_way() {
    let track = Track::curved(&stadium(&fork(20.0, 160.0, &BYPASS, ""))).unwrap();
    let way = Way::Fork(0);
    let road = track.forks().next().unwrap();
    let places = followed(&track, road, 20.0.into(), 0.0);
    for i in (120..200_usize).step_by(7) {
        for away in [-15, -9, -3, 0, 4, 9, 15_isize] {
            let point = road[i.strict_add_signed(away * 2)].position;
            let found = track.place(point, places[i].spot());
            assert_eq!(found.way, way);
            let at = track.at(found.spot()).position;
            if away.abs() < 10 {
                assert!(at.distance(point) < 0.02 && found.offset.abs() < 0.02);
            } else {
                assert!((at.distance(road[i].position) - 10.0).abs() < 0.6);
            }
        }
    }
    // Behind the start of the fork and beyond its end, there is only the lap.
    for (near, beyond) in [(20.2, 17.0), (159.8, 163.0)] {
        let place = track.place(track.at(beyond).position, on(way, near));
        assert_eq!(place.way, Way::Lap);
        assert!((place.distance - beyond).abs() < 0.1);
    }
    // Just inside, it is still the fork.
    for within in [22.0, 158.0] {
        let point = track.at(on(way, within)).position;
        let place = track.place(point, on(way, within));
        assert!(place.way == way && (place.distance - within).abs() < 0.1);
    }
}

/// Turns from one angle to another around a centre, in parts of a whole turn.
fn arc([x, z]: [f32; 2], radius: f32, from: f32, to: f32) -> Vec<[f32; 3]> {
    let steps = ((to - from) * 12.0).round() as usize;
    (0..=steps)
        .map(|i| {
            let angle = (from + (to - from) * i as f32 / steps as f32) * TAU;
            [x + radius * angle.cos(), 0.0, z + radius * angle.sin()]
        })
        .collect()
}

/// Leaves the first straight, turns back in 16 m and joins it again.
fn hairpin() -> Vec<[f32; 3]> {
    let mut points = vec![[60.0, 0.0, 50.0], [78.0, 0.0, 62.0], [88.0, 0.0, 62.6]];
    points.extend(arc([95.0, 70.0], 7.4, -0.25, 0.25));
    points.extend([
        [88.0, 0.0, 77.4],
        [78.0, 0.0, 78.0],
        [66.0, 0.0, 95.0],
        [62.0, 0.0, 130.0],
    ]);
    points
}

/// Goes all around and crosses itself.
fn knot() -> Vec<[f32; 3]> {
    let mut points = vec![[58.0, 0.0, 58.0], [70.0, 0.0, 72.0]];
    points.extend(arc([85.0, 90.0], 14.0, -0.25, 0.75));
    points.extend(arc([103.0, 92.0], 16.0, -0.17, 0.25));
    points.extend([[80.0, 0.0, 118.0], [64.0, 0.0, 145.0]]);
    points
}

#[test]
fn a_track_may_have_several_forks() {
    let other = [[-66.0, 0.0, 130.0], [-66.0, 0.0, 80.0]];
    let bypass = fork(20.0, 160.0, &BYPASS, "");
    let forks = bypass + &fork(340.0, 500.0, &other, "");
    let track = Track::curved(&stadium(&forks)).unwrap();
    assert_eq!(track.forks().count(), 2);
    let openings: Vec<_> = track.openings().collect();
    for ((way, [leaves, joins]), (fork, start, end)) in
        openings.iter().zip([(0, 20.0, 160.0), (1, 340.0, 500.0)])
    {
        assert_eq!(*way, Way::Fork(fork));
        assert!((leaves.start() - start).abs() < 1.0 && (joins.end() - end).abs() < 1.0);
        assert!(leaves.end() > leaves.start() && joins.start() > leaves.end());
    }
    assert_eq!(openings.len(), 2);
    assert!(track.at(on(Way::Fork(0), 90.0)).position.x > 60.0);
    assert!(track.at(on(Way::Fork(1), 420.0)).position.x < -60.0);
}

#[test]
fn only_a_fork_that_says_so_is_hidden() {
    let hidden = |rest: &str| {
        let track = Track::curved(&stadium(&fork(20.0, 160.0, &BYPASS, rest)));
        track.map(|track| [Way::Lap, Way::Fork(0), Way::Fork(1)].map(|way| track.is_hidden(way)))
    };
    assert_eq!(hidden(""), Ok([false; 3]));
    assert_eq!(hidden("visibility = \"shown\"\n"), Ok([false; 3]));
    let rest = "visibility = \"hidden\"\n";
    assert_eq!(hidden(rest), Ok([false, true, false]));
    assert!(matches!(
        hidden("visibility = \"secret\"\n"),
        Err(TrackError::Syntax(_))
    ));
}

#[test]
fn both_ends_of_a_fork_are_alike() {
    let odd = [[66.0, 3.0, 60.0], [70.0, 3.0, 90.0], [66.0, 3.0, 120.0]];
    for points in [&BYPASS[..], &odd] {
        let track = Track::curved(&stadium(&fork(20.0, 160.0, points, ""))).unwrap();
        let road = track.forks().next().unwrap();
        for (from, to) in road.iter().zip(road.iter().rev()) {
            let mirrored = to.position.with_z(180.0 - to.position.z);
            assert!(
                from.position.distance(mirrored) < 0.05,
                "both ends are alike"
            );
        }
    }
}

#[test]
fn what_is_on_a_fork_is_within_its_length() {
    let flat = BYPASS.map(|[x, _, z]| [x, 0.0, z]);
    let row = |distance: f32| {
        let rest = format!("item_rows = [{{ distance = {distance:?}, boxes = 1 }}]\n");
        Track::curved(&stadium(&fork(20.0, 160.0, &flat, &rest)))
    };
    let track = row(0.0).unwrap();
    let road = track.forks().next().unwrap();
    let length: f32 = road
        .windows(2)
        .map(|pair| pair[0].position.distance(pair[1].position))
        .sum();
    assert!(row(length - 0.2).is_ok());
    let beyond = length + 0.2;
    let reason = Box::new(TrackError::ItemRow(beyond));
    assert_eq!(row(beyond).err(), Some(TrackError::Fork(0, reason)));
}

#[test]
fn a_fork_rises_once_it_is_clear_of_the_ground_of_the_lap() {
    let track = Track::curved(&stadium(&fork(20.0, 160.0, &BYPASS, ""))).unwrap();
    let road = track.forks().next().unwrap();
    for from_end in [road.to_vec(), road.iter().rev().copied().collect()] {
        let risen = from_end.iter().find(|s| s.position.y > 1e-3).unwrap();
        // Half of each road and the verge between them.
        let beside = risen.position.x - 40.0;
        assert!((12.0..12.8).contains(&beside), "{beside}");
    }
}

#[test]
fn a_fork_may_leave_close_to_the_line_or_turn_back() {
    for (radius, leaves, joins, points) in [
        (40.0, 2.0, 160.0, &BYPASS[..]),
        (12.0, 60.0, 185.0, &[[38.0, 0.0, 100.0], [38.0, 0.0, 150.0]]),
        (40.0, 20.0, 190.0, &hairpin()),
    ] {
        let track = Track::curved(&stadium_of(radius, &fork(leaves, joins, points, "")));
        assert!(track.is_ok(), "{leaves}: {:?}", track.err());
    }
}

#[test]
fn a_fork_lies_on_a_banked_lap_where_they_meet() {
    let banked = |points: &str| points.replace("bank = 0", "bank = 15");
    let source = banked(&stadium("")) + &fork(20.0, 160.0, &BYPASS, "");
    let track = Track::curved(&source).unwrap();
    let road = track.forks().next().unwrap();
    let mut near = Spot::from(20.0);
    let mut shared = 0;
    for i in (0..60).chain(road.len() - 60..road.len()) {
        if i == road.len() - 60 {
            near = 130.0.into();
        }
        for side in [-1.0, 0.0, 1.0] {
            let point = road[i].across(side * road[i].half_width);
            let on_lap = Track::curved(&banked(&stadium("")))
                .unwrap()
                .place(point, near);
            let ground = track.at(on_lap.distance).half_width + VERGE;
            if on_lap.offset.abs() < ground {
                shared += 1;
                assert!(on_lap.height.abs() < 0.04, "{on_lap:?} at sample {i}");
            }
            near = on_lap.distance.into();
        }
    }
    assert!(shared > 100, "{shared}");
    let steepest = 15_f32.to_radians().sin();
    for pair in road.windows(2) {
        let [from, to] = [pair[0], pair[1]].map(|s| -s.right.y);
        assert!((-1e-3..steepest + 1e-3).contains(&from), "{from}");
        assert!((to - from).abs() < 0.05, "{from} then {to}");
    }
}

#[test]
fn refuses_each_invalid_fork() {
    use TrackError as E;
    let wrong = |forks: &str| match refused(&stadium(forks)) {
        E::Fork(index, reason) => (index, *reason),
        other => panic!("{other:?}"),
    };
    let first = |leaves, joins, points: &[_], rest: &str| {
        let (index, reason) = wrong(&fork(leaves, joins, points, rest));
        assert_eq!(index, 0);
        reason
    };
    for (leaves, joins) in [(0.0, 100.0), (100.0, 100.0), (160.0, 20.0), (20.0, 700.0)] {
        assert_eq!(first(leaves, joins, &BYPASS, ""), E::ForkEnds);
    }
    assert_eq!(first(20.0, 160.0, &[], ""), E::PointCount(0));
    assert_eq!(first(20.0, 160.0, &[BYPASS[0]; 65], ""), E::PointCount(65));
    let start = [40.0, 0.0, 20.5];
    assert_eq!(first(20.0, 160.0, &[start], ""), E::PointsTooClose(0));
    let end = [40.0, 0.0, 159.5];
    assert_eq!(
        first(20.0, 160.0, &[BYPASS[0], end], ""),
        E::PointsTooClose(2)
    );
    let beside = [[50.0, 0.0, 70.0], [50.0, 0.0, 110.0]];
    assert_eq!(first(20.0, 160.0, &beside, ""), E::ForkStays);
    let hairpin = [[66.0, 0.0, 70.0], [66.0, 0.0, 80.0], [66.0, 0.0, 70.0]];
    assert!(matches!(
        first(20.0, 160.0, &hairpin, ""),
        E::TurnTooTight(_)
    ));
    let steep = [[66.0, 40.0, 70.0], [66.0, 40.0, 110.0]];
    assert!(matches!(first(20.0, 160.0, &steep, ""), E::TooSteep(_)));
    let across = [[-10.0, 0.0, 60.0], [-41.0, 0.0, 95.0], [-10.0, 0.0, 130.0]];
    assert!(matches!(
        first(20.0, 170.0, &across, ""),
        E::TouchesItself(..)
    ));
    let returning = [[66.0, 0.0, 50.0], [50.0, 0.0, 95.0], [66.0, 0.0, 140.0]];
    assert!(matches!(
        first(20.0, 175.0, &returning, ""),
        E::TouchesItself(fork, lap) if (fork - lap).abs() < 20.0
    ));
    let knotted = first(20.0, 198.0, &knot(), "");
    assert!(
        matches!(knotted, E::TouchesItself(from, to) if to > from + 5.0),
        "{knotted:?}"
    );
    // Between two straights, before it is high enough to pass over them.
    let between = [[0.0, 1.0, 60.0], [0.0, 7.0, 90.0], [0.0, 1.0, 120.0]];
    let low = stadium_of(12.0, &fork(20.0, 170.0, &between, ""));
    let E::Fork(0, reason) = refused(&low) else {
        panic!("the other straight is too close");
    };
    assert!(
        matches!(*reason, E::TouchesItself(fork, lap) if lap - fork > 100.0),
        "{reason:?}"
    );
    let row = "item_rows = [{ distance = 400, boxes = 2 }]\n";
    assert_eq!(first(20.0, 160.0, &BYPASS, row), E::ItemRow(400.0));
    let pad = "boost_pads = [{ distance = 70, offset = 3.5 }]\n";
    assert_eq!(first(20.0, 160.0, &BYPASS, pad), E::BoostPad(70.0));
    let far = [
        [900.0, 0.0, 60.0],
        [900.0, 0.0, 900.0],
        [-900.0, 0.0, 900.0],
        [900.0, 0.0, 950.0],
    ];
    assert!(matches!(first(20.0, 160.0, &far, ""), E::Length(l) if l > 3000.0));

    let bypass = fork(20.0, 160.0, &BYPASS, "");
    let second = wrong(&format!("{bypass}{}", fork(25.0, 155.0, &BYPASS, "")));
    assert!(matches!(second, (1, E::TouchesItself(..))));
    assert_eq!(refused(&stadium(&bypass.repeat(9))), E::ForkCount(9));

    let inside = [[14.0, 0.0, 70.0], [14.0, 0.0, 110.0]];
    let both = format!("{bypass}{}", fork(20.0, 160.0, &inside, ""));
    assert!(
        matches!(wrong(&both), (1, E::TouchesItself(..))),
        "one start for two forks"
    );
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
        let track = Track::curved(&source);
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

fn built(rest: &str) -> Result<Track, TrackError> {
    Track::curved(&format!("{}{rest}", ring(50.0, "")))
}

#[test]
fn a_tunnel_covers_a_part_of_the_lap() {
    let track = built("[[tunnels]]\nfrom = 20\nto = 60\n").unwrap();
    let tunnel = track.tunnels()[0];
    assert_eq!((tunnel.from, tunnel.to), (20.0, 60.0));
    for (from, to) in [
        ("60", "20"),
        ("20", "20"),
        ("-1", "20"),
        ("20", "400"),
        ("nan", "20"),
    ] {
        let wrong = built(&format!("[[tunnels]]\nfrom = {from}\nto = {to}\n"));
        assert!(
            matches!(wrong, Err(TrackError::Tunnel(_))),
            "{from} to {to}"
        );
    }
}

#[test]
fn a_wall_stands_beside_the_road_and_has_a_size() {
    let wall = |offset: &str, thickness: &str, height: &str| {
        built(&format!(
            "[[walls]]\nfrom = 20\nto = 60\noffset = {offset}\nthickness = {thickness}\nheight = {height}\n"
        ))
    };
    // The road and its verge end 7 m from the centre.
    for offset in ["4", "-4"] {
        assert_eq!(wall(offset, "3", "8").unwrap().walls().len(), 1);
    }
    for (offset, thickness, height) in [
        ("0", "3", "8"),
        ("3", "3", "8"),
        ("-3", "3", "8"),
        ("7", "9.5", "8"),
        ("4", "0", "8"),
        ("4", "3", "0"),
        ("4", "3", "31"),
        ("inf", "3", "8"),
        ("nan", "3", "8"),
        ("51", "3", "8"),
    ] {
        let wrong = wall(offset, thickness, height);
        assert!(
            matches!(wrong, Err(TrackError::Wall(_))),
            "{offset} {thickness} {height}"
        );
    }
}

#[test]
fn nothing_is_built_where_a_fork_leaves() {
    let bypass = fork(20.0, 160.0, &BYPASS, "");
    let tunnel = |from: f32, to: f32| {
        let tunnel = format!("[[tunnels]]\nfrom = {from:?}\nto = {to:?}\n");
        Track::curved(&stadium(&(bypass.clone() + &tunnel)))
    };
    assert_eq!(tunnel(22.0, 40.0).unwrap_err(), TrackError::Tunnel(22.0));
    assert!(tunnel(80.0, 100.0).is_ok());
    let wall = "[[walls]]\nfrom = 80\nto = 100\noffset = -21\nthickness = 3\nheight = 8\n";
    let wall = Track::curved(&stadium(&(bypass + wall)));
    assert_eq!(wall.unwrap_err(), TrackError::Wall(80.0));
}

#[test]
fn a_tunnel_keeps_clear_of_the_road_on_either_side() {
    // The fork runs beside the lap, `apart` metres closer to the centre or further from it.
    let beside = |apart: f32| {
        let points: String = (3..=7)
            .map(|i| {
                let (sin, cos) = (i as f32 * 0.3).sin_cos();
                let radius = 100.0 - apart;
                let (x, z) = (radius * cos, radius * sin);
                format!("{{ at = [{x:.3}, 0, {z:.3}], width = 10 }}, ")
            })
            .collect();
        let lap = file(&circle(100.0, 24), 10.0, 0.0, "");
        Track::curved(&format!(
            "{lap}[[tunnels]]\nfrom = 130\nto = 170\n[[forks]]\nleaves = 40\njoins = 260\npoints = [{points}]\n"
        ))
    };
    // The sides end 8 m from the centre of the lap, and the ground of the fork starts 7 m from its own.
    for side in [-1.0, 1.0] {
        assert_eq!(beside(side * 16.0).unwrap().tunnels().len(), 1, "{side}");
        assert_eq!(
            beside(side * 14.6).unwrap_err(),
            TrackError::Tunnel(130.0),
            "{side}"
        );
    }
}

#[test]
fn further_goes_round_a_lap_both_ways() {
    let track = Track::parse(include_str!("../../../tracks/house.toml")).unwrap();
    let from = |distance: f32, metres| track.further(distance.into(), metres).distance;
    assert_eq!(from(30.0, 45.0), 75.0);
    assert_eq!(from(30.0, -2.5), 27.5);
    assert!((from(track.length() - 5.0, 45.0) - 40.0).abs() < 0.01);
    let fork = Spot {
        distance: 30.0,
        way: Way::Fork(0),
    };
    let there = Spot {
        distance: 75.0,
        ..fork
    };
    assert_eq!(track.further(fork, 45.0), there);
}
