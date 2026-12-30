#![allow(clippy::unwrap_used)]

use glam::Vec3Swizzles;
use track::{FLOOR, ObjectKind, OpeningKind, RoomSide, SLAB, Track, TrackError};

const HOUSE: &str = include_str!("../../../tracks/house.toml");

/// The roads of the house in this room.
fn within(size: &str, rest: &str) -> Result<Track, TrackError> {
    let roads = HOUSE.split("\n[room]").next().unwrap();
    Track::parse(&format!(
        "{roads}\n[room]\n{size}\npaper = \"teal\"\n{rest}"
    ))
}

const SIZE: &str = "from = [-54, -152]\nto = [213, 228]\nheight = 83";

#[test]
fn the_house_is_in_a_room_with_daylight() {
    let track = Track::parse(HOUSE).unwrap();
    let room = track.interior().unwrap();
    assert_eq!(room.ceiling(), FLOOR + room.height);
    let windows = |kind| room.openings.iter().filter(move |o| o.kind == kind).count();
    assert!(windows(OpeningKind::Window) > 0 && windows(OpeningKind::Door) == 1);
    for (wall, place) in [
        (RoomSide::North, room.from[1]),
        (RoomSide::East, room.to[0]),
        (RoomSide::South, room.to[1]),
        (RoomSide::West, room.from[0]),
    ] {
        assert_eq!(room.place(wall), place);
    }
}

#[test]
fn a_room_holds_the_whole_track() {
    assert!(within(SIZE, "").is_ok());
    for size in [
        "from = [-5, -152]\nto = [213, 228]\nheight = 83",
        "from = [-54, -152]\nto = [150, 228]\nheight = 83",
        "from = [-54, -152]\nto = [213, 180]\nheight = 83",
        // The highest road is 13 m above the floor, and karts jump.
        "from = [-54, -152]\nto = [213, 228]\nheight = 14",
        "from = [213, 228]\nto = [-54, -152]\nheight = 83",
        "from = [-54, -152]\nto = [1100, 228]\nheight = 83",
        "from = [-550, -152]\nto = [560, 228]\nheight = 83",
        "from = [-54, -152]\nto = [213, 228]\nheight = nan",
        "from = [-54, nan]\nto = [213, 228]\nheight = 83",
    ] {
        assert_eq!(within(size, "").err(), Some(TrackError::Room), "{size}");
    }
}

#[test]
fn objects_stay_in_the_room() {
    let row =
        |x: f32| format!("[[objects]]\nkind = \"cube\"\npaint = \"red\"\nat = [[{x}, 0, 0, 4]]");
    assert!(within(SIZE, &row(-51.9)).is_ok());
    assert!(within(SIZE, &row(-52.1)).is_err());
}

#[test]
fn a_room_leaves_the_verge_and_the_height_that_karts_need() {
    let pieces = ["{ shape = \"straight\" }"; 9].join(", ");
    let room = |west: f32, height: f32| {
        Track::parse(&format!(
            "theme = \"test\"\n[lap]\nfrom = {{ cell = [0, 0], facing = \"north\" }}\npieces = [{pieces}]\n\
             [room]\nfrom = [{west}, -300]\nto = [30, 50]\nheight = {height}\npaper = \"red\""
        ))
    };
    // The road is 13 m wide and 7 m above the floor.
    assert!(room(-8.6, 40.0).is_ok() && room(-8.4, 40.0).is_err());
    assert!(room(-20.0, 13.1).is_ok() && room(-20.0, 12.9).is_err());
}

#[test]
fn each_wall_looks_towards_the_room() {
    let ways = RoomSide::ALL.map(|side| side.inwards().to_array());
    assert_eq!(ways, [[0.0, 1.0], [-1.0, 0.0], [0.0, -1.0], [1.0, 0.0]]);
}

