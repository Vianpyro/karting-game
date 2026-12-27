#![allow(clippy::unwrap_used)]

use std::sync::Arc;

use director::{Camera, Demo, Director, Shot, View};
use glam::Vec3;
use sim::TICKS_PER_SECOND;
use sound::Space;
use track::Track;

const HOUSE: &str = include_str!("../../../tracks/house.toml");
const SEEDS: u16 = 24;
/// Seconds.
const WATCHED: u32 = 60;

/// Every 55 m, on the outside of the road.
fn cameras(track: &Track) -> Vec<Camera> {
    (0..(track.length() / 55.0) as usize)
        .map(|i| {
            let along = i as f32 * 55.0;
            let road = track.at(along);
            let ahead = track.at(along + 12.0).forward;
            let turn = ahead.cross(track.at(along - 12.0).forward).y;
            let side = if turn > 0.0 { -1.0 } else { 1.0 };
            Camera {
                place: road.across(side * (road.half_width + 6.0)) + Vec3::Y * 4.0,
                field: 0.9,
            }
        })
        .collect()
}

struct Watched {
    /// Seconds each shot lasted, but the last one.
    lengths: Vec<f32>,
    /// Seconds until every kart was seen well.
    all_seen: Option<f32>,
    shots: Vec<Shot>,
    /// Between the directions from which a kart is seen before and after a cut, in degrees.
    turns: Vec<f32>,
}

fn watch(seed: u16, cameras: Vec<Camera>, track: &Arc<Track>, space: &Space) -> Watched {
    let is_clear = |from: Vec3, to: Vec3| {
        let way = (to - from).normalize();
        space.hit(from, way, from.distance(to)).is_none()
    };
    let mut demo = Demo::drawn(track.clone(), seed);
    let mut director = Director::new(cameras.clone());
    let start = demo.race().tick();
    let mut met = [false; track::GRID_PLACES];
    let mut watched = Watched {
        lengths: Vec::new(),
        all_seen: None,
        shots: Vec::new(),
        turns: Vec::new(),
    };
    for _ in 0..WATCHED * TICKS_PER_SECOND {
        let events = demo.step();
        let shot = director.watch(demo.race(), &events, is_clear).unwrap();
        let last = watched.shots.last().copied();
        if last.is_none_or(|last| last.since != shot.since) {
            let length = last.map(|last| shot.since.seconds_since(last.since));
            watched.lengths.extend(length);
            if let Some(last) = last.filter(|last| last.kart == shot.kart) {
                let body = *demo.race().kart(shot.kart).unwrap().body();
                let [from, to] = [last.view, shot.view].map(|view| match view {
                    View::Beside(camera) => cameras[camera].place - body.position,
                    View::Behind => Vec3::Y * 2.5 - body.facing() * 5.4,
                });
                watched.turns.push(from.angle_between(to).to_degrees());
            }
            watched.shots.push(shot);
        }
        for (met, seen) in met.iter_mut().zip(director.seen()) {
            *met |= *seen > 0.35;
        }
        if watched.all_seen.is_none() && met == [true; track::GRID_PLACES] {
            watched.all_seen = Some(demo.race().tick().seconds_since(start));
        }
    }
    watched
}

fn house() -> (Arc<Track>, Space) {
    let track = Arc::new(Track::parse(HOUSE).unwrap());
    let space = Space::new(shapes::solids(&track));
    (track, space)
}

#[test]
fn two_shots_in_a_row_never_look_alike() {
    let (track, space) = house();
    let races = [1, 2, 3].map(|seed| watch(seed, cameras(&track), &track, &space));
    let pairs = races.iter().flat_map(|race| race.shots.windows(2));
    for pair in pairs {
        let (last, next) = (pair[0], pair[1]);
        let is_same =
            last.view == next.view && (next.view != View::Behind || last.kart == next.kart);
        assert!(!is_same, "{pair:?}");
    }
    let turns: Vec<_> = races.iter().flat_map(|race| &race.turns).collect();
    assert!(!turns.is_empty());
    // The test aims at the road below the kart, the director at its middle.
    assert!(turns.iter().all(|turn| **turn > 28.0), "{turns:?}");
}

#[test]
fn the_same_race_always_gives_the_same_shots() {
    let (track, space) = house();
    let [first, again] = [5, 5].map(|seed| watch(seed, cameras(&track), &track, &space).shots);
    assert_eq!(first, again);
}

#[test]
fn without_a_camera_beside_the_track_every_shot_is_from_behind() {
    let (track, space) = house();
    let watched = watch(4, Vec::new(), &track, &space);
    assert!(watched.shots.len() > 5);
    assert!(watched.shots.iter().all(|shot| shot.view == View::Behind));
    assert!(
        watched
            .lengths
            .iter()
            .all(|length| (2.5..=8.0).contains(length))
    );
}

#[test]
fn a_kart_hidden_by_everything_is_only_followed_from_behind() {
    let (track, _) = house();
    let wall = sound::Solid {
        centre: Vec3::ZERO,
        half: Vec3::new(5000.0, 0.01, 5000.0),
        turn: glam::Quat::IDENTITY,
    };
    let above = Vec3::Y * 30.0;
    let sky = Camera {
        place: above + track.at(100.0).position,
        field: 0.9,
    };
    let space = Space::new(vec![sound::Solid {
        centre: Vec3::Y * 20.0,
        ..wall
    }]);
    let watched = watch(4, vec![sky], &track, &space);
    assert!(watched.shots.iter().all(|shot| shot.view == View::Behind));
    let open = watch(4, vec![sky], &track, &Space::default());
    assert!(open.shots.iter().any(|shot| shot.view == View::Beside(0)));
}

#[test]
fn the_pictures_follow_one_another_like_a_film() {
    let (track, space) = house();
    let races: Vec<_> = std::thread::scope(|scope| {
        let watch = |seed| watch(seed, cameras(&track), &track, &space);
        let races: Vec<_> = (0..SEEDS)
            .map(|seed| scope.spawn(move || watch(seed)))
            .collect();
        races.into_iter().map(|race| race.join().unwrap()).collect()
    });
    let lengths: Vec<_> = races
        .iter()
        .flat_map(|race| &race.lengths)
        .copied()
        .collect();
    let count = lengths.len() as f32;
    let longest = lengths.iter().copied().fold(0.0, f32::max);
    let short = lengths.iter().filter(|length| **length < 2.5).count() as f32 / count;
    let mean = lengths.iter().sum::<f32>() / count;
    let all_seen = races.iter().filter(|race| race.all_seen.is_some()).count();
    let summary =
        format!("{mean:.2} s, {longest:.2} at most, {short:.3} short, {all_seen} saw all");
    println!("{summary}");
    assert!(longest <= 8.0 + 1e-3, "{summary}");
    assert!(short < 0.02, "{summary}");
    assert!((3.5..=4.5).contains(&mean), "{summary}");
    assert!(all_seen * 10 >= races.len() * 9, "{summary}");
}
