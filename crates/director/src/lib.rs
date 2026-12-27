//! Chooses what is seen of a race that nobody drives: which kart, and from which camera. It keeps
//! no clock of its own, and the same race always gives the same shots.

mod demo;
mod interest;
mod rules;

use std::ops::RangeInclusive;

use glam::Vec3;
use sim::{Event, Kart, KartId, Race, Tick};
use track::{Spot, Track, Way};

use interest::Interest;
use rules::*;

pub use demo::Demo;

/// The middle of a kart, above the road.
const MIDDLE: f32 = 0.6;
/// Where the camera of a player stands, from the kart.
const BACK: f32 = 5.4;
const ABOVE: f32 = 2.5;
const BEHIND_FIELD: f32 = 0.9;

/// It turns to follow a kart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub place: Vec3,
    /// From one side of the picture to the other, in radians.
    pub field: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// By its place in the list given to [`Director::new`].
    Beside(usize),
    Behind,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub view: View,
    pub kart: KartId,
    pub since: Tick,
    /// At the last decision.
    pub worth: f32,
}

#[derive(Clone, Debug)]
pub struct Director {
    cameras: Vec<Camera>,
    /// Seconds each camera was used, those behind the karts last.
    tired: Vec<f32>,
    karts: Vec<Interest>,
    /// How well each kart is seen in the shot, from 0.0 to 1.0.
    seen: Vec<f32>,
    decided: Option<Tick>,
    shot: Option<Shot>,
}

impl Director {
    pub fn new(cameras: Vec<Camera>) -> Self {
        Self {
            tired: vec![0.0; cameras.len() + 1],
            cameras,
            karts: Vec::new(),
            seen: Vec::new(),
            decided: None,
            shot: None,
        }
    }

    /// How well each kart is seen in the shot, from 0.0 to 1.0.
    pub fn seen(&self) -> &[f32] {
        &self.seen
    }

    /// Called after each tick with what happened in it. `is_clear` tells whether nothing stands
    /// between two points.
    pub fn watch(
        &mut self,
        race: &Race,
        events: &[Event],
        is_clear: impl Fn(Vec3, Vec3) -> bool,
    ) -> Option<Shot> {
        self.karts.resize_with(race.grid().get(), Interest::default);
        interest::notice(&mut self.karts, events);
        let now = race.tick();
        let ticks = self.decided.map_or(BEAT, |last| now.since(last));
        if ticks >= BEAT {
            let elapsed = self.decided.map_or(0.0, |last| now.seconds_since(last));
            self.decided = Some(now);
            self.live(elapsed);
            interest::compare(&mut self.karts, race);
            let scene = Scene::of(self, race, &is_clear);
            let shot = scene.next(self.shot, now);
            let seen = shot.map(|shot| scene.seen(shot.view, shot.kart).collect());
            self.seen = seen.unwrap_or_default();
            self.shot = shot;
        }
        self.shot
    }

    /// Ends the shot. The next call to [`Self::watch`] begins another one, on what was seen least.
    pub fn cut(&mut self) {
        self.shot = None;
        self.decided = None;
    }

    /// Counts the time spent on the shot, then lets the past fade.
    fn live(&mut self, elapsed: f32) {
        for (kart, seen) in self.karts.iter_mut().zip(&self.seen) {
            kart.show(seen * elapsed);
        }
        if let Some(shot) = self.shot {
            let slot = self.slot(shot.view);
            self.tired[slot] += elapsed;
        }
        for tired in &mut self.tired {
            *tired *= (-elapsed / FORGOTTEN).exp();
        }
        for kart in &mut self.karts {
            kart.fade(elapsed);
        }
    }

    fn slot(&self, view: View) -> usize {
        match view {
            View::Beside(camera) => camera,
            View::Behind => self.cameras.len(),
        }
    }
}

/// How many times more another shot must be worth to end one of this age. None when nothing may.
fn price(age: f32) -> Option<f32> {
    if age < SHORTEST {
        None
    } else if age >= LONGEST {
        Some(0.0)
    } else {
        Some(DEAREST_CUT.powf((LONGEST - age) / (LONGEST - SHORTEST)))
    }
}

