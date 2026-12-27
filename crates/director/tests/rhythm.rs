#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use director::{Film, Mount, Shot, View, middle};
use glam::Vec3;
use sim::TICKS_PER_SECOND;
use sound::Space;
use track::{GRID_PLACES, Track};

const HOUSE: &str = include_str!("../../../tracks/house.toml");
const SEEDS: u16 = 12;
/// Seconds.
const WATCHED: u32 = 60;

struct Watched {
    /// Seconds each shot lasted, but the last one.
    lengths: Vec<f32>,
    /// Seconds until every kart was seen well.
    all_seen: Option<f32>,
    shots: Vec<Shot>,
    /// Between the directions from which a kart is seen before and after a cut, in degrees.
    turns: Vec<f32>,
    /// Seconds in which another kart is seen as well.
    together: f32,
    slowest: Duration,
}

fn eye(film: &Film, view: View) -> Vec3 {
    let body = *film.race().kart(film.shot().kart).unwrap().body();
    view.eye(body.position, body.facing()) - middle(body.position)
}

fn watch(seed: u16, track: &Arc<Track>, space: &Space) -> Watched {
    let is_clear = |from: Vec3, to: Vec3| {
        let way = (to - from).normalize();
        space.hit(from, way, from.distance(to)).is_none()
    };
    let mut film = Film::new(track.clone(), seed, is_clear);
    let start = film.race().tick();
    let mut met = [false; GRID_PLACES];
    let mut watched = Watched {
        lengths: Vec::new(),
        all_seen: None,
        shots: vec![film.shot()],
        turns: Vec::new(),
        together: 0.0,
        slowest: Duration::ZERO,
    };
    for _ in 0..WATCHED * TICKS_PER_SECOND {
        let last = film.shot();
        let begun = Instant::now();
        film.step(is_clear);
        watched.slowest = watched.slowest.max(begun.elapsed());
        let shot = film.shot();
        if last.since != shot.since {
            let length = shot.since.seconds_since(last.since);
            watched.lengths.push(length);
            if last.kart == shot.kart {
                let [from, to] = [last.view, shot.view].map(|view| eye(&film, view));
                watched.turns.push(from.angle_between(to).to_degrees());
            }
            watched.shots.push(shot);
        }
        for (met, seen) in met.iter_mut().zip(film.seen()) {
            *met |= *seen > 0.35;
        }
        if film.seen().iter().filter(|seen| **seen > 0.0).count() > 1 {
            watched.together += 1.0 / TICKS_PER_SECOND as f32;
        }
        if watched.all_seen.is_none() && met == [true; GRID_PLACES] {
            watched.all_seen = Some(film.race().tick().seconds_since(start));
        }
    }
    watched
}

fn house() -> (Arc<Track>, Space) {
    let track = Arc::new(Track::parse(HOUSE).unwrap());
    let space = Space::new(shapes::solids(&track));
    (track, space)
}

fn look(view: View) -> String {
    match view {
        View::Carried(mount) => format!("{mount:?}"),
        View::Standing(stand, _) => format!("{stand:?}"),
    }
}

#[test]
fn the_same_race_always_gives_the_same_shots() {
    let (track, space) = house();
    let shots = || watch(5, &track, &space).shots;
    let (first, again) = std::thread::scope(|scope| {
        let first = scope.spawn(shots);
        (shots(), first.join().unwrap())
    });
    assert_eq!(first, again);
}

#[test]
fn a_kart_hidden_by_everything_is_only_followed_from_behind() {
    let (track, _) = house();
    let mut film = Film::new(track, 4, |_, _| false);
    for _ in 0..20 * TICKS_PER_SECOND {
        film.step(|_, _| false);
        assert_eq!(film.shot().view, View::Carried(Mount::Behind));
    }
}

#[test]
fn the_pictures_follow_one_another_like_a_film() {
    let (track, space) = house();
    let races: Vec<_> = std::thread::scope(|scope| {
        let (track, space) = (&track, &space);
        let races: Vec<_> = (0..SEEDS)
            .map(|seed| scope.spawn(move || watch(seed, track, space)))
            .collect();
        races.into_iter().map(|race| race.join().unwrap()).collect()
    });
    let all = |of: fn(&Watched) -> &Vec<f32>| races.iter().flat_map(of).copied();
    let lengths: Vec<_> = all(|race| &race.lengths).collect();
    let count = lengths.len() as f32;
    let longest = lengths.iter().copied().fold(0.0, f32::max);
    let short = lengths.iter().filter(|length| **length < 2.5).count() as f32 / count;
    let mean = lengths.iter().sum::<f32>() / count;
    let all_seen = races.iter().filter(|race| race.all_seen.is_some()).count();
    let closest = all(|race| &race.turns).fold(180.0, f32::min);
    let together = races.iter().map(|race| race.together).sum::<f32>();
    let together = together / (races.len() as f32 * WATCHED as f32);
    let slowest = races.iter().map(|race| race.slowest).max().unwrap();
    let mut looks = BTreeMap::new();
    for shot in races.iter().flat_map(|race| &race.shots) {
        *looks.entry(look(shot.view)).or_insert(0) += 1;
    }
    let summary = format!(
        "{mean:.2} s, {longest:.2} at most, {short:.3} short, {all_seen} saw all, \
         {together:.2} together, {closest:.0} degrees, {slowest:?} at worst, {looks:?}"
    );
    println!("{summary}");
    assert!(longest <= 8.0 + 1e-3, "{summary}");
    assert!(short < 0.02, "{summary}");
    assert!((3.5..=4.5).contains(&mean), "{summary}");
    assert!(all_seen * 10 >= races.len() * 9, "{summary}");
    // The director looks where a drifting kart goes, and this test where it faces.
    assert!(closest > 10.0, "{summary}");
    assert_eq!(looks.len(), 8, "{summary}");
}
