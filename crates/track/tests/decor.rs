#![allow(clippy::unwrap_used)]

use glam::Vec2;
use proptest::prelude::*;
use track::{
    Brush, FLOOR, Object, ObjectKind, Paint, Pose, SLAB, Surface, Track, TrackError, VERGE, Way,
};

const HOUSE: &str = include_str!("../../../tracks/house.toml");

/// The roads of the house without their room, then with this decoration.
fn dressed(decor: &str) -> Result<Track, TrackError> {
    let roads = HOUSE.split("\n[room]").next().unwrap();
    Track::parse(&format!("{roads}\n{decor}"))
}

fn object(at: &str) -> Result<Track, TrackError> {
    dressed(&format!(
        "[[objects]]\nkind = \"cube\"\npaint = \"red\"\nat = [{at}]"
    ))
}

fn stroke(on: &str, width: &str, along: &str) -> Result<Track, TrackError> {
    dressed(&format!(
        "[[strokes]]\non = {on}\npaint = \"blue\"\nwidth = {width}\nalong = [{along}]"
    ))
}

#[test]
fn objects_come_from_the_file() {
    let track = object("[-40, 20.5, 45, 6], [-60, 0, 0, 4]").unwrap();
    let first = Object {
        kind: ObjectKind::Cube,
        paint: Paint::Red,
        pose: Pose::Standing,
        at: Vec2::new(-40.0, 20.5),
        turn: 45.0,
        size: 6.0,
        base: FLOOR,
    };
    assert_eq!(track.objects().len(), 2);
    assert_eq!(track.objects()[0], first);
}

#[test]
fn strokes_come_from_the_file() {
    for (on, surface) in [
        ("\"floor\"", Surface::Floor),
        ("\"lap\"", Surface::Lap),
        ("{ fork = 0 }", Surface::Fork(0)),
    ] {
        let track = stroke(on, "2", "[10, -3], [30, 3]").unwrap();
        let [stroke] = track.strokes() else {
            panic!("{on}")
        };
        assert_eq!((stroke.on, stroke.paint), (surface, Paint::Blue));
        assert_eq!(stroke.along, [[10.0, -3.0], [30.0, 3.0]]);
    }
}

#[test]
fn objects_keep_clear_of_the_road_and_have_a_sound_size() {
    // The first straight goes north from the first cell, with its side 10 m away.
    assert!(object("[-15, 0, 0, 6]").is_ok());
    for wrong in [
        "[0, 0, 0, 10]",
        "[-14.9, 0, 0, 10]",
        "[-40, 0, 360, 6]",
        "[-40, 0, -1, 6]",
        "[-40, 0, 0, 0.2]",
        "[-40, 0, 0, 91]",
        "[-1300, 0, 0, 6]",
        "[-40, nan, 0, 6]",
        "[-40, 0, 0, inf]",
    ] {
        let refused = object(wrong);
        assert!(matches!(refused, Err(TrackError::Object(..))), "{wrong}");
    }
}

#[test]
fn an_object_may_stand_under_a_road_that_it_does_not_reach() {
    let track = object("[0, 0, 0, 5.8]").unwrap();
    assert!(FLOOR + 5.8 < track.at(10.0).position.y - SLAB);
    assert!(object("[0, 0, 0, 6.5]").is_err());
}

#[test]
fn an_object_does_not_reach_the_low_side_of_a_road_that_leans() {
    let coaster = include_str!("../../../tracks/coaster.toml");
    let bare = coaster.split("\n[[strokes]]").next().unwrap();
    let road = Track::parse(bare).unwrap().at(320.0);
    let under = |size: f32| {
        let [x, z] = [road.position.x, road.position.z];
        let row = format!(
            "[[objects]]\nkind = \"pencil\"\npaint = \"red\"\nat = [[{x}, {z}, 0, {size}]]"
        );
        Track::parse(&format!("{bare}\n{row}"))
    };
    let lowest = road.position.y - road.half_width * road.right.y.abs() - SLAB;
    let room = lowest - FLOOR;
    assert!(road.right.y.abs() > 0.3 && room < 29.8, "{road:?}");
    assert!(under(room - 0.8).is_ok());
    assert!(under(room - 0.2).is_err());
}

