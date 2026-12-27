//! Times of the last frames, and what they were spent on.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use bevy::prelude::Resource;

/// Ten seconds at 360 frames per second.
const FRAMES: usize = 3600;
const SLOW_KEPT: usize = 20;

/// The parts of a frame, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Events of the window, devices and changes of screen.
    Before,
    /// Ticks of the race.
    Simulation,
    /// Cameras, texts and windows.
    Game,
    /// Placing objects and texts, and what is hidden.
    After,
    /// Copying to the drawing side, and waiting for it.
    Drawing,
}

impl Phase {
    pub const ALL: [Self; 5] = [
        Self::Before,
        Self::Simulation,
        Self::Game,
        Self::After,
        Self::Drawing,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Before => "Entrées",
            Self::Simulation => "Simulation",
            Self::Game => "Jeu",
            Self::After => "Mise en page",
            Self::Drawing => "Dessin et attente",
        }
    }
}

/// In milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub total: f32,
    pub phases: [f32; Phase::ALL.len()],
    /// Spent by the debug mode, inside the phases.
    pub debug: f32,
    pub ticks: u32,
}

impl Frame {
    pub fn longest(&self) -> Phase {
        let longest = |a: &Phase, b: &Phase| {
            let time = |p: &Phase| self.phases[*p as usize];
            time(a).total_cmp(&time(b))
        };
        let found = Phase::ALL.into_iter().max_by(longest);
        found.unwrap_or(Phase::Drawing)
    }
}

/// In milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Summary {
    pub average: f32,
    pub median: f32,
    /// One frame in a hundred is slower.
    pub slowest_1: f32,
    /// One frame in a thousand is slower.
    pub slowest_01: f32,
    pub longest: f32,
    pub debug: f32,
    pub phases: [f32; Phase::ALL.len()],
    pub ticks: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slow {
    /// Seconds since the game started.
    pub at: f32,
    pub frame: Frame,
}

#[derive(Debug, Default, Resource)]
pub struct Metrics {
    frames: VecDeque<Frame>,
    slow: VecDeque<Slow>,
    pub slow_count: u32,
    /// Seconds of race the computer had no time for.
    pub dropped: f32,
}

