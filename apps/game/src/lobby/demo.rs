//! The race seen behind the menu. Nobody plays it, so nothing that follows a real one knows it.

use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on};
use director::{Film, Shot};
use sim::{Body, Kart, KartId, Race};
use sound::Space;
use track::{Track, TrackError};

/// Draws the races. Only tests choose the first one.
#[derive(Clone, Copy, Debug, Resource)]
pub(crate) struct Seeds(pub(crate) u16);

impl Default for Seeds {
    fn default() -> Self {
        Self(RandomState::new().hash_one(()) as u16)
    }
}

impl Seeds {
    fn draw(&mut self) -> u16 {
        self.0 = self.0.wrapping_add(1);
        self.0
    }
}

#[derive(Default, Resource)]
pub(crate) enum Demo {
    #[default]
    Empty,
    Drawing {
        source: Arc<str>,
        work: Task<Result<(Arc<Road>, Film), TrackError>>,
    },
    Running(Box<Running>),
    /// No race can be driven on this track. Whoever starts one is told why.
    Unusable(Arc<str>),
}

pub(crate) struct Running {
    source: Arc<str>,
    road: Arc<Road>,
    film: Film,
    /// Never driven.
    at_rest: Race,
    /// Shown from the first cut after this one ends.
    next: Task<Film>,
}

pub(crate) struct Road {
    track: Arc<Track>,
    space: Space,
}

impl Road {
    fn is_clear(&self, from: Vec3, to: Vec3) -> bool {
        let away = to - from;
        let reach = away.length();
        self.space
            .hit(from, away.normalize_or(Vec3::Y), reach)
            .is_none()
    }

    fn film(&self, seed: u16) -> Film {
        Film::new(self.track.clone(), seed, |from, to| self.is_clear(from, to))
    }
}

impl Running {
    fn draw(road: &Arc<Road>, seeds: &mut Seeds) -> Task<Film> {
        let (road, seed) = (road.clone(), seeds.draw());
        AsyncComputeTaskPool::get_or_init(default).spawn(async move { road.film(seed) })
    }

    pub(super) fn step(&mut self, seeds: &mut Seeds) {
        let road = &self.road;
        self.film.step(|from, to| road.is_clear(from, to));
        if self.has_just_cut() && self.is_over() && self.next.is_finished() {
            let next = Self::draw(&self.road, seeds);
            self.film = block_on(std::mem::replace(&mut self.next, next));
        }
    }

    fn is_over(&self) -> bool {
        let mut karts = self.race().karts();
        karts.any(|(_, kart)| kart.finished().is_some())
    }

    fn has_just_cut(&self) -> bool {
        self.shot().since == self.race().tick()
    }

    /// Shows something else at once, for another tile.
    pub(super) fn cut(&mut self) {
        if !self.has_just_cut() {
            let road = &self.road;
            self.film.cut(|from, to| road.is_clear(from, to));
        }
    }

    pub(crate) fn race(&self) -> &Race {
        self.film.race()
    }

    /// The track file.
    pub(super) fn source(&self) -> &Arc<str> {
        &self.source
    }

    pub(crate) fn at_rest(&self) -> &Race {
        &self.at_rest
    }

    /// Whether nothing of the scenery is between these points.
    pub(super) fn is_clear(&self, from: Vec3, to: Vec3) -> bool {
        self.road.is_clear(from, to)
    }

    pub(super) fn shot(&self) -> Shot {
        self.film.shot()
    }

    /// As in [`crate::race::Driving::between`].
    pub(crate) fn between(&self, t: f32) -> Vec<(KartId, &Kart, Body)> {
        let pairs = self.film.previous().karts().zip(self.race().karts());
        pairs
            .map(|((_, from), (id, to))| (id, to, from.body().towards(to.body(), t)))
            .collect()
    }
}

impl Demo {
    pub(crate) fn running(&self) -> Option<&Running> {
        match self {
            Self::Running(running) => Some(running),
            Self::Empty | Self::Drawing { .. } | Self::Unusable(_) => None,
        }
    }

    pub(super) fn running_mut(&mut self) -> Option<&mut Running> {
        match self {
            Self::Running(running) => Some(running),
            Self::Empty | Self::Drawing { .. } | Self::Unusable(_) => None,
        }
    }