#[test]
fn an_object_stays_out_of_what_goes_down_to_the_floor() {
    let track = object("").unwrap();
    let (tunnel, wall) = (track.tunnels()[0], track.walls()[0]);
    let beside_wall = track.at(f32::midpoint(wall.from, wall.to));
    let beside_tunnel = track.at(f32::midpoint(tunnel.from, tunnel.to));
    for (road, thickness) in [(beside_wall, 3.0), (beside_tunnel, 1.0)] {
        let small = |away: f32| {
            let radius = 0.73;
            let out = road.half_width + VERGE + thickness + radius + away;
            let middle = Vec2::new(road.position.x, road.position.z);
            let left = -Vec2::new(road.right.x, road.right.z).normalize();
            let at = middle + left * out;
            object(&format!("[{}, {}, 0, 1]", at.x, at.y))
        };
        assert!(small(-thickness / 2.0).is_err() && small(-0.35).is_err());
        assert!(small(0.2).is_ok(), "{road:?}");
    }
}

#[test]
fn strokes_stay_on_their_surface() {
    let length = object("").unwrap().length();
    let beyond = format!("[0, 0], [{}, 0]", length + 1.0);
    for (on, width, along) in [
        ("\"lap\"", "2", beyond.as_str()),
        ("\"lap\"", "2", "[-1, 0], [5, 0]"),
        ("\"lap\"", "2", "[0, 0], [5, 11]"),
        ("{ fork = 0 }", "2", "[0, 0], [500, 0]"),
        ("{ fork = 1 }", "2", "[0, 0], [5, 0]"),
        ("\"floor\"", "0", "[0, 0], [5, 0]"),
        ("\"floor\"", "13", "[0, 0], [5, 0]"),
        ("\"floor\"", "nan", "[0, 0], [5, 0]"),
        ("\"floor\"", "2", "[0, 0], [1300, 0]"),
        ("\"floor\"", "2", "[0, 0]"),
        ("\"floor\"", "2", ""),
    ] {
        let refused = stroke(on, width, along);
        assert_eq!(refused.err(), Some(TrackError::Stroke(0)), "{on} {along}");
    }
}

#[test]
fn a_track_has_a_limited_amount_of_decoration() {
    let many = |count: usize| vec!["[-40, 0, 0, 5]"; count].join(",");
    assert_eq!(object(&many(800)).unwrap().objects().len(), 800);
    assert_eq!(object(&many(801)).err(), Some(TrackError::ObjectCount(801)));

    let strokes = |count: usize| {
        let one =
            "[[strokes]]\non = \"floor\"\npaint = \"red\"\nwidth = 1\nalong = [[0, 0], [9, 0]]\n";
        dressed(&one.repeat(count))
    };
    assert_eq!(strokes(200).unwrap().strokes().len(), 200);
    assert_eq!(strokes(201).err(), Some(TrackError::StrokeCount(201)));

    let there_and_back = |times: usize| vec!["[0, 0], [1000, 0]"; times].join(",");
    assert!(stroke("\"floor\"", "1", &there_and_back(5)).is_ok());
    for along in [
        there_and_back(6),
        "[0, 0], [nan, 0]".into(),
        "[0, 0], [inf, 0]".into(),
    ] {
        let refused = stroke("\"floor\"", "1", &along);
        assert_eq!(refused.err(), Some(TrackError::TooMuchPaint));
    }
}

#[test]
fn a_road_is_paved_from_its_own_start_but_not_in_a_jump() {
    let house = Track::parse(HOUSE).unwrap();
    let fork = house.forks().next().unwrap();
    let start = house.paved(Way::Fork(0), 0.0).unwrap();
    assert!(start.position.distance(fork[0].position) < 1e-3);
    assert_eq!(house.paved(Way::Fork(0), 9_999.0), None);
    let tenth = house.paved(Way::Lap, 10.0).unwrap();
    assert_eq!(tenth, house.at(10.0));

    let stairs = Track::parse(include_str!("../../../tracks/stairs.toml")).unwrap();
    let paved = |metre: &u32| stairs.paved(Way::Lap, *metre as f32).is_some();
    let missing = (1..stairs.length() as u32).filter(|metre| !paved(metre));
    assert!((50..70).contains(&missing.count()));
}

