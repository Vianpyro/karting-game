//! Proposes places for the cameras beside a track, for somebody to choose from:
//! `cargo run --release -p director --example cameras -- tracks/house.toml`.

use std::error::Error;
use std::sync::Arc;
use std::thread;

use director::{Camera, Demo, Director, View};
use glam::{Vec3, Vec3Swizzles};
use sim::TICKS_PER_SECOND;
use sound::Space;
use track::{GRID_PLACES, Track, VERGE};

const RACES: u16 = 300;
/// Seconds watched of each race.
const WATCHED: u32 = 60;

/// Between two places that are tried, in metres.
const STEP: f32 = 6.0;
/// From the side of the road, and above it.
const ASIDE: f32 = 6.0;
const ABOVE: f32 = 4.0;
/// From one side of the picture to the other, in degrees.
const FIELD: f32 = 52.0;
/// Between two cameras that are proposed, along the lap.
const APART: f32 = 40.0;
/// Seconds in each minute. A camera used less than that is not proposed.
const LEAST_SHOWN: f32 = 0.5;

struct Place {
    camera: Camera,
    /// Of the road it was made for, from the start line.
    target: f32,
}

#[derive(Clone, Copy, Default)]
struct Score {
    /// Seconds on the screen.
    shown: f32,
    /// What its shots were worth, added up over that time.
    worth: f32,
    /// Seconds each kart was followed.
    karts: [f32; GRID_PLACES],
}

struct Tally {
    /// Of each place, then of the cameras behind the karts.
    scores: Vec<Score>,
    /// Seconds of each shot that ended.
    shots: Vec<f32>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let file = std::env::args().nth(1).ok_or("which track?")?;
    let track = Arc::new(Track::parse(&std::fs::read_to_string(file)?)?);
    let space = Space::new(shapes::solids(&track));

    let mut proposed = places(&track, &space);
    let tried = proposed.len();
    let scores = watch(&track, &space, &proposed).scores;
    let chosen = spread(&proposed, &scores, track.length());
    keep(&mut proposed, |at| chosen.contains(&at));
    // Among fewer cameras each one is chosen more often, except those that serve no purpose.
    let scores = watch(&track, &space, &proposed).scores;
    keep(&mut proposed, |at| {
        scores[at].shown / minutes() >= LEAST_SHOWN
    });
    let tally = watch(&track, &space, &proposed);

    println!("{tried} places tried, {} proposed\n", proposed.len());
    for (place, score) in proposed.iter().zip(&tally.scores) {
        describe(place, score);
    }
    let behind = tally.scores[proposed.len()].shown;
    let count = tally.shots.len() as f32;
    println!(
        "\nWith these: {:.1} s a shot, {:.1} % under 2.5 s, {:.0} % of the time behind a kart",
        tally.shots.iter().sum::<f32>() / count,
        100.0 * tally.shots.iter().filter(|shot| **shot < 2.5).count() as f32 / count,
        100.0 * behind / tally.scores.iter().map(|score| score.shown).sum::<f32>(),
    );
    Ok(())
}

/// Watched in all.
fn minutes() -> f32 {
    f32::from(RACES) * WATCHED as f32 / 60.0
}

fn keep(places: &mut Vec<Place>, is_kept: impl Fn(usize) -> bool) {
    let mut at = 0..;
    places.retain(|_| at.next().is_some_and(&is_kept));
}

fn describe(place: &Place, score: &Score) {
    let [x, y, z] = place.camera.place.to_array();
    println!(
        "{{ at = [{x:.1}, {y:.1}, {z:.1}], target = {:.0}, field = {FIELD:.0} }}",
        place.target
    );
    println!(
        "  {:.1} s a minute, worth {:.2}; seconds on each kart: {}",
        score.shown / minutes(),
        score.worth / score.shown.max(f32::EPSILON),
        score.karts.map(|kart| format!("{kart:.0}")).join(" "),
    );
}

/// On the outside of the road all along the lap, wherever a camera can stand and see it.
fn places(track: &Track, space: &Space) -> Vec<Place> {
    let count = (track.length() / STEP) as usize;
    let places = (0..count).map(|i| {
        let target = i as f32 * STEP;
        let road = track.at(target);
        let [before, after] = [-12.0, 12.0].map(|metres| track.at(target + metres).forward);
        let side = if before.cross(after).y > 0.0 {
            1.0
        } else {
            -1.0
        };
        let place = road.across(side * (road.half_width + ASIDE)) + Vec3::Y * ABOVE;
        Place {
            camera: Camera {
                place,
                field: FIELD.to_radians(),
            },
            target,
        }
    });
    places
        .filter(|place| can_stand(track, space, place))
        .collect()
}

