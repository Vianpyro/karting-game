#![allow(clippy::expect_used)]

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;
use proptest::prelude::*;
use track::{Spot, Track, TrackError, VERGE, Way};

const START: &str = "cell = [0, 0], facing = \"north\"";
const STRAIGHT: &str = r#"{ shape = "straight" }"#;

fn turn(to: &str, size: u8, rest: &str) -> String {
    format!("{{ shape = {{ turn = {{ to = \"{to}\", size = {size} }} }}{rest} }}")
}

fn straight(rest: &str) -> String {
    format!("{{ shape = \"straight\"{rest} }}")
}

fn file(from: &str, pieces: &[String], forks: &str) -> String {
    let pieces = pieces.join(",\n");
    format!("theme = \"test\"\n[lap]\nfrom = {{ {from} }}\npieces = [\n{pieces}\n]\n{forks}")
}

/// Two straights of `sides` between two half circles to the right, 60 m apart.
fn stadium(sides: [&[String]; 2]) -> Vec<String> {
    let bend = || [turn("right", 2, ""), turn("right", 2, "")];
    let [there, back] = sides;
    [there, &bend(), back, &bend()].concat()
}

fn plain(cells: usize) -> Vec<String> {
    vec![STRAIGHT.to_owned(); cells]
}

fn lap(pieces: &[String]) -> Result<Track, TrackError> {
    Track::parse(&file(START, pieces, ""))
}

/// A bare stadium whose first straight has these cells.
fn along(cells: &[String]) -> Result<Track, TrackError> {
    lap(&stadium([cells, &plain(cells.len())]))
}

fn fork(from: &str, rest: &str, pieces: &[String]) -> String {
    let pieces = pieces.join(", ");
    format!("[[forks]]\nfrom = {{ {from} }}\n{rest}pieces = [{pieces}]\n")
}

/// Cuts the first bend of a wide stadium.
fn cut(pieces: &str) -> Result<Track, TrackError> {
    let lap = [
        plain(4),
        vec![turn("right", 4, ""), turn("right", 4, "")],
        plain(4),
        vec![turn("right", 4, ""), turn("right", 4, "")],
    ];
    Track::parse(&file(START, &lap.concat(), pieces))
}

const MOUTH: &str = "cell = [0, -4], facing = \"north\"";

fn shorter(middle: &[String]) -> Vec<String> {
    let bend = || vec![turn("right", 2, "")];
    [bend(), middle.to_vec(), bend()].concat()
}

#[test]
fn pieces_follow_each_other_from_the_first_cell() {
    let track = along(&plain(3)).unwrap();
    let round = 4.0 * 30.0 * FRAC_PI_2;
    assert!((track.length() - 120.0 - round).abs() < 0.2);
    assert_eq!(track.theme(), "test");
    let start = track.at(0.0);
    assert!(start.position.distance(Vec3::new(0.0, 0.0, 10.0)) < 1e-3);
    assert!(start.forward.distance(Vec3::NEG_Z) < 1e-2);
    // Half way around the first bend.
    let top = track.at(60.0 + 30.0 * FRAC_PI_2);
    assert!(top.position.distance(Vec3::new(30.0, 0.0, -80.0)) < 0.1);
    assert!(top.forward.distance(Vec3::X) < 1e-2);
}

#[test]
fn a_road_may_start_in_any_direction() {
    for (facing, forward) in [
        ("north", Vec3::NEG_Z),
        ("east", Vec3::X),
        ("south", Vec3::Z),
        ("west", Vec3::NEG_X),
    ] {
        let from = format!("cell = [3, -2], level = 2, facing = \"{facing}\"");
        let source = file(&from, &stadium([&plain(3), &plain(3)]), "");
        let start = Track::parse(&source).unwrap().at(0.0);
        let centre = Vec3::new(60.0, 4.0, -40.0);
        assert!(start.position.distance(centre - forward * 10.0) < 1e-3);
        assert!(start.forward.distance(forward) < 1e-2, "{facing}");
    }
}