/// What can be seen at one moment.
struct Scene<'a, S> {
    director: &'a Director,
    race: &'a Race,
    is_clear: S,
    karts: Vec<(KartId, &'a Kart)>,
    middles: Vec<Vec3>,
    /// What each kart is worth, wherever it is seen from.
    worths: Vec<f32>,
    /// How well each camera beside the road would see each kart, if it turned to it.
    beside: Vec<Vec<f32>>,
}

impl<'a, S: Fn(Vec3, Vec3) -> bool> Scene<'a, S> {
    fn of(director: &'a Director, race: &'a Race, is_clear: S) -> Self {
        let karts: Vec<_> = race.karts().collect();
        let middles: Vec<_> = karts.iter().map(|(_, kart)| middle(kart)).collect();
        let nearest = |at: usize| {
            let others = middles.iter().enumerate().filter(move |(i, _)| *i != at);
            others.fold(f32::INFINITY, |near, (_, other)| {
                near.min(other.distance(middles[at]))
            })
        };
        let interests = director.karts.iter().enumerate();
        let worths = interests.map(|(i, kart)| kart.worth(nearest(i))).collect();
        let all = |camera: &Camera| {
            let karts = middles.iter();
            karts
                .map(|kart| sight(&is_clear, camera.place, *kart))
                .collect()
        };
        Self {
            beside: director.cameras.iter().map(all).collect(),
            director,
            race,
            karts,
            middles,
            worths,
            is_clear,
        }
    }

    /// The shot to show now, which is most often the last one.
    fn next(&self, last: Option<Shot>, now: Tick) -> Option<Shot> {
        let last = last.map(|shot| Shot {
            worth: self.worth(shot.view, shot.kart),
            ..shot
        });
        let next = match last {
            Some(shot) if shot.worth > 0.0 => {
                let price = price(now.seconds_since(shot.since));
                price.and_then(|price| self.best(last, shot.worth * price))
            }
            _ => self.best(last, 0.0),
        };
        let begin = |(view, kart, worth)| Shot {
            view,
            kart,
            since: now,
            worth,
        };
        next.map(begin).or(last)
    }

    fn place(&self, view: View, kart: KartId) -> Vec3 {
        match view {
            View::Beside(camera) => self.director.cameras[camera].place,
            View::Behind => {
                let body = self.karts[kart.index()].1.body();
                body.position - body.facing() * BACK + Vec3::Y * ABOVE
            }
        }
    }

    /// How well each kart is seen in a shot, from 0.0 to 1.0.
    fn seen(&self, view: View, kart: KartId) -> impl Iterator<Item = f32> {
        let from = self.place(view, kart);
        let towards = move |at: usize| (self.middles[at] - from).normalize_or_zero();
        let field = match view {
            View::Beside(camera) => self.director.cameras[camera].field,
            View::Behind => BEHIND_FIELD,
        };
        (0..self.middles.len()).map(move |at| {
            let is_followed = at == kart.index();
            let away = towards(at).angle_between(towards(kart.index()));
            match view {
                View::Behind if is_followed => 1.0,
                _ if !is_followed && away > field / 2.0 => 0.0,
                View::Beside(camera) => self.beside[camera][at],
                View::Behind => sight(&self.is_clear, from, self.middles[at]),
            }
        })
    }

    /// 0.0 when the kart is not in the picture.
    fn worth(&self, view: View, kart: KartId) -> f32 {
        let mut worths: Vec<_> = self
            .seen(view, kart)
            .zip(&self.worths)
            .map(|(seen, worth)| seen * worth)
            .collect();
        let main = worths.swap_remove(kart.index());
        if main == 0.0 {
            return 0.0;
        }
        worths.sort_by(|a, b| b.total_cmp(a));
        // The least of them is worth the least, so it is added first.
        let others = worths
            .iter()
            .rev()
            .fold(0.0, |sum, worth| (sum + worth) * SHARE);
        let lasts = match view {
            View::Beside(_) => TIRES,
            View::Behind => TIRES * BEHIND_LASTS,
        };
        let tired = self.director.tired[self.director.slot(view)];
        (main + others) * (-tired / lasts).exp()
    }

    /// The shot worth the most, if it is worth more than this and may follow the last one.
    fn best(&self, last: Option<Shot>, more_than: f32) -> Option<(View, KartId, f32)> {
        let cameras = (0..self.director.cameras.len()).map(View::Beside);
        let views = cameras.chain([View::Behind]);
        let all = views.flat_map(|view| self.karts.iter().map(move |(kart, _)| (view, *kart)));
        let mut best = None;
        let mut bar = more_than;
        for (view, kart) in all {
            if last.is_some_and(|last| !self.may_follow(&last, view, kart)) {
                continue;
            }
            let worth = self.worth(view, kart);
            if worth > bar && self.will_stay(view, kart) {
                best = Some((view, kart, worth));
                bar = worth;
            }
        }
        best
    }