const BRUSH: Brush = Brush {
    kinds: &ObjectKind::ALL,
    paints: &Paint::ALL,
    reach: 12.0,
    gap: 1.0,
};

#[test]
fn a_brush_lays_the_same_objects_for_the_same_seed() {
    let track = object("").unwrap();
    let gesture = [Vec2::new(-30.0, 20.0), Vec2::new(-30.0, -60.0)];
    let laid = track.brushed(&BRUSH, &gesture, 1);
    assert!((8..60).contains(&laid.len()), "{}", laid.len());
    assert_eq!(laid, track.brushed(&BRUSH, &gesture, 1));
    assert_ne!(laid, track.brushed(&BRUSH, &gesture, 2));
    let kinds = |kind| laid.iter().any(|object| object.kind == kind);
    assert!(
        ObjectKind::ALL
            .into_iter()
            .filter(|kind| kinds(*kind))
            .count()
            > 3
    );
}

#[test]
fn the_groups_of_a_brush_are_as_far_apart_as_asked() {
    let track = object("").unwrap();
    let brush = Brush {
        kinds: &[ObjectKind::Pencil],
        reach: 0.0,
        gap: 100.0,
        ..BRUSH
    };
    let gesture = [-1100.0, 1100.0].map(|x| Vec2::new(x, -600.0));
    let gaps = |seed| {
        let laid = track.brushed(&brush, &gesture, seed);
        let mut places: Vec<_> = laid.iter().map(|object| object.at.x).collect();
        places.sort_by(f32::total_cmp);
        let steps = places.windows(2).map(|pair| pair[1] - pair[0]);
        // The pencils of a group are less than 20 m apart.
        steps.filter(|step| *step > 20.0).collect::<Vec<_>>()
    };
    let gaps: Vec<_> = (0..4).flat_map(gaps).collect();
    let within = |low: f32, high: f32| gaps.iter().filter(|gap| (low..high).contains(gap)).count();
    // From 40 to 160 m between the first ones, which have others around them.
    assert_eq!(within(25.0, 175.0), gaps.len(), "{gaps:?}");
    assert!(
        within(0.0, 75.0) > 5 && within(125.0, 200.0) > 5,
        "{gaps:?}"
    );
}

#[test]
fn walls_and_tunnels_stop_objects_up_to_their_top() {
    // A carton carries a cube that reaches over what is beside the road.
    let stack = |piece: &str, [carton, cube]: [[f32; 2]; 2]| {
        let pieces = vec![format!("{{ shape = \"straight\", {piece} }}"); 9].join(", ");
        let lay = |kind: &str, on: &str, [x, size]: [f32; 2]| {
            format!(
                "[[objects]]\nkind = \"{kind}\"\npaint = \"red\"\n{on}at = [[{x}, -60, 0, {size}]]\n"
            )
        };
        Track::parse(&format!(
            "theme = \"test\"\n[lap]\nfrom = {{ cell = [0, 0], facing = \"north\" }}\npieces = [{pieces}]\n{}{}",
            lay("carton", "", carton),
            lay("cube", "on = \"top\"\n", cube),
        ))
    };
    // From 8.5 to 11.5 m, 8 m high. The cube is 3 m above the road.
    let wall = |x| stack("left = \"wall\"", [[-17.7, 10.0], [x, 4.0]]);
    assert!(wall(-13.6).is_ok() && wall(-13.4).is_err());
    // From 8.5 to 9.5 m, 6.6 m high with its roof. The cube is 6 m above the road.
    let tunnel = |x| stack("cover = \"tunnel\"", [[-17.5, 13.0], [x, 4.0]]);
    assert!(tunnel(-11.6).is_ok() && tunnel(-11.3).is_err());
}

#[test]
fn only_what_could_fall_lies_on_its_side() {
    let track = object("").unwrap();
    let gesture = [Vec2::new(-300.0, 20.0), Vec2::new(-300.0, -60.0)];
    let fallen = |kind| {
        let kinds = [kind];
        let brush = Brush {
            kinds: &kinds,
            ..BRUSH
        };
        let laid = track.brushed(&brush, &gesture, 1);
        assert!(laid.len() > 3, "{kind:?}");
        laid.iter().any(|object| object.pose == Pose::Lying)
    };
    assert!(fallen(ObjectKind::Cube) && fallen(ObjectKind::Pencil));
    assert!(!fallen(ObjectKind::Ball) && !fallen(ObjectKind::Books));
}