#[test]
fn openings_fit_in_their_wall_beside_each_other() {
    let openings = |all: &str| within(SIZE, &format!("openings = [{all}]"));
    let window = |at: f32, width: f32, from: f32, to: f32| {
        format!(
            "{{ kind = \"window\", wall = \"west\", at = {at}, width = {width}, from = {from}, to = {to} }}"
        )
    };
    let sound = window(0.0, 40.0, 20.0, 60.0);
    assert!(openings(&sound).is_ok());
    for wrong in [
        window(-140.0, 40.0, 20.0, 60.0),
        window(215.0, 40.0, 20.0, 60.0),
        window(0.0, 0.0, 20.0, 60.0),
        window(0.0, 40.0, 60.0, 20.0),
        window(0.0, 40.0, -1.0, 60.0),
        window(0.0, 40.0, 20.0, 83.0),
        window(f32::NAN, 40.0, 20.0, 60.0).to_lowercase(),
    ] {
        assert_eq!(openings(&wrong).err(), Some(TrackError::Room), "{wrong}");
    }
    // Its frame needs a metre more than its half.
    assert!(openings(&window(-130.9, 40.0, 20.0, 60.0)).is_ok());
    assert!(openings(&window(-131.1, 40.0, 20.0, 60.0)).is_err());
    let [one, other] = [-30.0, 30.0].map(|at| window(at, 40.0, 20.0, 60.0));
    assert!(openings(&format!("{one}, {other}")).is_ok());
    let beside = |at: f32| openings(&format!("{sound}, {}", window(at, 40.0, 20.0, 60.0)));
    assert!(beside(40.0).is_ok() && beside(39.0).is_err());
    assert!(openings(&format!("{sound}, {}", sound.replace("west", "east"))).is_ok());
}

#[test]
fn lamps_are_in_the_room_with_a_sound_power() {
    let lamp = |at: &str, radius: f32, power: f32| {
        within(
            SIZE,
            &format!(
                "lights = [{{ at = {at}, radius = {radius}, power = {power}, tint = \"cold\" }}]"
            ),
        )
    };
    let track = lamp("[10, 40, 20]", 2.0, 900.0).unwrap();
    let light = track.interior().unwrap().lights[0];
    assert_eq!(light.position().to_array(), [10.0, FLOOR + 40.0, 20.0]);
    for refused in [
        lamp("[-60, 40, 20]", 2.0, 900.0),
        lamp("[10, 90, 20]", 2.0, 900.0),
        lamp("[10, -1, 20]", 2.0, 900.0),
        lamp("[10, 40, 20]", 6.0, 900.0),
        lamp("[10, 40, 20]", 2.0, 20_000.0),
    ] {
        assert_eq!(refused.err(), Some(TrackError::Room));
    }
}

#[test]
fn a_room_has_at_most_64_openings_and_lamps() {
    let lamp = "{ at = [10, 40, 20], radius = 1, power = 900, tint = \"warm\" }";
    let lamps = |count| {
        within(
            SIZE,
            &format!("lights = [{}]", vec![lamp; count].join(", ")),
        )
    };
    assert!(lamps(64).is_ok());
    assert_eq!(lamps(65).err(), Some(TrackError::Room));
}