#[test]
fn turns_to_the_left_go_to_the_left() {
    let bends = || vec![turn("left", 2, ""), turn("left", 2, "")];
    let track = lap(&[plain(3), bends(), plain(3), bends()].concat()).unwrap();
    let top = track.at(60.0 + 30.0 * FRAC_PI_2);
    assert!(top.position.distance(Vec3::new(-30.0, 0.0, -80.0)) < 0.1);
}

#[test]
fn a_shift_goes_one_cell_aside_without_an_angle() {
    let shift = |to: &str| format!("{{ shape = {{ shift = {{ to = \"{to}\" }} }} }}");
    let there = [vec![shift("left"), shift("right")], plain(1)].concat();
    let track = lap(&stadium([&there, &plain(7)])).unwrap();
    let ends = 60.0;
    let furthest = track.samples().iter().map(|s| s.position.x);
    assert!((furthest.fold(0.0, f32::min) + 20.0).abs() < 0.05);
    let aside = track.samples().iter().find(|s| s.position.z < 10.0 - ends);
    let aside = aside.unwrap();
    assert!((aside.position.x + 20.0).abs() < 0.1, "{aside:?}");
    assert!(aside.forward.distance(Vec3::NEG_Z) < 0.03);
    for pair in track.samples().windows(2) {
        assert!(pair[0].forward.dot(pair[1].forward) > 0.999);
    }
}

#[test]
fn a_climb_goes_on_from_one_piece_to_the_next() {
    let rises = [0, 1, 3, 2, 0, -1, -4, -1, 0];
    let cells = rises.map(|rise| straight(&format!(", rise = {rise}")));
    let track = along(&cells).unwrap();
    // Seen from above, since a slope is longer than its cells.
    let over = |cells: f32| {
        let z = 10.0 - 20.0 * cells;
        let after = track.samples().iter().position(|s| s.position.z <= z);
        let after = after.unwrap().max(1);
        let [from, to] = [after - 1, after].map(|i| track.samples()[i]);
        let share = (from.position.z - z) / (from.position.z - to.position.z);
        (
            from.position.lerp(to.position, share),
            from.forward.lerp(to.forward, share),
        )
    };
    let height = |cells: f32| over(cells).0.y;
    let mut level = 0;
    for (i, rise) in rises.iter().enumerate() {
        assert!((height(i as f32) - 2.0 * level as f32).abs() < 0.05, "{i}");
        level += rise;
    }
    for step in 0..399 {
        let up = height((step + 1) as f32 / 100.0) - height(step as f32 / 100.0);
        assert!(up > -1e-3, "down at step {step}");
    }
    // It keeps climbing between two pieces that climb, and is level at the top and at the bottom.
    let slope = |cells: f32| over(cells).1.y;
    assert!(slope(2.0) > 0.12 && slope(3.0) > 0.2);
    for level in [1.0, 4.0, 5.0, 8.0] {
        assert!(slope(level).abs() < 0.02, "{level}");
    }
}

#[test]
fn a_turn_leans_to_its_inner_side() {
    for (lean, degrees) in [
        ("flat", 0.0_f32),
        ("slight", 8.0),
        ("strong", 20.0),
        ("steep", 32.0),
    ] {
        for (to, side) in [("left", 1.0), ("right", -1.0)] {
            let bend = format!(
                "{{ shape = {{ turn = {{ to = \"{to}\", size = 3, lean = \"{lean}\" }} }} }}"
            );
            let track = lap(&vec![bend; 4]).unwrap();
            let lowered = track.at(50.0 * FRAC_PI_2 / 2.0).right.y;
            let expected = side * degrees.to_radians().sin();
            assert!((lowered - expected).abs() < 1e-3, "{to} {lean}");
        }
    }
}

#[test]
fn a_shift_leans_one_way_then_the_other() {
    let shift = r#"{ shape = { shift = { to = "right", lean = "slight" } } }"#.to_owned();
    let other = r#"{ shape = { shift = { to = "left", lean = "slight" } } }"#.to_owned();
    let track = lap(&stadium([&[shift, other], &plain(6)])).unwrap();
    let leaning = |metres: f32| track.at(metres).right.y;
    let full = 8_f32.to_radians().sin();
    assert!((leaning(16.0) + full).abs() < 2e-3, "{}", leaning(16.0));
    assert!(leaning(32.2).abs() < 0.01);
    assert!((leaning(48.3) - full).abs() < 2e-3);
}