#[test]
fn a_brush_spreads_its_objects_within_its_reach() {
    let track = object("").unwrap();
    let spot = Vec2::new(-300.0, 0.0);
    let brush = Brush {
        kinds: &[ObjectKind::Pencil],
        ..BRUSH
    };
    // The others of a group are around the first one.
    let laid: Vec<_> = (0..400)
        .filter_map(|seed| track.brushed(&brush, &[spot], seed).first().copied())
        .collect();
    assert_eq!(laid.len(), 400);
    let count = |is: &dyn Fn(&Object) -> bool| laid.iter().filter(|object| is(object)).count();
    let away = |object: &Object| object.at.distance(spot);
    assert_eq!(count(&|object| away(object) > brush.reach + 0.1), 0);
    // A quarter of a disc is within half of its reach.
    assert!((60..140).contains(&count(&|object| away(object) < brush.reach / 2.0)));
    for (x, y) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
        let quarter = |object: &Object| {
            let from = (object.at - spot) * Vec2::new(x, y);
            from.x > 0.0 && from.y > 0.0
        };
        assert!((60..140).contains(&count(&quarter)), "{x} {y}");
    }
    assert!((60..140).contains(&count(&|object| object.turn < 90.0)));
    assert!((60..140).contains(&count(&|object| object.turn >= 270.0)));
    assert!((90..190).contains(&count(&|object| object.pose == Pose::Lying)));
    let sizes = ObjectKind::Pencil.sizes();
    assert_eq!(count(&|object| !sizes.contains(&object.size)), 0);
    for size in [5.2, 5.8, 6.4] {
        assert!(count(&|object| object.size == size) > 10, "{size}");
    }
}

#[test]
fn a_brush_lays_uneven_groups_that_stay_together() {
    let track = object("").unwrap();
    let spot = Vec2::new(-300.0, 0.0);
    let brush = Brush {
        reach: 0.0,
        ..BRUSH
    };
    let mut counts = [0; 7];
    for seed in 0..300 {
        let laid = track.brushed(&brush, &[spot], seed);
        counts[laid.len()] += 1;
        for other in &laid {
            let apart = laid[0].radius() + 2.0 * other.radius();
            assert!(other.at.distance(laid[0].at) <= apart + 0.2);
        }
    }
    assert!(
        counts[0] == 0 && counts[1] > 60 && counts[1] > counts[3],
        "{counts:?}"
    );
    assert!(counts[3..].iter().sum::<usize>() > 60, "{counts:?}");
}

#[test]
fn a_brush_follows_the_whole_gesture() {
    let track = object("").unwrap();
    let brush = Brush {
        kinds: &[ObjectKind::Button],
        reach: 0.0,
        gap: 0.0,
        ..BRUSH
    };
    let [from, to] = [-250.0, -200.0].map(|x| Vec2::new(x, 0.0));
    let mut laid: Vec<_> = track.brushed(&brush, &[from, to], 1);
    laid.sort_by(|a, b| a.at.x.total_cmp(&b.at.x));
    let places: Vec<_> = laid.iter().map(|object| object.at.x).collect();
    assert!(
        (places[0] - from.x).abs() < 6.0
            && (to.x - 6.0..=to.x + 6.0).contains(&places[places.len() - 1])
    );
    assert!(
        places.windows(2).all(|pair| pair[1] - pair[0] < 5.0),
        "{places:?}"
    );
}

#[test]
fn the_palette_goes_around() {
    assert_eq!(Paint::Red.next(3), Paint::Green);
    assert_eq!(Paint::Orange.next(2), Paint::Green);
    assert_eq!(Paint::Cream.next(1), Paint::Red);
}

#[test]
fn a_brush_with_nothing_on_it_lays_nothing() {
    let track = object("").unwrap();
    let bare = Brush {
        kinds: &[],
        ..BRUSH
    };
    assert!(track.brushed(&bare, &[Vec2::new(-40.0, 0.0)], 1).is_empty());
    assert!(track.brushed(&BRUSH, &[], 1).is_empty());
}