    fn source(&self) -> Option<&str> {
        match self {
            Self::Empty => None,
            Self::Drawing { source, .. } | Self::Unusable(source) => Some(source),
            Self::Running(running) => Some(&running.source),
        }
    }

    /// Has a race on this track, now or soon.
    pub(super) fn ask(&mut self, track: &str, seeds: &mut Seeds) {
        if self.source() != Some(track) {
            let source: Arc<str> = track.into();
            let (file, seed) = (source.clone(), seeds.draw());
            let draw = async move {
                let track = Arc::new(Track::parse(&file)?);
                let space = Space::new(shapes::solids(&track));
                let road = Arc::new(Road { track, space });
                let film = road.film(seed);
                Ok((road, film))
            };
            let work = AsyncComputeTaskPool::get_or_init(default).spawn(draw);
            *self = Self::Drawing { source, work };
        }
        *self = match std::mem::take(self) {
            Self::Drawing { source, work } if work.is_finished() => match block_on(work) {
                Ok((road, film)) => Self::Running(Box::new(Running {
                    next: Running::draw(&road, seeds),
                    source,
                    road,
                    at_rest: film.race().again(),
                    film,
                })),
                Err(e) => {
                    error!("no race can be shown on the track: {e}");
                    Self::Unusable(source)
                }
            },
            other => other,
        };
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub(crate) mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    pub(crate) const HOUSE: &str = include_str!("../../../../tracks/house.toml");

    pub(crate) fn asked(track: &str) -> Demo {
        let (mut demo, mut seeds) = (Demo::default(), Seeds(1));
        let start = Instant::now();
        loop {
            demo.ask(track, &mut seeds);
            if !matches!(demo, Demo::Drawing { .. }) {
                return demo;
            }
            assert!(
                start.elapsed() < Duration::from_secs(60),
                "nothing is drawn"
            );
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn each_race_is_drawn_from_another_number() {
        let mut seeds = Seeds(7);
        assert_eq!([(); 3].map(|()| seeds.draw()), [8, 9, 10]);
    }

    #[test]
    fn the_scenery_stands_in_the_way() {
        let demo = asked(HOUSE);
        let road = &demo.running().unwrap().road;
        let at = |y| Vec3::new(40.0, y, 30.0);
        assert!(road.is_clear(at(60.0), at(20.0)));
        assert!(!road.is_clear(at(60.0), at(shapes::FLOOR - 0.5)));
        assert!(road.is_clear(at(60.0), at(60.0)));
    }

    #[test]
    fn another_race_follows_at_the_first_cut_after_the_finish() {
        let (mut demo, mut seeds) = (asked(HOUSE), Seeds(5));
        let running = demo.running_mut().unwrap();
        while !running.next.is_finished() {
            thread::sleep(Duration::from_millis(1));
        }
        let mut cuts = 0;
        loop {
            let was_over = running.is_over();
            let before = running.race().tick();
            running.step(&mut seeds);
            if running.race().tick() < before {
                assert!(!running.is_over());
                break;
            }
            cuts += u32::from(running.has_just_cut());
            assert!(
                !(was_over && running.has_just_cut()),
                "a cut stayed on a race that is over"
            );
        }
        assert!(cuts > 10, "{cuts}");
    }

    #[test]
    fn another_tile_shows_another_shot_unless_this_one_only_begins() {
        let mut demo = asked(HOUSE);
        let running = demo.running_mut().unwrap();
        let first = running.shot();
        running.cut();
        assert_eq!(running.shot(), first);
        running.step(&mut Seeds(5));
        running.cut();
        let next = running.shot();
        assert_ne!((next.kart, next.view), (first.kart, first.view));
    }

    #[test]
    fn a_track_that_cannot_be_read_is_asked_once() {
        let mut demo = asked("nothing");
        assert!(demo.running().is_none());
        demo.ask("nothing", &mut Seeds(1));
        assert!(matches!(demo, Demo::Unusable(_)));
        demo.ask(HOUSE, &mut Seeds(1));
        assert!(matches!(demo, Demo::Drawing { .. }));
    }
}