#[test]
fn a_width_eases_into_the_next_one() {
    let cells = ["narrow", "narrow", "wide", "wide"];
    let cells = cells.map(|width| straight(&format!(", width = \"{width}\"")));
    let track = along(&cells).unwrap();
    let half = |cells: f32| track.at(cells * 20.0).half_width;
    assert!((half(1.5) - 5.0).abs() < 0.01 && (half(2.5) - 8.0).abs() < 0.01);
    assert!((half(2.0) - 6.5).abs() < 0.05);
    assert!((track.at(120.0).half_width - 6.5).abs() < 0.05, "in a bend");
}

#[test]
fn what_lies_on_a_piece_is_in_its_middle() {
    let on = |what: &str| straight(&format!(", on = {{ {what} }}"));
    let cells = [
        STRAIGHT.to_owned(),
        on("boxes = 3"),
        on("boost = \"left\""),
        on("boost = \"middle\""),
        on("boost = \"right\""),
    ];
    let track = along(&cells).unwrap();
    assert_eq!(track.item_boxes().len(), 3);
    for at in track.item_boxes() {
        assert!((at.z + 20.0).abs() < 0.05, "{at}");
    }
    let pads: Vec<_> = track.boost_pads().iter().map(|pad| pad.position).collect();
    for (pad, (x, z)) in pads
        .iter()
        .zip([(-1.95, -40.0), (0.0, -60.0), (1.95, -80.0)])
    {
        assert!(pad.distance(Vec3::new(x, 0.0, z)) < 0.1, "{pad}");
    }
    assert_eq!(pads.len(), 3);
    let none = along(&[on("boxes = 0"), STRAIGHT.to_owned(), STRAIGHT.to_owned()]);
    assert!(matches!(none, Err(TrackError::ItemRow(at)) if (at - 10.0).abs() < 0.1));
}