#[test]
fn piles_follow_their_road_unevenly() {
    let pieces = |rise: &str, count: usize| {
        vec![format!("{{ shape = \"straight\"{rise} }}"); count].join(", ")
    };
    let track = |rise: &str, count: usize| {
        Track::parse(&format!(
            "theme = \"test\"\n[lap]\nfrom = {{ cell = [0, 0], facing = \"north\" }}\nheld_by = [\"cubes\"]\npieces = [{}]",
            pieces(rise, count)
        ))
        .unwrap()
    };
    let flat = track("", 48);
    let props = flat.props();
    assert!(
        props
            .iter()
            .all(|prop| (prop.height - 7.0 + SLAB).abs() < 1e-3)
    );
    let share = |is: &dyn Fn(&track::Prop) -> bool| {
        props.iter().filter(|prop| is(prop)).count() as f32 / props.len() as f32
    };
    // Up to 1.5 m aside and a seventh of a right angle turned, on both sides alike.
    let turned = |prop: &track::Prop| (prop.turn + 180.0).rem_euclid(180.0);
    let from = |prop: &track::Prop| turned(prop).min(180.0 - turned(prop));
    assert!(
        props
            .iter()
            .all(|prop| prop.foot.x.abs() <= 1.5 && from(prop) < 14.4)
    );
    assert!((0.3..0.7).contains(&share(&|prop| prop.foot.x > 0.0)));
    assert!((0.3..0.7).contains(&share(&|prop| turned(prop) < 90.0)));
    assert!(share(&|prop| prop.foot.x.abs() > 0.75) > 0.3);
    assert!(share(&|prop| from(prop) > 7.0) > 0.3);
    let gaps: Vec<_> = (props.windows(2))
        .map(|pair| pair[0].foot.z - pair[1].foot.z)
        .collect();
    assert!(gaps.iter().all(|gap| (8.9..17.1).contains(gap)), "{gaps:?}");
    assert!(gaps.iter().any(|gap| *gap < 11.0) && gaps.iter().any(|gap| *gap > 15.0));

    // Under a slope, they stop at the lowest place of the road over them.
    let climb = track(", rise = 1", 38);
    let slope = climb.at(600.0).forward.y;
    assert!(slope > 0.05);
    let there = |prop: &&track::Prop| (-700.0..-500.0).contains(&prop.foot.z);
    let above: Vec<_> = climb.props().iter().filter(there).collect();
    assert!(above.len() > 5);
    for prop in above {
        let road = climb.samples().iter().min_by(|a, b| {
            let away = |s: &track::Sample| (s.position.z - prop.foot.z).abs();
            away(a).total_cmp(&away(b))
        });
        let gap = road.unwrap().position.y - SLAB - prop.foot.y - prop.height;
        assert!((gap - prop.half.y * slope).abs() < 0.05, "{gap}");
    }
}

#[test]
fn piles_hold_the_roads_and_stand_on_the_floor_or_on_the_table() {
    let track = Track::parse(HOUSE).unwrap();
    let table = track.objects().iter().find(|o| o.kind == ObjectKind::Table);
    let table = table.unwrap();
    assert!((40..90).contains(&track.props().len()));
    let roads = || [track.samples()].into_iter().chain(track.forks()).flatten();
    let mut on_the_table = 0;
    for prop in track.props() {
        let top = prop.foot.y + prop.height;
        let above = roads().filter(|s| {
            s.position.xz().distance(prop.foot.xz()) < 3.0 && s.position.y > prop.foot.y
        });
        let gap = above
            .map(|s| s.position.y - SLAB - top)
            .fold(f32::MAX, f32::min);
        assert!((-0.3..2.5).contains(&gap), "{prop:?} {gap}");
        assert!(
            prop.foot.y == FLOOR || prop.foot.y == table.top(),
            "{prop:?}"
        );
        on_the_table += usize::from(prop.foot.y > FLOOR);
        for other in track.props() {
            let apart = other.foot.xz().distance(prop.foot.xz());
            assert!(other == prop || apart > 4.0, "{prop:?} {other:?}");
        }
    }
    assert!((1..15).contains(&on_the_table), "{on_the_table}");
    let floating = HOUSE.replace("held_by", "# held_by");
    assert!(Track::parse(&floating).unwrap().props().is_empty());
}

#[test]
fn a_way_out_of_the_room_ends_at_the_first_wall_or_at_the_ceiling() {
    let track = within(SIZE, "").unwrap();
    let room = track.interior().unwrap();
    let from = glam::Vec3::new(13.0, FLOOR + 3.0, 28.0);
    for (way, far) in [
        ([1.0, 0.0, 0.0], 200.0),
        ([-1.0, 0.0, 0.0], 67.0),
        ([0.0, 1.0, 0.0], 80.0),
        ([0.0, 0.0, -1.0], 180.0),
        ([0.0, 0.8, 0.6], 100.0),
        ([-0.6, -0.8, 0.0], 3.75),
    ] {
        assert!((room.exit(from, way.into()) - far).abs() < 1e-3, "{way:?}");
    }
}