#[test]
fn a_brush_stops_at_the_limit_and_leaves_what_is_there() {
    let track = object(&vec!["[-400, 0, 0, 5]"; 799].join(",")).unwrap();
    let gesture = [Vec2::new(-60.0, 100.0), Vec2::new(-60.0, -100.0)];
    assert_eq!(track.brushed(&BRUSH, &gesture, 1).len(), 1);
}

#[test]
fn an_object_can_be_put_on_another_one() {
    let on = |x: f32| {
        dressed(&format!(
            "[[objects]]\nkind = \"carton\"\npaint = \"red\"\nat = [[-40, 0, 0, 10], [-40, 1, 9, 8]]\n\
             [[objects]]\nkind = \"cup\"\npaint = \"red\"\non = \"top\"\nat = [[{x}, 0, 0, 3]]"
        ))
    };
    let track = on(-40.0).unwrap();
    assert_eq!(track.objects()[2].base, FLOOR + 10.0);
    assert_eq!(track.objects()[2].top(), FLOOR + 13.0);
    // Nothing is there to carry it.
    assert!(matches!(on(-20.0), Err(TrackError::Object(..))));
}

#[test]
fn what_lies_on_its_side_is_long_and_low() {
    let lying = |z: f32| {
        dressed(&format!(
            "[[objects]]\nkind = \"roll\"\npaint = \"red\"\npose = \"lying\"\nat = [[-42, {z}, 0, 60]]"
        ))
    };
    let track = lying(0.0).unwrap();
    assert!((track.objects()[0].top() - FLOOR - 7.2).abs() < 1e-3);
    // Its end is in the road, 30 m away towards the east.
    let turned = "[[objects]]\nkind = \"roll\"\npaint = \"red\"\nat = [[-38, 0, 90, 60]]";
    assert!(dressed(turned).is_ok());
    assert!(dressed(&turned.replace("paint", "pose = \"lying\"\npaint")).is_err());
}

#[test]
fn no_two_objects_answer_each_other_across_the_road() {
    for source in [
        HOUSE,
        include_str!("../../../tracks/coaster.toml"),
        include_str!("../../../tracks/stairs.toml"),
    ] {
        check_mirrors(&Track::parse(source).unwrap());
    }
}

fn check_mirrors(track: &Track) {
    let mut near = Vec::new();
    for object in track.objects() {
        let on_the_ground = |metre: &u32| {
            let road = track.at(*metre as f32).position;
            Vec2::new(road.x, road.z).distance(object.at)
        };
        let metres = 0..track.length() as u32;
        let close = metres
            .min_by(|a, b| on_the_ground(a).total_cmp(&on_the_ground(b)))
            .unwrap();
        let road = track.at(close as f32);
        let from = object.at - Vec2::new(road.position.x, road.position.z);
        let aside = from.dot(Vec2::new(road.right.x, road.right.z));
        near.push((object, close as f32, aside));
    }
    for (i, (one, metre, aside)) in near.iter().enumerate() {
        for (other, there, opposite) in &near[..i] {
            let is_mirrored = one.kind == other.kind
                && one.paint == other.paint
                && (one.size - other.size).abs() < 0.5
                && (metre - there).abs() < 3.0
                && (aside + opposite).abs() < 2.0
                && aside.abs() > 2.0;
            assert!(!is_mirrored, "{one:?} {other:?}");
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    #[test]
    fn whatever_a_brush_lays_can_be_read_again(
        seed in any::<u64>(),
        from in prop::array::uniform2(-150.0_f32..150.0),
        to in prop::array::uniform2(-150.0_f32..150.0),
    ) {
        let track = object("[-40, 20, 0, 6]").unwrap();
        let laid = track.brushed(&BRUSH, &[from.into(), to.into()], seed);
        let rows = laid.iter().map(|o| format!(
            "[[objects]]\nkind = \"{}\"\npose = \"{}\"\npaint = \"red\"\nat = [[{}, {}, {}, {}]]\n",
            format!("{:?}", o.kind).to_lowercase(), format!("{:?}", o.pose).to_lowercase(), o.at.x, o.at.y, o.turn, o.size,
        ));
        prop_assert!(dressed(&rows.collect::<String>()).is_ok());
    }
}