    fn may_follow(&self, last: &Shot, view: View, kart: KartId) -> bool {
        if kart != last.kart {
            return view != last.view || view == View::Behind;
        }
        let from = |view| self.place(view, kart) - self.middles[kart.index()];
        view != last.view && from(view).angle_between(from(last.view)) >= LEAST_TURN.to_radians()
    }

    /// Whether a kart is expected to remain in the picture for long enough, whichever way it takes.
    fn will_stay(&self, view: View, kart: KartId) -> bool {
        const STEPS: u8 = 14;
        let View::Beside(camera) = view else {
            return true;
        };
        let from = self.director.cameras[camera].place;
        let kart = self.karts[kart.index()].1;
        let track = self.race.track();
        let slowest = LEAST_SPEED * self.race.tuning().top_speed;
        let speed = (kart.body().speed() * FASTER).max(slowest);
        (1..=STEPS).all(|step| {
            let ahead = speed * EXPECTED * f32::from(step) / f32::from(STEPS);
            ways(track, kart.progress().spot(), ahead).all(|spot| {
                let at = track.at(spot).position + Vec3::Y * MIDDLE;
                from.distance(at) < REACH - MARGIN && (self.is_clear)(from, at)
            })
        })
    }
}

/// Where a kart can be once it has gone this far, on the lap or on its forks.
fn ways(track: &Track, start: Spot, ahead: f32) -> impl Iterator<Item = Spot> {
    let length = track.length();
    // How far it has to go to enter a part of the road and to leave it.
    let to = move |part: RangeInclusive<f32>| {
        let to = |distance: &f32| (distance - start.distance).rem_euclid(length);
        let is_inside = part.contains(&start.distance);
        let enter = if is_inside { 0.0 } else { to(part.start()) };
        (enter, to(part.end()))
    };
    let mut ways = Vec::new();
    let mut has_lap = true;
    for (way, [leaving, joining]) in track.openings() {
        let (joins, ends) = to(joining);
        if start.way == way {
            has_lap = ahead >= joins;
            ways.extend((ahead <= ends).then_some(way));
        } else if start.way == Way::Lap {
            let (leaves, _) = to(leaving);
            ways.extend((leaves..=ends).contains(&ahead).then_some(way));
        }
    }
    ways.extend(has_lap.then_some(Way::Lap));
    ways.into_iter().map(move |way| Spot {
        // The start line may be on the way.
        distance: (start.distance + ahead).rem_euclid(length),
        way,
    })
}

fn middle(kart: &Kart) -> Vec3 {
    kart.body().position + Vec3::Y * MIDDLE
}

/// How well a kart is seen from somewhere, from 0.0 to 1.0.
fn sight(is_clear: impl Fn(Vec3, Vec3) -> bool, from: Vec3, to: Vec3) -> f32 {
    let sharpness = sharpness(from.distance(to));
    if sharpness > 0.0 && is_clear(from, to) {
        sharpness
    } else {
        0.0
    }
}