impl Metrics {
    /// `budget` is the time a frame should take.
    pub fn add(&mut self, at: f32, frame: Frame, budget: f32) {
        if self.frames.len() == FRAMES {
            self.frames.pop_front();
        }
        self.frames.push_back(frame);
        if frame.total > budget {
            self.slow_count += 1;
            if self.slow.len() == SLOW_KEPT {
                self.slow.pop_front();
            }
            self.slow.push_back(Slow { at, frame });
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn last(&self) -> Option<&Frame> {
        self.frames.back()
    }

    pub fn frames(&self) -> impl ExactSizeIterator<Item = &Frame> {
        self.frames.iter()
    }

    /// From the latest.
    pub fn slow(&self) -> impl Iterator<Item = &Slow> {
        self.slow.iter().rev()
    }

    /// None before the first frame.
    pub fn summary(&self) -> Option<Summary> {
        let mut times: Vec<f32> = self.frames.iter().map(|f| f.total).collect();
        times.sort_by(f32::total_cmp);
        let longest = *times.last()?;
        let at = |share: f32| times[((times.len() - 1) as f32 * share).round() as usize];
        let average = |value: &dyn Fn(&Frame) -> f32| {
            self.frames.iter().map(value).sum::<f32>() / times.len() as f32
        };
        Some(Summary {
            average: average(&|f| f.total),
            median: at(0.5),
            slowest_1: at(0.99),
            slowest_01: at(0.999),
            longest,
            debug: average(&|f| f.debug),
            phases: Phase::ALL.map(|p| average(&|f| f.phases[p as usize])),
            ticks: average(&|f| f.ticks as f32),
        })
    }
}

/// Frames per second, in and out of a race.
#[derive(Debug, Default, Resource)]
pub struct FrameRate {
    since: f32,
    frames: u32,
    last: Option<f32>,
}

impl FrameRate {
    /// Seconds counted before the number changes, so that it can be read.
    const PERIOD: f32 = 0.5;

    /// `now` is in seconds.
    pub fn add(&mut self, now: f32) {
        self.frames += 1;
        let time = now - self.since;
        if time >= Self::PERIOD {
            self.last = Some(self.frames as f32 / time);
            (self.since, self.frames) = (now, 0);
        }
    }

    /// None before the first half second.
    pub fn get(&self) -> Option<f32> {
        self.last
    }
}

/// Follows a frame from one phase to the next.
#[derive(Debug, Default, Resource)]
pub struct Stopwatch {
    started: Option<Instant>,
    marks: [Option<Instant>; Phase::ALL.len()],
    ticks: u32,
}

impl Stopwatch {
    /// Ends the previous frame, and gives it unless it is the first.
    pub fn start(&mut self, now: Instant, debug: Duration) -> Option<Frame> {
        let started = self.started.replace(now);
        let marks = std::mem::take(&mut self.marks);
        let ticks = std::mem::take(&mut self.ticks);
        let mut from = started?;
        let total = milliseconds(now - from);
        let phases = Phase::ALL.map(|phase| {
            let end = match phase {
                Phase::Drawing => now,
                _ => marks[phase as usize].unwrap_or(from),
            };
            milliseconds(end.saturating_duration_since(std::mem::replace(&mut from, end)))
        });
        Some(Frame {
            total,
            phases,
            debug: milliseconds(debug),
            ticks,
        })
    }

    pub fn end(&mut self, phase: Phase, now: Instant) {
        self.marks[phase as usize] = Some(now);
    }

    pub fn tick(&mut self) {
        self.ticks += 1;
    }
}

fn milliseconds(time: Duration) -> f32 {
    time.as_secs_f32() * 1e3
}

/// Time spent by the debug mode itself during this frame.
#[derive(Debug, Default, Resource)]
pub struct Cost(AtomicU64);

impl Cost {
    /// Counts until the guard is dropped.
    pub fn measure(&self) -> impl Drop + '_ {
        struct Guard<'a>(&'a Cost, Instant);
        impl Drop for Guard<'_> {
            fn drop(&mut self) {
                self.0.add(self.1.elapsed());
            }
        }
        Guard(self, Instant::now())
    }

    pub fn add(&self, time: Duration) {
        let nanoseconds = time.as_nanos().try_into().unwrap_or(u64::MAX);
        self.0.fetch_add(nanoseconds, Ordering::Relaxed);
    }

    pub fn take(&self) -> Duration {
        Duration::from_nanos(self.0.swap(0, Ordering::Relaxed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_is_the_one_of_the_last_half_second() {
        let mut rate = FrameRate::default();
        (1..64).for_each(|i| rate.add(i as f32 / 128.0));
        assert_eq!(rate.get(), None);
        rate.add(0.5);
        assert_eq!(rate.get(), Some(128.0));
        (1..32).for_each(|i| rate.add(0.5 + i as f32 / 64.0));
        assert_eq!(rate.get(), Some(128.0));
        rate.add(1.0);
        assert_eq!(rate.get(), Some(64.0));
    }

    fn frame(total: f32) -> Frame {
        Frame {
            total,
            ..Frame::default()
        }
    }

    #[test]
    fn a_summary_tells_the_slowest_frames() {
        let mut metrics = Metrics::default();
        assert_eq!(metrics.summary(), None);
        for time in 1..=1001 {
            metrics.add(0.0, frame(time as f32), 990.0);
        }
        let summary = metrics.summary().unwrap_or_default();
        assert_eq!(summary.average, 501.0);
        assert_eq!(summary.median, 501.0);
        assert_eq!(summary.slowest_1, 991.0);
        assert_eq!(summary.slowest_01, 1000.0);
        assert_eq!(summary.longest, 1001.0);
        assert_eq!(metrics.slow_count, 11);
        assert_eq!(metrics.last(), Some(&frame(1001.0)));
    }

    #[test]
    fn only_the_latest_frames_are_kept() {
        let mut metrics = Metrics::default();
        for time in 0..FRAMES + 50 {
            metrics.add(time as f32, frame(time as f32), 0.5);
        }
        assert_eq!(metrics.frames().len(), FRAMES);
        assert_eq!(metrics.frames().next(), Some(&frame(50.0)));
        let slow: Vec<f32> = metrics.slow().map(|s| s.at).collect();
        assert_eq!(slow.len(), SLOW_KEPT);
        assert_eq!(slow[0], (FRAMES + 49) as f32);
        metrics.clear();
        assert_eq!((metrics.frames().len(), metrics.slow_count), (0, 0));
    }

    #[test]
    fn the_phases_of_a_frame_add_up() {
        let mut watch = Stopwatch::default();
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(watch.start(start, Duration::ZERO), None);
        watch.end(Phase::Before, at(1));
        watch.end(Phase::Simulation, at(3));
        watch.tick();
        watch.tick();
        watch.end(Phase::Game, at(6));
        watch.end(Phase::After, at(10));
        let whole = watch
            .start(at(20), Duration::from_micros(500))
            .unwrap_or_default();
        assert_eq!((whole.total, whole.debug, whole.ticks), (20.0, 0.5, 2));
        for (phase, expected) in whole.phases.into_iter().zip([1.0, 2.0, 3.0, 4.0, 10.0]) {
            assert!((phase - expected).abs() < 1e-3, "{phase} {expected}");
        }
        assert_eq!(whole.longest(), Phase::Drawing);

        watch.end(Phase::Game, at(27));
        let partial = watch.start(at(30), Duration::ZERO).unwrap_or_default();
        for (phase, expected) in partial.phases.into_iter().zip([0.0, 0.0, 7.0, 0.0, 3.0]) {
            assert!((phase - expected).abs() < 1e-3, "{phase} {expected}");
        }
        assert_eq!((partial.longest(), partial.ticks), (Phase::Game, 0));
    }

    #[test]
    fn costs_add_up_until_they_are_taken() {
        let cost = Cost::default();
        cost.add(Duration::from_micros(20));
        cost.add(Duration::from_micros(30));
        assert_eq!(cost.take(), Duration::from_micros(50));
        assert_eq!(cost.take(), Duration::ZERO);
        {
            let _guard = cost.measure();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(cost.take() >= Duration::from_millis(2));
    }

    #[test]
    fn every_phase_has_its_own_name() {
        for (index, phase) in Phase::ALL.into_iter().enumerate() {
            assert_eq!(phase as usize, index);
            assert!(!Phase::ALL[..index].iter().any(|p| p.name() == phase.name()));
        }
    }
}
