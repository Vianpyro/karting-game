//! The race seen behind the menu. Nobody plays it, so nothing that follows a real one knows it.

use std::hash::{BuildHasher, RandomState};
use std::sync::Arc;

use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on};
use director::{Director, Shot};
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
        work: Task<Result<(Arc<Road>, Take), TrackError>>,
    },
    Running(Box<Running>),
    /// No race can be driven on this track. Whoever starts one is told why.
    Unusable(Arc<str>),
}

pub(crate) struct Running {
    source: Arc<str>,
    road: Arc<Road>,
    take: Take,
    /// Shown from the first cut after this one ends.
    next: Task<Take>,
    cuts: u32,
}

pub(crate) struct Road {
    track: Arc<Track>,
    space: Space,
}

/// One race, and how it is shown.
pub(crate) struct Take {
    demo: director::Demo,
    previous: Race,
    director: Director,
    shot: Shot,
}

impl Road {
    fn is_clear(&self, from: Vec3, to: Vec3) -> bool {
        let away = to - from;
        let reach = away.length();
        self.space
            .hit(from, away.normalize_or(Vec3::Y), reach)
            .is_none()
    }
}

impl Take {
    fn drawn(road: &Road, seed: u16) -> Self {
        let mut demo = director::Demo::drawn(road.track.clone(), seed);
        let mut director = Director::new(Vec::new());
        let mut events = Vec::new();
        loop {
            let previous = demo.race().clone();
            events.clear();
            events.extend(demo.step());
            let shot = director.watch(demo.race(), &events, |from, to| road.is_clear(from, to));
            if let Some(shot) = shot {
                return Self {
                    demo,
                    previous,
                    director,
                    shot,
                };
            }
        }
    }

    fn is_over(&self) -> bool {
        let mut karts = self.demo.race().karts();
        karts.any(|(_, kart)| kart.finished().is_some())
    }
}

impl Running {
    fn draw(road: &Arc<Road>, seeds: &mut Seeds) -> Task<Take> {
        let (road, seed) = (road.clone(), seeds.draw());
        AsyncComputeTaskPool::get_or_init(default).spawn(async move { Take::drawn(&road, seed) })
    }

    pub(super) fn step(&mut self, seeds: &mut Seeds) {
        let take = &mut self.take;
        take.previous.clone_from(take.demo.race());
        let events = take.demo.step();
        let road = &self.road;
        let is_clear = |from, to| road.is_clear(from, to);
        let shot = take.director.watch(take.demo.race(), &events, is_clear);
        self.show(shot);
        if take_ends(&self.take, shot) && self.next.is_finished() {
            let next = Self::draw(&self.road, seeds);
            self.take = block_on(std::mem::replace(&mut self.next, next));
            self.cuts += 1;
        }
    }

    /// Shows something else at once, for another tile.
    pub(super) fn cut(&mut self) {
        let take = &mut self.take;
        take.director.cut();
        let road = &self.road;
        let is_clear = |from, to| road.is_clear(from, to);
        let shot = take.director.watch(take.demo.race(), &[], is_clear);
        self.show(shot);
    }

    fn show(&mut self, shot: Option<Shot>) {
        let Some(shot) = shot else { return };
        let last = self.take.shot;
        if (shot.kart, shot.view, shot.since) != (last.kart, last.view, last.since) {
            self.cuts += 1;
        }
        self.take.shot = shot;
    }

    pub(crate) fn race(&self) -> &Race {
        self.take.demo.race()
    }

    pub(super) fn kart(&self) -> KartId {
        self.take.shot.kart
    }

    /// Changes each time that the camera jumps.
    pub(super) fn cuts(&self) -> u32 {
        self.cuts
    }

    /// As in [`crate::race::Driving::between`].
    pub(crate) fn between(&self, t: f32) -> Vec<(KartId, &Kart, Body)> {
        let pairs = self.take.previous.karts().zip(self.race().karts());
        pairs
            .map(|((_, from), (id, to))| (id, to, from.body().towards(to.body(), t)))
            .collect()
    }
}

/// Whether the shot that begins is the first one since a kart finished.
fn take_ends(take: &Take, shot: Option<Shot>) -> bool {
    shot.is_some_and(|shot| shot.since == take.demo.race().tick()) && take.is_over()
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
                let take = Take::drawn(&road, seed);
                Ok((road, take))
            };
            let work = AsyncComputeTaskPool::get_or_init(default).spawn(draw);
            *self = Self::Drawing { source, work };
        }
        *self = match std::mem::take(self) {
            Self::Drawing { source, work } if work.is_finished() => match block_on(work) {
                Ok((road, take)) => Self::Running(Box::new(Running {
                    next: Running::draw(&road, seeds),
                    source,
                    road,
                    take,
                    cuts: 0,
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
mod tests {
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    const HOUSE: &str = include_str!("../../../../tracks/house.toml");

    fn asked(track: &str) -> Demo {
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
    fn another_race_follows_at_the_first_cut_after_the_finish() {
        let (mut demo, mut seeds) = (asked(HOUSE), Seeds(5));
        let running = demo.running_mut().unwrap();
        while !running.next.is_finished() {
            thread::sleep(Duration::from_millis(1));
        }
        let mut cuts = 0;
        loop {
            let was_over = running.take.is_over();
            let (before, last) = (running.race().tick(), running.cuts());
            running.step(&mut seeds);
            cuts += u32::from(running.cuts() > last);
            if running.race().tick() < before {
                assert!(was_over || cuts > 0);
                assert!(!running.take.is_over());
                break;
            }
            let has_cut = running.cuts() > last;
            assert!(
                !(was_over && has_cut),
                "a cut stayed on a race that is over"
            );
        }
        assert!(cuts > 10, "{cuts}");
    }

    #[test]
    fn another_tile_shows_another_kart() {
        let mut demo = asked(HOUSE);
        let running = demo.running_mut().unwrap();
        for _ in 0..600 {
            running.step(&mut Seeds(5));
        }
        let (kart, cuts) = (running.kart(), running.cuts());
        running.cut();
        assert_ne!(running.kart(), kart);
        assert_eq!(running.cuts(), cuts + 1);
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
