#![allow(clippy::expect_used)]

use std::f32::consts::FRAC_PI_2;

use glam::Vec3;
use proptest::prelude::*;
use track::{Casing, Masonry, Spot, Track, TrackError, VERGE, Way};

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
    assert_eq!((left.offset, right.offset), (-3.5, 3.5));
    for wall in [left, right] {
        assert!(is_close(wall.from, 80.0) && is_close(wall.to, 120.0));
        assert_eq!(wall.way, Way::Lap);
        let middle = wall
            .beside(&track.at(100.0))
            .distance(track.at(100.0).position);
        assert!(is_close(middle, 6.5 + VERGE + 1.5));
    }
}

#[test]
fn a_tunnel_is_made_from_what_the_file_says() {
    for (cover, casing) in [
        ("tunnel", Casing::Carton),
        ("shoebox", Casing::ShoeBox),
        ("cupboard", Casing::Cupboard),
    ] {
        let covered = straight(&format!(", cover = \"{cover}\""));
        let track = Track::parse(&file(START, &vec![covered; 9], "")).expect("a stage");
        let [tunnel] = track.tunnels() else {
            panic!("{:?}", track.tunnels());
        };
        assert_eq!(tunnel.casing, casing);
    }
}

#[test]
fn a_wall_looks_like_what_the_file_says() {
    let house = include_str!("../../../tracks/house.toml");
    for (side, made_of) in [
        ("wall", Masonry::Plaster),
        ("books", Masonry::Books),
        ("shelf", Masonry::Shelf),
    ] {
        let source = house
            .replace("left = \"books\"", &format!("left = \"{side}\""))
            .replace("left = \"shelf\"", &format!("left = \"{side}\""));
        let track = Track::parse(&source).unwrap();
        assert!(track.walls().iter().all(|wall| wall.made_of == made_of));
        assert!(!track.walls().is_empty());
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
    assert!(matches!(refused(&plain(6)), E::Length(length) if length > 119.0));
    assert!(lap(&plain(7)).is_ok());
    assert_eq!(refused(&vec![turn("right", 0, ""); 4]), E::TurnSize(0));
    let too_large = [turn("right", 4, ""), turn("right", 5, "")];
    assert_eq!(refused(&too_large), E::TurnSize(1));
    let tiny = vec![turn("right", 1, ""); 4];
    assert!(matches!(refused(&tiny), E::Length(length) if length < 100.0));
    assert_eq!(refused(&plain(60)), E::OutOfBounds(50));
    let down = |rise: i32| straight(&format!(", rise = {rise}"));
    assert_eq!(refused(&[down(-1)]), E::OutOfBounds(0));
    assert_eq!(refused(&[down(40), down(1)]), E::OutOfBounds(1));
    let climbs = [down(1), down(0), down(0)];
    let spiral = refused(&stadium([&climbs, &plain(3)]));
    assert!(matches!(spiral, E::TouchesItself(..)), "{spiral}");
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

fn jump(cells: u8, rest: &str) -> String {
    format!("{{ shape = {{ jump = {{ cells = {cells} }} }}{rest} }}")
}

/// Twelve cells, the jump being from 100 to 120 m.
fn with_jump() -> Track {
    along(&[plain(5), vec![jump(1, "")], plain(6)].concat()).expect("a valid lap")
}

#[test]
fn a_jump_has_no_road() {
    let track = with_jump();
    let has_ground = |distance: f32| track.has_ground(distance.into());
    for (distance, expected) in [
        (0.0, true),
        (99.0, true),
        (101.0, false),
        (119.0, false),
        (121.0, true),
        (101.0 + track.length(), false),
        (-5.0, true),
    ] {
        assert_eq!(has_ground(distance), expected, "{distance}");
    }
    let strips: Vec<_> = track.strips().collect();
    let [before, after] = strips[..] else {
        panic!("{strips:?}")
    };
    assert_eq!((before.first, before.way), (0, Way::Lap));
    let edge = before.samples[before.samples.len() - 1].position;
    assert!(edge.distance(track.at(100.0).position) < 0.3, "{edge}");
    assert_eq!(after.samples[0], track.samples()[after.first]);
    assert!(after.samples[0].position.distance(track.at(120.0).position) < 0.3);
    assert_eq!(after.first + after.samples.len(), track.samples().len());
}

#[test]
fn a_road_keeps_climbing_up_to_a_jump_and_comes_down_after_it() {
    let climb = |rise: i32| straight(&format!(", rise = {rise}"));
    let cells = [plain(4), vec![climb(2), jump(1, ""), climb(-2)], plain(5)].concat();
    let track = along(&cells).unwrap();
    let slope = |distance: f32| track.at(distance).forward.y;
    // Of 4 m over 20, and steeper at its end.
    assert!(slope(80.5).abs() < 0.03);
    assert!(slope(99.5) > 0.25, "{}", slope(99.5));
    let gap = track
        .samples()
        .iter()
        .filter(|s| s.position.x < 1.0 && (s.position.z + 100.0).abs() < 0.3);
    assert!(gap.clone().count() > 0);
    assert!(
        gap.into_iter()
            .all(|s| s.position.y > 4.5 && s.forward.y.abs() < 0.03)
    );
    let landing = track
        .samples()
        .iter()
        .find(|s| s.position.z < -110.6)
        .unwrap();
    assert!(landing.forward.y < -0.25, "{landing:?}");
    // Between two jumps, a piece is straight.
    let cells = [
        plain(5),
        vec![jump(1, ""), climb(1), jump(1, "")],
        vec![climb(-1)],
        plain(4),
    ]
    .concat();
    let track = along(&cells).unwrap();
    let island = track.strips().nth(1).unwrap();
    assert!(
        island
            .samples
            .iter()
            .all(|s| (s.forward.y - 0.1).abs() < 0.01)
    );
}

#[test]
fn a_ramp_in_two_pieces_ends_steeper_than_it_starts() {
    let climb = |rise: i32| straight(&format!(", rise = {rise}"));
    let cells = [plain(5), vec![climb(1), climb(3), jump(1, "")], plain(4)].concat();
    let track = lap(&cells).unwrap();
    // 0.1 then 0.3 on average, which meet at 0.15.
    let lip = track.at(139.6).forward;
    assert!((lip.y / -lip.z - 0.375).abs() < 0.01, "{lip}");
}

#[test]
fn a_kart_lands_after_a_jump_and_not_before() {
    let landing = |track: &Track, at: [f32; 5]| at.map(|at| track.is_landing(at.into()));
    let expected = [false, false, true, true, false];
    let track = with_jump();
    assert_eq!(
        landing(&track, [99.0, 119.0, 121.0, 199.0, 201.0]),
        expected
    );
    let next = track.length();
    let after = [99.0, 119.0, 121.0, 199.0, 201.0].map(|at| at + next);
    assert_eq!(landing(&track, after), expected);
    let stage = lap(&[plain(6), vec![jump(1, "")], plain(8)].concat()).unwrap();
    assert_eq!(landing(&stage, [1.0, 139.0, 141.0, 219.0, 221.0]), expected);
}

#[test]
fn a_jump_may_be_two_cells_long() {
    let track = lap(&[plain(6), vec![jump(2, "")], plain(4)].concat()).unwrap();
    let ground = [119.0, 121.0, 159.0, 161.0].map(|at: f32| track.has_ground(at.into()));
    assert_eq!(ground, [true, false, false, true]);
}

#[test]
fn a_kart_lost_at_a_jump_gets_its_run_up_back() {
    let track = with_jump();
    let back = |distance: f32| track.way_back(distance.into()).distance;
    for (lost, expected) in [
        (5.0, 5.0),
        (20.0, 20.0),
        (30.0, 20.0),
        (99.0, 20.0),
        (110.0, 20.0),
        (121.0, 20.0),
        (125.0, 125.0),
    ] {
        assert!((back(lost) - expected).abs() < 0.01, "{lost}");
        let is_back = (lost - expected).abs() > 0.01;
        assert_eq!(track.is_run_up(lost.into()), is_back, "{lost}");
        assert_eq!(track.is_run_up((lost + track.length()).into()), is_back);
    }
    // The run-up of the second one is cut by the first.
    let cells = [
        plain(5),
        vec![jump(1, "")],
        plain(1),
        vec![jump(1, "")],
        plain(4),
    ];
    let track = along(&cells.concat()).unwrap();
    assert!((track.way_back(150.0.into()).distance - 20.0).abs() < 0.01);
}

#[test]
fn a_fork_may_have_a_jump() {
    let middle = [plain(2), vec![jump(1, "")], plain(1)].concat();
    let track = cut(&fork(MOUTH, "", &shorter(&middle))).unwrap();
    let way = Way::Fork(0);
    let strips = track.strips().filter(|strip| strip.way == way);
    assert_eq!(strips.count(), 2);
    let gaps: Vec<_> = (60..400)
        .map(|distance| Spot {
            distance: distance as f32,
            way,
        })
        .filter(|spot| !track.has_ground(*spot))
        .collect();
    assert!(gaps.len() > 5);
    assert!(
        gaps.iter()
            .all(|spot| track.has_ground(spot.distance.into()))
    );
    let back = track.way_back(gaps[0]);
    assert_eq!(back.way, way);
    let gone = track.at(back).position.distance(track.at(gaps[0]).position);
    // Some of it is in the bend.
    assert!((60.0..80.0).contains(&gone), "{gone}");
}

#[test]
fn refuses_each_invalid_jump() {
    let refused = |cells: &[String]| along(cells).expect_err("this jump is invalid");
    for wrong in [jump(0, ""), jump(3, ""), jump(1, ", on = { boxes = 3 }")] {
        let cells = [plain(3), vec![wrong], plain(3)].concat();
        assert_eq!(refused(&cells), TrackError::Jump(3));
    }
    let soon = [plain(1), vec![jump(1, "")], plain(3)].concat();
    assert!(matches!(refused(&soon), TrackError::NoRunUp(at) if (at - 20.0).abs() < 0.1));
    let bends = || vec![turn("right", 2, ""); 2];
    let end = vec![STRAIGHT.to_owned(), STRAIGHT.to_owned(), jump(1, "")];
    let on_the_grid = [plain(3), bends(), plain(6), bends(), end].concat();
    assert!(matches!(lap(&on_the_grid), Err(TrackError::NoRunUp(_))));
    let twice = [plain(3), vec![jump(1, ""); 2], plain(3)].concat();
    assert_eq!(refused(&twice), TrackError::Jump(4));
    let bend = || vec![turn("right", 1, "")];
    let soon = [bend(), vec![jump(1, "")], plain(5), bend()].concat();
    let fork = cut(&fork(MOUTH, "", &soon));
    assert!(matches!(fork, Err(TrackError::Fork(0, e)) if matches!(*e, TrackError::NoRunUp(_))));
    let into_the_lap = [shorter(&plain(4)), vec![jump(1, "")]].concat();
    let fork = cut(&self::fork(MOUTH, "", &into_the_lap));
    assert!(
        matches!(&fork, Err(TrackError::Fork(0, e)) if matches!(**e, TrackError::NoRunUp(_))),
        "{fork:?}"
    );
}

/// 240 m straight ahead.
fn stage() -> Track {
    lap(&plain(12)).expect("a valid stage")
}

#[test]
fn a_lap_that_does_not_come_back_is_a_stage() {
    let track = stage();
    assert!((track.length() - 240.0).abs() < 0.01);
    assert_eq!((track.start(), track.closing()), (40.0, None));
    assert!((track.finish() - 160.0).abs() < 0.01);
    let ends = [0.0, track.length()].map(|distance| track.at(distance).position.z);
    assert!(
        (ends[0] - 10.0).abs() < 0.01 && (ends[1] + 230.0).abs() < 0.01,
        "{ends:?}"
    );
    let done = [40.0, 100.0, 160.0].map(|distance| track.done(distance).unwrap());
    for (done, expected) in done.into_iter().zip([0.0, 0.5, 1.0]) {
        assert!((done - expected).abs() < 1e-3);
    }
    let grid = track.grid();
    assert!((grid[0].position.z + 27.0).abs() < 0.1, "{:?}", grid[0]);
    assert!(grid.iter().all(|spot| spot.position.z < 8.0));
    assert_eq!(with_jump().done(50.0), None);
    let last = &track.samples()[track.samples().len() - 1];
    assert!(last.position.distance(Vec3::new(0.0, 0.0, -230.0)) < 0.01);
}

#[test]
fn nothing_goes_on_beyond_the_ends_of_a_stage() {
    let track = stage();
    let place = |z: f32, near: f32| track.place(Vec3::new(1.0, 0.5, z), near);
    let here = place(-90.0, 97.0);
    assert!((here.distance - 100.0).abs() < 0.01);
    assert!((here.offset - 1.0).abs() < 0.01 && (here.height - 0.5).abs() < 0.01);
    for (z, near) in [(-235.0, 239.0), (14.0, 1.0)] {
        let spot = place(z, near).spot();
        assert!((0.0..track.length()).contains(&spot.distance));
        assert!(!track.has_ground(spot), "{spot:?}");
    }
    for (distance, expected) in [(-1.0, false), (1.0, true), (239.0, true), (241.0, false)] {
        assert_eq!(track.has_ground(distance.into()), expected, "{distance}");
    }
    let back = [0.0, 50.0, 240.0].map(|at: f32| track.way_back(at.into()).distance);
    assert_eq!(back[..2], [10.0, 50.0]);
    assert!((back[2] - 230.0).abs() < 0.01);
}

#[test]
fn a_kart_near_an_end_of_a_stage_is_not_placed_at_the_other() {
    let bend = vec![turn("right", 2, "")];
    let track = lap(&[plain(4), bend, plain(4)].concat()).unwrap();
    let from_end = |metres: f32, inside: f32| {
        let distance = track.length() - metres;
        (track.at(distance).across(inside), distance)
    };
    for ((point, distance), inside) in [(from_end(5.0, 3.0), 3.0), (from_end(5.0, -3.0), -3.0)] {
        let place = track.place(point, distance);
        assert!((place.distance - distance).abs() < 0.01, "{place:?}");
        assert!((place.offset - inside).abs() < 0.01, "{place:?}");
    }
    let place = track.place(track.at(4.0).across(3.0), 0.0);
    assert!((place.distance - 4.0).abs() < 0.01, "{place:?}");
}

#[test]
fn a_stage_refuses_what_its_ends_do_not_leave_room_for() {
    let jumps = |before: usize, after: usize| {
        lap(&[plain(before), vec![jump(1, "")], plain(after)].concat())
    };
    assert!(jumps(6, 4).is_ok());
    assert!(matches!(jumps(5, 6), Err(TrackError::NoRunUp(_))));
    assert!(matches!(jumps(6, 3), Err(TrackError::NoRunUp(_))));
    let turns = [plain(2), vec![turn("right", 4, ""); 2], plain(5)].concat();
    let fork_from = |cell: i32, pieces: usize| {
        let from = format!("cell = [0, {cell}], facing = \"north\"");
        Track::parse(&file(
            START,
            &turns,
            &fork(&from, "", &shorter(&plain(pieces))),
        ))
    };
    assert!(matches!(fork_from(-2, 4), Err(TrackError::Fork(0, e)) if *e == TrackError::ForkEnds));
}

#[test]
fn a_wall_stops_what_comes_from_the_road_and_from_behind() {
    let walled = straight(r#", right = "wall""#);
    let track = along(&[plain(1), vec![walled; 3], plain(2)].concat()).unwrap();
    let [barrier] = track.barriers() else {
        panic!("{:?}", track.barriers())
    };
    // The road is 6.5 m wide on each side, then the verge.
    let way_out = |x: f32, y: f32, z: f32| {
        let at = Vec3::new(x, y, z);
        barrier.is_near(at).then(|| barrier.way_out(at)).flatten()
    };
    let from_the_road = way_out(8.8, 0.5, -40.0).unwrap();
    assert!((from_the_road.depth - 0.3).abs() < 1e-3);
    assert!(from_the_road.normal.distance(Vec3::NEG_X) < 1e-3);
    let from_behind = way_out(11.4, 0.5, -40.0).unwrap();
    assert!((from_behind.depth - 0.1).abs() < 1e-3);
    assert!(from_behind.normal.distance(Vec3::X) < 1e-3);
    let from_above = way_out(10.0, 7.9, -40.0).unwrap();
    assert!((from_above.depth - 0.1).abs() < 1e-3);
    assert_eq!(from_above.normal, Vec3::Y);
    let middle = way_out(10.0, 0.5, -40.0).unwrap();
    assert!((middle.depth - 1.5).abs() < 1e-3 && middle.normal.x.abs() > 0.99);
    // It goes from 20 to 80 m, that is from -10 to -70.
    for (z, away) in [(-11.0, 1.0), (-69.0, -1.0)] {
        let its_end = way_out(10.0, 0.5, z).unwrap();
        assert!((0.5..=1.01).contains(&its_end.depth), "{its_end:?}");
        assert!(its_end.normal.z * away > 0.99);
    }
    for (x, y, z) in [
        (8.4, 0.5, -40.0),
        (11.6, 0.5, -40.0),
        (10.0, 8.1, -40.0),
        (10.0, 0.5, -9.4),
    ] {
        assert_eq!(way_out(x, y, z), None, "{x} {y} {z}");
    }
    let is_near = |x: f32, z: f32| barrier.is_near(Vec3::new(x, 0.0, z));
    assert!(is_near(6.6, -40.0) && !is_near(6.4, -40.0) && !is_near(10.0, 90.0));
}

#[test]
fn what_goes_through_a_wall_in_one_go_comes_back_to_its_side() {
    let walled = straight(r#", right = "wall""#);
    let track = along(&[plain(1), vec![walled; 3], plain(2)].concat()).unwrap();
    let barrier = &track.barriers()[0];
    // Its middle is 10 m to the right, its top 8 m high, and it goes from -10 to -70 m.
    let way_back = |from: [f32; 3], to: [f32; 3]| barrier.way_back(from.into(), to.into());
    let near = |from, to, depth: f32, normal: Vec3| {
        let out = way_back(from, to).unwrap();
        assert!((out.depth - depth).abs() < 1e-3, "{out:?}");
        assert!(out.normal.distance(normal) < 1e-3, "{out:?}");
    };
    near([0.0, 0.5, -40.0], [15.0, 0.5, -42.0], 6.5, Vec3::NEG_X);
    near([15.0, 0.5, -40.0], [9.0, 0.5, -40.0], 2.5, Vec3::X);
    // It goes down, and meets the wall under its top.
    near([5.0, 9.0, -40.0], [15.0, 5.0, -40.0], 6.5, Vec3::NEG_X);
    for (from, to) in [
        ([0.0, 0.5, -40.0], [9.9, 0.5, -40.0]),
        ([15.0, 0.5, -40.0], [10.1, 0.5, -40.0]),
        ([5.0, 11.0, -40.0], [15.0, 7.0, -40.0]),
        ([0.0, 0.5, -5.0], [15.0, 0.5, -5.0]),
        ([0.0, 0.5, -75.0], [15.0, 0.5, -75.0]),
        ([5.0, 0.5, -20.0], [5.0, 0.5, -60.0]),
    ] {
        assert_eq!(way_back(from, to), None, "{from:?} {to:?}");
    }
    assert!((barrier.half_thickness() - 1.5).abs() < 1e-6);
    // Its ends are round, so their middles are 1.5 m before.
    let ends = [-11.5, -68.5].map(|z| Vec3::new(10.0, 8.0, z));
    for (end, expected) in barrier.ends().into_iter().zip(ends) {
        assert!(end.distance(expected) < 0.6, "{end}");
    }
    let is_beside = |from: f32, to: f32| {
        barrier.is_beside(Vec3::new(from, 0.0, -40.0), Vec3::new(to, 0.0, -40.0))
    };
    assert!(is_beside(0.0, 20.0) && is_beside(20.0, 0.0));
    assert!(!is_beside(0.0, 6.4) && !is_beside(20.0, 13.6));
}

#[test]
fn a_wall_that_climbs_is_as_high_everywhere() {
    let climbs = straight(r#", rise = 1, right = "wall""#);
    let falls = straight(r#", rise = -1"#);
    let track = along(&[plain(2), vec![climbs; 2], vec![falls; 2], plain(2)].concat()).unwrap();
    let barrier = &track.barriers()[0];
    for distance in [45.0, 52.0, 60.0, 68.0, 75.0] {
        let road = track.at(distance);
        let from = road.across(2.0);
        let is_stopped = |above: f32| {
            let height = Vec3::Y * above;
            barrier
                .way_back(from + height, road.across(20.0) + height)
                .is_some()
        };
        assert!(is_stopped(7.8) && !is_stopped(8.2), "at {distance} m");
    }
}

#[test]
fn a_wall_pushes_square_what_is_in_its_middle() {
    let walled = straight(r#", right = "wall""#);
    let from = "cell = [0, 0], facing = \"east\"";
    let track = Track::parse(&file(from, &vec![walled; 8], "")).unwrap();
    let at = Vec3::new(40.0, 0.5, 10.0);
    let out = track.barriers()[0].way_out(at).unwrap();
    assert!(out.normal.z.abs() > 0.99, "{out:?}");
}

#[test]
fn both_sides_of_a_tunnel_stop_karts() {
    let covered = straight(r#", cover = "tunnel""#);
    let track = along(&[plain(1), vec![covered; 2], plain(2)].concat()).unwrap();
    assert_eq!(track.barriers().len(), 2);
    for x in [-8.7, 8.7] {
        let at = Vec3::new(x, 1.0, -30.0);
        let found = track.barriers().iter().filter_map(|b| b.way_out(at));
        let found: Vec<_> = found.collect();
        assert_eq!(found.len(), 1);
        assert!((found[0].depth - 0.2).abs() < 1e-3 && found[0].normal.x * x < 0.0);
    }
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
        prop_assert!(!matches!(track, Err(TrackError::Syntax(_))), "{track:?}");
        prop_assume!(track.is_ok());
        let track = track.unwrap();
        prop_assert!(track.closing().is_some());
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

#[test]
fn no_wheel_fits_between_a_road_and_what_stands_beside_it() {
    let sources = [
        include_str!("../../../tracks/house.toml"),
        include_str!("../../../tracks/coaster.toml"),
        include_str!("../../../tracks/stairs.toml"),
    ];
    for track in sources.map(|source| Track::parse(source).unwrap()) {
        let walls = track.walls().iter().map(|wall| {
            let side = wall.offset.signum();
            (wall.way, wall.from, wall.to, side)
        });
        let tunnels = track.tunnels().iter();
        let sides = tunnels.flat_map(|t| [-1.0, 1.0].map(|side| (t.way, t.from, t.to, side)));
        for (way, from, to, side) in walls.chain(sides) {
            // The ends are round.
            for road in track.stretch(way, from + 1.5, to - 1.5) {
                let edge = side * (road.half_width + VERGE);
                let is_blocked = |out: f32| {
                    let point = road.across(edge + side * out) + Vec3::Y * 0.2;
                    track.barriers().iter().any(|b| b.way_out(point).is_some())
                };
                assert!(is_blocked(0.1), "a gap beside {}", road.position);
                assert!(!is_blocked(-0.2), "on the road at {}", road.position);
            }
        }
    }
}