/// The same, when nothing is in the way.
fn sharpness(metres: f32) -> f32 {
    if metres > REACH {
        0.0
    } else {
        (NEAR / metres).min(1.0)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::cell::RefCell;
    use std::sync::Arc;

    use sim::{GridSize, Tuning};

    use super::*;

    const HOUSE: &str = include_str!("../../../tracks/house.toml");

    fn ways_from(way: Way, distance: f32, ahead: f32) -> Vec<Way> {
        let track = Track::parse(HOUSE).unwrap();
        let ways = ways(&track, Spot { distance, way }, ahead);
        ways.map(|spot| spot.way).collect()
    }

    /// Where the fork of the house can be entered and left.
    fn fork() -> [RangeInclusive<f32>; 2] {
        let track = Track::parse(HOUSE).unwrap();
        track.openings().next().unwrap().1
    }

    #[test]
    fn a_kart_may_take_either_way_of_a_fork_that_it_has_not_passed() {
        let [leaving, joining] = fork();
        let (enter, end) = (*leaving.start(), *joining.end());
        let both = [Way::Fork(0), Way::Lap];
        assert_eq!(ways_from(Way::Lap, enter - 20.0, 10.0), [Way::Lap]);
        assert_eq!(ways_from(Way::Lap, enter - 20.0, 30.0), both);
        assert_eq!(ways_from(Way::Lap, enter + 0.5, 0.1), both);
        assert_eq!(ways_from(Way::Lap, end - 5.0, 10.0), [Way::Lap]);
        assert_eq!(ways_from(Way::Lap, leaving.end() + 1.0, 5.0), [Way::Lap]);
    }

    #[test]
    fn a_kart_on_a_fork_goes_back_to_the_lap_where_they_join() {
        let [leaving, joining] = fork();
        let (join, end) = (*joining.start(), *joining.end());
        let middle = f32::midpoint(*leaving.end(), join);
        assert_eq!(ways_from(Way::Fork(0), middle, 1.0), [Way::Fork(0)]);
        assert_eq!(
            ways_from(Way::Fork(0), middle, end - middle + 1.0),
            [Way::Lap]
        );
        // Already where both are open.
        assert_eq!(ways_from(Way::Fork(0), join + 0.5, end - join), [Way::Lap]);
    }

    #[test]
    fn a_place_past_the_start_line_is_on_the_next_lap() {
        let track = Track::parse(HOUSE).unwrap();
        let start = Spot::from(track.length() - 10.0);
        let spots: Vec<_> = ways(&track, start, 30.0).collect();
        assert_eq!(spots.len(), 1);
        assert!((spots[0].distance - 20.0).abs() < 1e-3);
    }

    #[test]
    fn a_cut_costs_less_and_less() {
        assert_eq!(price(2.4), None);
        assert_eq!(price(2.5), Some(12.0));
        assert!((price(5.25).unwrap() - 12.0_f32.sqrt()).abs() < 1e-3);
        assert_eq!(price(8.0), Some(0.0));
    }

    #[test]
    fn a_kart_is_seen_less_from_far_and_not_beyond_the_reach() {
        assert_eq!(sharpness(5.0), 1.0);
        assert_eq!(sharpness(28.0), 0.5);
        assert_eq!(sharpness(55.5), 0.0);
    }

    const CLEAR: fn(Vec3, Vec3) -> bool = |_, _| true;
    const HIDDEN: fn(Vec3, Vec3) -> bool = |_, _| false;

    /// Karts at rest on the road, this far from the start line.
    fn at_rest(places: &[f32]) -> Race {
        let track = Arc::new(Track::parse(HOUSE).unwrap());
        let grid = GridSize::new(places.len()).unwrap();
        let mut race = Race::new(track, grid, Tuning::default());
        for (kart, place) in grid.karts().zip(places) {
            race.place(kart, *place);
        }
        race
    }

    fn kart(at: usize) -> KartId {
        GridSize::FULL.kart(at).unwrap()
    }

    fn director(race: &Race, cameras: &[Camera]) -> Director {
        let mut director = Director::new(cameras.to_vec());
        let karts = race.grid().get();
        director.karts.resize_with(karts, Interest::default);
        director
    }

    /// Beside the road, this far from the start line.
    fn camera(race: &Race, along: f32, aside: f32, field: f32) -> Camera {
        Camera {
            place: race.track().at(along).across(aside) + Vec3::Y * MIDDLE,
            field,
        }
    }

    #[test]
    fn the_camera_behind_a_kart_sees_what_its_player_sees() {
        let race = at_rest(&[20.0, 32.0, 100.0]);
        let director = director(&race, &[]);
        let scene = Scene::of(&director, &race, CLEAR);
        let body = race.kart(kart(0)).unwrap().body();
        let away = scene.place(View::Behind, kart(0)) - body.position;
        assert!((away.dot(body.facing()) + BACK).abs() < 1e-3);
        assert!((away.y - ABOVE).abs() < 1e-3);

        let seen = |at| scene.seen(View::Behind, kart(at)).collect::<Vec<_>>();
        let [first, second, third] = seen(0)[..] else {
            panic!("three karts")
        };
        assert_eq!((first, third), (1.0, 0.0));
        assert!((0.75..0.85).contains(&second), "{second}");
        assert_eq!(
            seen(1)[..2],
            [0.0, 1.0],
            "the first one is behind the camera"
        );
        let scene = Scene::of(&director, &race, HIDDEN);
        let hidden: Vec<_> = scene.seen(View::Behind, kart(0)).collect();
        assert_eq!(hidden, [1.0, 0.0, 0.0]);
    }

    #[test]
    fn a_camera_beside_the_road_sees_what_its_field_holds() {
        let race = at_rest(&[20.0, 32.0]);
        // The karts are 12 m apart, seen from 20 m away.
        let cameras = [1.0, 1.4].map(|field| camera(&race, 20.0, 20.0, field));
        let director = director(&race, &cameras);
        let seen = |is_clear, view, at| {
            let scene = Scene::of(&director, &race, is_clear);
            scene.seen(view, kart(at)).collect::<Vec<_>>()
        };
        let [narrow, wide] = [0, 1].map(|at| seen(CLEAR, View::Beside(at), 0));
        assert!((narrow[0] - 0.7).abs() < 0.01 && narrow[1] == 0.0);
        assert!((wide[0] - 0.7).abs() < 0.01);
        assert!((wide[1] - 0.6).abs() < 0.02, "{wide:?}");
        assert!(seen(CLEAR, View::Beside(0), 1)[1] > 0.5, "it turns to it");
        assert_eq!(seen(HIDDEN, View::Beside(1), 0), [0.0, 0.0]);

        let middle = race.kart(kart(0)).unwrap().body().position + Vec3::Y * MIDDLE;
        let scene = Scene::of(&director, &race, |_: Vec3, to: Vec3| to == middle);
        let clear: Vec<_> = scene.seen(View::Beside(1), kart(0)).collect();
        assert!(clear[0] > 0.0 && clear[1] == 0.0);
    }

    #[test]
    fn a_shot_is_worth_its_kart_then_less_and_less_of_the_others() {
        // Too far from one another for company to count, all close to the camera.
        let race = at_rest(&[10.0, 60.0, 35.0]);
        let sky = Camera {
            place: race.track().at(35.0).position + Vec3::Y * 40.0,
            field: 3.0,
        };
        let mut director = director(&race, &[sky]);
        let worth =
            |director: &Director, view, at| Scene::of(director, &race, CLEAR).worth(view, kart(at));
        let scene = Scene::of(&director, &race, CLEAR);
        let seen: Vec<_> = scene.seen(View::Beside(0), kart(0)).collect();
        let parts: Vec<_> = seen.iter().zip(&scene.worths).map(|(s, w)| s * w).collect();
        let expected = parts[0] + 0.5 * parts[2].max(parts[1]) + 0.25 * parts[2].min(parts[1]);
        assert!(parts.iter().all(|part| *part > 0.05));
        let shot = worth(&director, View::Beside(0), 0);
        assert!((shot - expected).abs() < 1e-5, "{shot} {expected}");

        let fresh = worth(&director, View::Behind, 0);
        director.tired = vec![2.5, 7.5];
        for (view, before) in [(View::Beside(0), shot), (View::Behind, fresh)] {
            let tired = worth(&director, view, 0);
            assert!((tired - before * (-1.0_f32).exp()).abs() < 1e-5, "{view:?}");
        }
        let hidden = Scene::of(&director, &race, HIDDEN);
        assert_eq!(hidden.worth(View::Beside(0), kart(0)), 0.0);
    }

    #[test]
    fn a_cut_changes_the_kart_or_the_side() {
        let race = at_rest(&[174.0, 60.0]);
        // Straight behind the first kart, close to that, then on its right.
        let behind = Camera {
            place: race.track().at(162.0).position + Vec3::Y * 3.0,
            field: 1.0,
        };
        let [right, left] = [12.0, -12.0].map(|aside| camera(&race, 174.0, aside, 1.0));
        let cameras = [behind, right, left];
        let director = director(&race, &cameras);
        let scene = Scene::of(&director, &race, CLEAR);
        let [first, second] = [0, 1].map(kart);
        let (near, side) = (View::Beside(0), View::Beside(1));
        for (from, on, view, kart, may) in [
            (View::Behind, first, View::Behind, first, false),
            (View::Behind, first, View::Behind, second, true),
            (View::Behind, first, near, first, false),
            (View::Behind, first, side, first, true),
            (near, first, side, first, true),
            (side, first, View::Beside(2), first, true),
            (side, first, side, second, false),
            (side, first, near, second, true),
        ] {
            let last = Shot {
                view: from,
                kart: on,
                since: Tick::default(),
                worth: 1.0,
            };
            let what = format!("{from:?} of {on:?}, then {view:?} of {kart:?}");
            assert_eq!(scene.may_follow(&last, view, kart), may, "{what}");
        }
    }

    #[test]
    fn a_shot_begins_only_if_its_kart_is_expected_to_stay() {
        let mut demo = Demo::drawn(Arc::new(Track::parse(HOUSE).unwrap()), 3);
        let is_fast = |demo: &Demo, at| {
            let kart = demo.race().kart(kart(at)).unwrap();
            kart.body().speed() > 20.0 && (20.0..40.0).contains(&kart.progress().distance)
        };
        let fast = loop {
            demo.step();
            if let Some(fast) = (0..10).find(|at| is_fast(&demo, *at)) {
                break fast;
            }
        };
        let still = at_rest(&[20.0]);
        for (race, at) in [(demo.race(), fast), (&still, 0)] {
            let kart_of = race.kart(kart(at)).unwrap();
            let speed = (kart_of.body().speed() * 1.25).max(15.0);
            let from = kart_of.progress().distance;
            let goes_to = |seconds: f32| from + speed * seconds;
            let stays = |along: f32, is_clear: &dyn Fn(Vec3, Vec3) -> bool| {
                let cameras = [camera(race, along, 0.0, 1.0)];
                let director = director(race, &cameras);
                Scene::of(&director, race, is_clear).will_stay(View::Beside(0), kart(at))
            };
            let middle = goes_to(1.75);
            let last = race.track().at(goes_to(3.5)).position;
            let is_near = race.track().at(middle).position.distance(last) < 50.9;
            assert_eq!(stays(middle, &CLEAR), is_near, "at {speed}");
            assert!(!stays(goes_to(3.5) + 52.0, &CLEAR), "it is too far now");
            assert!(!stays(middle, &HIDDEN));
            let seen = RefCell::new(Vec::new());
            stays(middle, &|_, to| {
                seen.borrow_mut().push(to);
                true
            });
            let seen = seen.into_inner();
            let road = |seconds| race.track().at(goes_to(seconds)).position + Vec3::Y * MIDDLE;
            let is_seen = |point: Vec3| seen.iter().any(|at| at.distance(point) < 0.05);
            assert!(is_seen(road(0.25)) && is_seen(road(1.75)), "at {speed}");
            assert_eq!(is_seen(road(3.5)), is_near);
            assert!(!is_seen(road(3.75)));
        }
    }

    #[test]
    fn a_kart_is_expected_to_stay_well_within_the_reach() {
        let race = at_rest(&[20.0]);
        let stays_under = |height: f32| {
            let above = Camera {
                place: race.track().at(46.0).position + Vec3::Y * height,
                field: 1.0,
            };
            let director = director(&race, &[above]);
            Scene::of(&director, &race, CLEAR).will_stay(View::Beside(0), kart(0))
        };
        assert!(stays_under(40.0));
        assert!(!stays_under(REACH - 2.0));
    }

    #[test]
    fn another_shot_is_chosen_at_once_when_asked() {
        let race = at_rest(&[20.0, 60.0]);
        let mut director = Director::new(Vec::new());
        let first = director.watch(&race, &[], CLEAR).unwrap();
        assert_eq!(director.watch(&race, &[], CLEAR), Some(first));
        director.live(3.0);
        director.cut();
        let second = director.watch(&race, &[], CLEAR).unwrap();
        assert_ne!(second.kart, first.kart);
    }

    #[test]
    fn a_kart_that_is_lost_ends_the_shot_at_once() {
        let race = at_rest(&[20.0, 60.0]);
        let director = director(&race, &[camera(&race, 25.0, 12.0, 1.0)]);
        let shot = |view| Shot {
            view,
            kart: kart(0),
            since: race.tick(),
            worth: 1.0,
        };
        let next = |is_clear, view| {
            let scene = Scene::of(&director, &race, is_clear);
            scene.next(Some(shot(view)), race.tick()).unwrap().view
        };
        assert_eq!(next(CLEAR, View::Beside(0)), View::Beside(0));
        assert_eq!(next(HIDDEN, View::Beside(0)), View::Behind);
        assert_eq!(next(HIDDEN, View::Behind), View::Behind);
    }
}
