#![allow(clippy::unwrap_used)]

use glam::Vec2;
use track::{FLOOR, SLAB, Track, TrackError};

const STAIRS: &str = include_str!("../../../tracks/stairs.toml");

/// The roads of the stairs with these storeys.
fn within(storeys: &str) -> Result<Track, TrackError> {
    let roads = STAIRS.split("\n[room]").next().unwrap();
    Track::parse(&format!("{roads}\n{storeys}"))
}

fn storey(from: [f32; 2], to: [f32; 2], height: f32, rest: &str) -> String {
    format!(
        "[[storeys]]\nfrom = {from:?}\nto = {to:?}\nheight = {height}\npaint = \"red\"\n{rest}\n"
    )
}

#[test]
fn stairs_go_down_the_way_they_say() {
    for (down, high, low) in [
        ("north", [90.0, -51.0], [90.0, -89.0]),
        ("south", [90.0, -89.0], [90.0, -51.0]),
        ("east", [71.0, -70.0], [109.0, -70.0]),
        ("west", [109.0, -70.0], [71.0, -70.0]),
    ] {
        let stairs = format!("stairs = {{ down = \"{down}\", to = 6, count = 4 }}");
        let track = within(&storey([70.0, -90.0], [110.0, -50.0], 26.0, &stairs)).unwrap();
        let treads: Vec<_> = track.storeys()[0].treads().collect();
        let tops: Vec<_> = treads.iter().map(|tread| tread.top - FLOOR).collect();
        assert_eq!(tops, [21.0, 16.0, 11.0], "{down}");
        for tread in &treads {
            let sides = tread.to - tread.from;
            assert!((sides.max_element() - 40.0).abs() < 1e-3, "{down} {sides}");
            assert!((sides.min_element() - 40.0 / 3.0).abs() < 1e-3);
        }
        assert_eq!(track.ground(Vec2::from(high)), FLOOR + 21.0, "{down}");
        assert_eq!(track.ground(Vec2::from(low)), FLOOR + 11.0, "{down}");
        assert_eq!(track.ground(Vec2::new(90.0, -91.0)), FLOOR);
    }
}

#[test]
fn a_storey_has_a_sound_size_and_touches_no_road() {
    // The road is 81 m above the floor there.
    let landing = |height| storey([-20.0, -80.0], [20.0, 0.0], height, "");
    assert!(within(&landing(80.0 - SLAB)).is_ok());
    let stairs = |rest: &str| storey([-60.0, 0.0], [-20.0, 30.0], 20.0, rest);
    for wrong in [
        landing(81.0),
        landing(1.0),
        landing(201.0),
        storey([20.0, 0.0], [-20.0, 30.0], 20.0, ""),
        storey([-60.0, 0.0], [-59.0, 30.0], 20.0, ""),
        storey([-1300.0, 0.0], [-20.0, 30.0], 20.0, ""),
        stairs("stairs = { down = \"east\", to = 20, count = 4 }"),
        stairs("stairs = { down = \"east\", to = -1, count = 4 }"),
        stairs("stairs = { down = \"east\", to = 5, count = 1 }"),
        stairs("stairs = { down = \"east\", to = 5, count = 41 }"),
    ] {
        let refused = within(&wrong).err();
        assert_eq!(refused, Some(TrackError::Storey(0)), "{wrong}");
    }
    let many = landing(20.0).repeat(33);
    assert_eq!(within(&many).err(), Some(TrackError::StoreyCount(33)));
}

#[test]
fn a_storey_stays_in_the_room() {
    let room = "[room]\nfrom = [-60, -345]\nto = [392, 48]\nheight = 150\npaper = \"red\"\n";
    let landing = |west: f32, height: f32| {
        let landing = storey([west, 0.0], [-20.0, 30.0], height, "");
        within(&format!("{room}{landing}"))
    };
    assert!(landing(-60.0, 20.0).is_ok() && landing(-60.0, 149.0).is_ok());
    for refused in [landing(-61.0, 20.0), landing(-60.0, 151.0)] {
        assert_eq!(refused.err(), Some(TrackError::Storey(0)));
    }
}

#[test]
fn objects_and_piles_stand_on_the_storeys() {
    let object =
        |x: f32| format!("[[objects]]\nkind = \"cube\"\npaint = \"red\"\nat = [[{x}, 0, 0, 4]]");
    let landing = storey([-60.0, -100.0], [20.0, 30.0], 75.0, "");
    let track = within(&format!("{landing}{}", object(-40.0))).unwrap();
    assert_eq!(track.objects()[0].base, FLOOR + 75.0);
    // Its middle is beside the landing, and its side in it.
    let refused = within(&format!("{landing}{}", object(21.0))).err();
    assert_eq!(refused, Some(TrackError::Object(21.0, 0.0)));

    let track = Track::parse(STAIRS).unwrap();
    let grounds = track
        .props()
        .iter()
        .map(|prop| (prop, track.ground(Vec2::new(prop.foot.x, prop.foot.z))));
    let mut on_storeys = 0;
    for (prop, ground) in grounds {
        assert!(prop.foot.y == ground, "{prop:?} {ground}");
        on_storeys += usize::from(ground > FLOOR);
    }
    assert!(on_storeys > 20, "{on_storeys}");
}