#[test]
fn what_stands_beside_neighbours_has_no_gap() {
    let covered = straight(r#", cover = "tunnel""#);
    let walled = straight(r#", left = "wall", right = "wall""#);
    let plain = STRAIGHT.to_owned();
    let cells = [
        covered.clone(),
        covered.clone(),
        plain,
        covered,
        walled.clone(),
        walled,
    ];
    let track = along(&cells).unwrap();
    let is_close = |a: f32, b: f32| (a - b).abs() < 0.1;
    let tunnels: Vec<_> = track.tunnels().iter().map(|t| [t.from, t.to]).collect();
    assert_eq!(tunnels.len(), 2);
    for (tunnel, expected) in tunnels.iter().zip([[0.0, 40.0], [60.0, 80.0]]) {
        assert!((0..2).all(|i| is_close(tunnel[i], expected[i])));
    }
    let [left, right] = track.walls() else {
        panic!("{:?}", track.walls());
    };
    assert_eq!((left.offset, right.offset), (-10.0, 10.0));
    for wall in [left, right] {
        assert!(is_close(wall.from, 80.0) && is_close(wall.to, 120.0));
        assert_eq!(wall.way, Way::Lap);
        assert!(wall.offset.abs() - wall.thickness / 2.0 >= 6.5 + VERGE);
    }
}

#[test]
fn a_fork_leaves_and_joins_between_two_pieces() {
    let walled = straight(r#", left = "wall""#);
    let pad = straight(r#", on = { boost = "middle" }"#);
    let middle = [STRAIGHT.to_owned(), pad, walled, STRAIGHT.to_owned()];
    let forks = fork(MOUTH, "", &shorter(&middle));
    let track = cut(&forks).unwrap();
    let way = Way::Fork(0);
    assert_eq!(track.openings().count(), 1);
    let (found, [leaves, joins]) = track.openings().next().unwrap();
    assert_eq!(found, way);
    assert!((leaves.start() - 80.0).abs() < 0.1);
    assert!((joins.end() - 80.0 - 140.0 * FRAC_PI_2).abs() < 0.2);

    let wall = track.walls()[0];
    assert_eq!((wall.way, track.walls().len()), (way, 1));
    let on_fork = track.at(Spot {
        distance: f32::midpoint(wall.from, wall.to),
        way,
    });
    assert!(on_fork.position.distance(Vec3::new(80.0, 0.0, -100.0)) < 1.0);
    let pad = track.boost_pads()[0].position;
    assert!(pad.distance(Vec3::new(60.0, 0.0, -100.0)) < 0.2, "{pad}");
    assert!(!track.is_hidden(way));

    let hidden = fork(MOUTH, "visibility = \"hidden\"\n", &shorter(&middle));
    assert!(cut(&hidden).unwrap().is_hidden(way));
}

#[test]
fn roads_may_be_in_cells_side_by_side() {
    let hairpin = || vec![turn("right", 1, ""), turn("right", 1, "")];
    let narrow = lap(&[plain(8), hairpin(), plain(8), hairpin()].concat());
    assert!(narrow.is_ok(), "{narrow:?}");
    let wide = vec![straight(r#", width = "wide""#); 8];
    let wide = lap(&[wide.clone(), hairpin(), wide, hairpin()].concat());
    assert!(wide.is_ok(), "{wide:?}");
}

#[test]
fn refuses_each_invalid_lap() {
    use TrackError as E;
    let refused = |pieces: &[String]| lap(pieces).expect_err("this lap is invalid");
    assert_eq!(refused(&[]), E::PieceCount(0));
    assert_eq!(refused(&plain(257)), E::PieceCount(257));
    assert_eq!(refused(&plain(3)), E::Open);
    assert_eq!(refused(&vec![turn("right", 0, ""); 4]), E::TurnSize(0));
    let too_large = [turn("right", 4, ""), turn("right", 5, "")];
    assert_eq!(refused(&too_large), E::TurnSize(1));
    let tiny = vec![turn("right", 1, ""); 4];
    assert!(matches!(refused(&tiny), E::Length(length) if length < 100.0));
    assert_eq!(refused(&plain(60)), E::OutOfBounds(50));
    let down = |rise: i32| straight(&format!(", rise = {rise}"));
    assert_eq!(refused(&[down(-1)]), E::OutOfBounds(0));
    assert_eq!(refused(&[down(40), down(1)]), E::OutOfBounds(1));
    let climbs = [down(1), down(1), down(1)];
    assert_eq!(refused(&stadium([&climbs, &plain(3)])), E::Open);
    let steep = [down(5), down(-5)];
    assert!(matches!(
        refused(&stadium([&steep, &plain(2)])),
        E::TooSteep(_)
    ));
    let eight = [
        vec![turn("right", 2, ""); 3],
        plain(3),
        vec![turn("left", 2, ""); 3],
        plain(3),
    ];
    assert!(matches!(refused(&eight.concat()), E::TouchesItself(..)));
}

#[test]
fn refuses_what_it_does_not_know() {
    for piece in [
        r#"{ shape = "loop" }"#,
        r#"{ shape = "straight", lean = "steep" }"#,
        r#"{ shape = { straight = { lean = "steep" } } }"#,
        r#"{ shape = { turn = { to = "up", size = 2 } } }"#,
        r#"{ shape = "straight", on = { boxes = 300 } }"#,
        r#"{ shape = "straight", left = "rail" }"#,
        r"{ rise = 1 }",
    ] {
        let wrong = lap(&[piece.to_owned()]);
        assert!(matches!(wrong, Err(TrackError::Syntax(_))), "{piece}");
    }
    let points = "theme = \"test\"\npoints = [{ at = [0, 0, 0], width = 10 }]\n";
    assert!(matches!(Track::parse(points), Err(TrackError::Syntax(_))));
}

#[test]
fn refuses_each_invalid_fork() {
    use TrackError as E;
    let reason = |fork: &str| match cut(fork) {
        Err(E::Fork(0, reason)) => *reason,
        other => panic!("{other:?}"),
    };
    let middle = shorter(&plain(4));
    // Beside the lap, above it, the wrong way round, and one that never comes back.
    for from in [
        "cell = [1, -4], facing = \"north\"",
        "cell = [0, -4], level = 1, facing = \"north\"",
        "cell = [0, -3], facing = \"south\"",
    ] {
        assert_eq!(reason(&fork(from, "", &middle)), E::ForkEnds, "{from}");
    }
    assert_eq!(reason(&fork(MOUTH, "", &middle[..3])), E::ForkEnds);
    assert_eq!(reason(&fork(MOUTH, "", &[])), E::ForkEnds);
    assert_eq!(reason(&fork(START, "", &plain(4))), E::ForkEnds, "the line");
    let along_the_lap = "cell = [0, -1], facing = \"north\"";
    assert_eq!(reason(&fork(along_the_lap, "", &plain(2))), E::ForkStays);
    let wrong_size = [turn("right", 9, "")];
    assert_eq!(reason(&fork(MOUTH, "", &wrong_size)), E::TurnSize(0));
    let many = fork(MOUTH, "", &middle).repeat(9);
    assert_eq!(cut(&many).err(), Some(E::ForkCount(9)));
    let on = straight(", on = { boxes = 9 }");
    let row = shorter(&[plain(3), vec![on]].concat());
    assert!(matches!(reason(&fork(MOUTH, "", &row)), E::ItemRow(_)));
}

/// Pieces that come back to where they started when they are laid four times.
fn quarters() -> impl Strategy<Value = Vec<String>> {
    let widths = prop::sample::select(vec!["narrow", "normal", "wide"]);
    let leans = prop::sample::select(vec!["flat", "slight", "strong", "steep"]);
    let sides = prop::sample::select(vec!["left", "right"]);
    let straight = || Just("\"straight\"".to_owned());
    let shift = (sides, leans.clone())
        .prop_map(|(to, lean)| format!("{{ shift = {{ to = \"{to}\", lean = \"{lean}\" }} }}"));
    let shape = prop_oneof![straight(), straight(), shift];
    let piece = (shape, widths.clone());
    let turn = (1_u8..=4, leans, widths);
    (prop::collection::vec(piece, 2..6), turn, -4_i8..=4).prop_map(
        |(pieces, (size, lean, width), rise)| {
            let climbs = |i: usize| match i {
                0 => rise.abs(),
                1 => -rise.abs(),
                _ => 0,
            };
            let mut quarter: Vec<_> = pieces
                .iter()
                .enumerate()
                .map(|(i, (shape, width))| {
                    format!(
                        "{{ shape = {shape}, width = \"{width}\", rise = {} }}",
                        climbs(i)
                    )
                })
                .collect();
            quarter.push(format!(
                "{{ shape = {{ turn = {{ to = \"right\", size = {size}, lean = \"{lean}\" }} }}, width = \"{width}\" }}"
            ));
            quarter
        },
    )
}

proptest! {
    #[test]
    fn accepted_laps_keep_their_promises(quarter in quarters(), at in 0.0_f32..1.0, across in -1.0_f32..1.0) {
        let track = lap(&vec![quarter; 4].concat());
        prop_assert!(!matches!(track, Err(TrackError::Open | TrackError::Syntax(_))), "{track:?}");
        prop_assume!(track.is_ok());
        let track = track.unwrap();
        let step = track.length() / track.samples().len() as f32;
        for pair in track.samples().windows(2) {
            let gap = pair[0].position.distance(pair[1].position);
            prop_assert!((gap - step).abs() < 0.02, "{gap}");
            prop_assert!(pair[0].forward.dot(pair[1].forward) > 0.99);
            prop_assert!(pair[0].up().dot(pair[1].up()) > 0.99);
            prop_assert!((pair[0].half_width - pair[1].half_width).abs() < 0.2);
        }
        let distance = at * track.length();
        let road = track.at(distance);
        let place = track.place(road.across(across * road.half_width), distance + 3.0);
        prop_assert!((place.offset - across * road.half_width).abs() < 0.3, "{place:?}");
        prop_assert!(place.height.abs() < 0.3, "{place:?}");
    }
}