fn can_stand(track: &Track, space: &Space, place: &Place) -> bool {
    let at = place.camera.place;
    let is_beside_roads = track
        .samples()
        .iter()
        .chain(track.forks().flatten())
        .all(|road| road.position.xz().distance(at.xz()) > road.half_width + VERGE);
    // From above, since a ray that starts in a solid leaves it freely.
    let is_outside = is_clear(space, at + Vec3::Y * 100.0, at);
    let sees_the_road = [-12.0, -6.0, 0.0, 6.0, 12.0].into_iter().all(|metres| {
        let road = track.at(place.target + metres).position;
        is_clear(space, at, road + Vec3::Y)
    });
    is_beside_roads && is_outside && sees_the_road
}

fn is_clear(space: &Space, from: Vec3, to: Vec3) -> bool {
    let way = (to - from).normalize_or(Vec3::Y);
    space.hit(from, way, from.distance(to)).is_none()
}

/// Lets the director film every race with these cameras.
fn watch(track: &Arc<Track>, space: &Space, places: &[Place]) -> Tally {
    let threads = thread::available_parallelism().map_or(1, |count| count.get() as u16);
    let race = |seed| watch_one(track, space, places, seed);
    // Added up in the order of the seeds, so that the sums are the same every time.
    let mut races: Vec<_> = thread::scope(|scope| {
        let work = |first: u16| {
            move || -> Vec<_> {
                let seeds = (first..RACES).step_by(threads.into());
                seeds.map(|seed| (seed, race(seed))).collect()
            }
        };
        let workers: Vec<_> = (0..threads).map(|first| scope.spawn(work(first))).collect();
        workers
            .into_iter()
            .filter_map(|worker| worker.join().ok())
            .flatten()
            .collect()
    });
    races.sort_by_key(|(seed, _)| *seed);
    let mut sum = Tally {
        scores: vec![Score::default(); places.len() + 1],
        shots: Vec::new(),
    };
    for (_, race) in races {
        sum.shots.extend(race.shots);
        for (sum, score) in sum.scores.iter_mut().zip(race.scores) {
            sum.shown += score.shown;
            sum.worth += score.worth;
            for (sum, kart) in sum.karts.iter_mut().zip(score.karts) {
                *sum += kart;
            }
        }
    }
    sum
}

fn watch_one(track: &Arc<Track>, space: &Space, places: &[Place], seed: u16) -> Tally {
    let elapsed = 1.0 / TICKS_PER_SECOND as f32;
    let mut demo = Demo::drawn(track.clone(), seed);
    let mut director = Director::new(places.iter().map(|place| place.camera).collect());
    let mut tally = Tally {
        scores: vec![Score::default(); places.len() + 1],
        shots: Vec::new(),
    };
    let mut last: Option<sim::Tick> = None;
    for _ in 0..WATCHED * TICKS_PER_SECOND {
        let events = demo.step();
        let sight = |from, to| is_clear(space, from, to);
        let Some(shot) = director.watch(demo.race(), &events, sight) else {
            continue;
        };
        if last != Some(shot.since) {
            tally
                .shots
                .extend(last.map(|last| shot.since.seconds_since(last)));
            last = Some(shot.since);
        }
        let score = &mut tally.scores[match shot.view {
            View::Beside(place) => place,
            View::Behind => places.len(),
        }];
        score.shown += elapsed;
        score.worth += shot.worth * elapsed;
        score.karts[shot.kart.index()] += elapsed;
    }
    tally
}

/// The best places, none close to a better one.
fn spread(places: &[Place], scores: &[Score], length: f32) -> Vec<usize> {
    let mut order: Vec<_> = (0..places.len()).collect();
    order.sort_by(|a, b| scores[*b].worth.total_cmp(&scores[*a].worth));
    let mut chosen: Vec<usize> = Vec::new();
    for at in order {
        let is_apart = chosen.iter().all(|other| {
            let gap = (places[at].target - places[*other].target).abs();
            gap.min(length - gap) >= APART
        });
        if is_apart && scores[at].shown > 0.0 {
            chosen.push(at);
        }
    }
    chosen
}
