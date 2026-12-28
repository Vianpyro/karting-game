use std::cmp::Ordering;
use std::sync::Arc;

use glam::Vec3;
use input::DriveInput;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use track::{GRID_PLACES, Track};

use crate::chassis::Chassis;
use crate::entrant::Grid;
use crate::event::{Event, KartEvent};
use crate::fingerprint::{Digest, Fingerprint};
use crate::kart::{Kart, Moment};
use crate::snapshot::{Snapshot, SnapshotError};
use crate::time::Tick;
use crate::tuning::{COUNTDOWN, KART_RADIUS, Tuning};
use crate::wheels::{Forces, Turning};

pub const LAPS: i32 = 3;

const START: Tick = Tick(0).after(COUNTDOWN);

/// From one kart to a full grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u8", into = "u8")]
pub struct GridSize(usize);

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
#[error("a grid has from 1 to {GRID_PLACES} karts")]
pub struct GridSizeError;

impl TryFrom<u8> for GridSize {
    type Error = GridSizeError;

    fn try_from(karts: u8) -> Result<Self, GridSizeError> {
        Self::new(karts.into()).ok_or(GridSizeError)
    }
}

impl From<GridSize> for u8 {
    fn from(grid: GridSize) -> Self {
        grid.0 as Self
    }
}

impl GridSize {
    pub const FULL: Self = Self(GRID_PLACES);

    pub fn new(karts: usize) -> Option<Self> {
        (1..=GRID_PLACES).contains(&karts).then_some(Self(karts))
    }

    pub fn get(self) -> usize {
        self.0
    }

    pub fn kart(self, index: usize) -> Option<KartId> {
        (index < self.0).then_some(KartId(index))
    }

    pub fn karts(self) -> impl Iterator<Item = KartId> {
        (0..self.0).map(KartId)
    }
}

/// Its place on the grid at the start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KartId(usize);

impl KartId {
    pub fn index(self) -> usize {
        self.0
    }
}

#[derive(Clone, Debug)]
pub struct Race {
    track: Arc<Track>,
    grid: Grid,
    /// Before the character of each vehicle.
    tuning: Tuning,
    /// What each kart drives with.
    suited: Vec<Tuning>,
    tick: Tick,
    karts: Vec<Kart>,
}

impl Race {
    pub fn new(track: Arc<Track>, grid: impl Into<Grid>, tuning: Tuning) -> Self {
        let grid = grid.into();
        let karts = track.grid()[..grid.size().0]
            .iter()
            .map(|spot| Kart::on_grid(spot, &track))
            .collect();
        Self {
            track,
            suited: suited(&grid, &tuning),
            grid,
            tuning,
            tick: Tick::default(),
            karts,
        }
    }

    /// The same track, grid and tuning, from the countdown.
    pub fn again(&self) -> Self {
        self.with(self.grid.clone())
    }

    /// As [`Self::again`], with other entrants.
    pub fn with(&self, grid: Grid) -> Self {
        Self::new(self.track.clone(), grid, self.tuning)
    }

    /// Asks for the input of each kart, then moves them all by one tick. A kart that has finished
    /// is not asked, and coasts.
    pub fn step(&mut self, mut input: impl FnMut(KartId) -> DriveInput) -> Vec<Event> {
        let mut events = Vec::new();
        for (index, (kart, tuning)) in self.karts.iter_mut().zip(&self.suited).enumerate() {
            let id = KartId(index);
            let moment = Moment {
                track: &self.track,
                tuning,
                chassis: &Chassis::COMMON,
                start: START,
                now: self.tick,
            };
            let input = match kart.finished {
                Some(_) => DriveInput::default(),
                None => input(id),
            };
            kart.step(input, moment, &mut |event| {
                events.push(Event::Kart(id, event));
            });
        }
        collide(&mut self.karts, self.tuning.bounce, &mut events);
        self.tick.0 += 1;
        for (index, kart) in self.karts.iter_mut().enumerate() {
            if kart.finished.is_none() && kart.progress().laps >= LAPS {
                kart.finished = Some(self.tick);
                events.push(Event::Kart(KartId(index), KartEvent::Finished));
            }
        }
        events
    }

    /// What will move a kart during the next tick with this input. None when it is not on the
    /// road.
    pub fn forces(&self, id: KartId, input: DriveInput) -> Option<Forces> {
        let kart = self.kart(id)?;
        let input = match kart.finished {
            Some(_) => DriveInput::default(),
            None => input,
        };
        kart.forces(
            input,
            Moment {
                track: &self.track,
                tuning: self.tuning_of(id),
                chassis: self.chassis_of(id),
                start: START,
                now: self.tick,
            },
        )
    }

    /// Drives on with other values.
    pub fn retune(&mut self, tuning: Tuning) {
        self.suited = suited(&self.grid, &tuning);
        self.tuning = tuning;
    }

    /// Puts a kart at rest on the middle of the road, this far from the start line.
    pub fn place(&mut self, id: KartId, distance: f32) {
        if let Some(kart) = self.karts.get_mut(id.0) {
            kart.place(distance, &self.track);
        }
    }

    /// Gives a kart back the state it had earlier in this race.
    pub fn put_back(&mut self, id: KartId, earlier: Kart) {
        if let Some(kart) = self.karts.get_mut(id.0) {
            *kart = earlier;
        }
    }

    /// The state of this tick, to be given to another copy of the race.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            tick: self.tick,
            karts: self.karts.clone(),
        }
    }

    /// Goes to the state of another copy of this race.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Result<(), SnapshotError> {
        snapshot.check(self.grid(), &self.track)?;
        self.tick = snapshot.tick;
        self.karts.clone_from(&snapshot.karts);
        Ok(())
    }

    /// The one that every vehicle starts from.
    pub fn tuning(&self) -> &Tuning {
        &self.tuning
    }

    /// The one that a kart drives with.
    pub fn tuning_of(&self, id: KartId) -> &Tuning {
        self.suited.get(id.0).unwrap_or(&self.tuning)
    }

    pub fn chassis_of(&self, _: KartId) -> &Chassis {
        &Chassis::COMMON
    }

    /// How fast a kart can turn at this speed.
    pub fn turning(&self, id: KartId, speed: f32) -> Turning {
        Turning::of(speed, self.chassis_of(id), self.tuning_of(id))
    }

    pub fn grid(&self) -> GridSize {
        self.grid.size()
    }

    pub fn entrants(&self) -> &Grid {
        &self.grid
    }

    pub fn kart(&self, id: KartId) -> Option<&Kart> {
        self.karts.get(id.0)
    }

    pub fn track(&self) -> &Track {
        &self.track
    }

    pub fn tick(&self) -> Tick {
        self.tick
    }

    /// Seconds since the start, negative during the countdown.
    pub fn clock(&self) -> f32 {
        self.tick.seconds_since(START)
    }

    /// Seconds a kart took to finish.
    pub fn time_of(&self, kart: &Kart) -> Option<f32> {
        kart.finished().map(|at| at.seconds_since(START))
    }

    pub fn fingerprint(&self) -> Fingerprint {
        let mut digest = Digest::new();
        digest.word(self.tick.0);
        for kart in &self.karts {
            kart.digest(&mut digest);
        }
        digest.finish()
    }

    pub fn karts(&self) -> impl Iterator<Item = (KartId, &Kart)> {
        self.karts.iter().enumerate().map(|(i, k)| (KartId(i), k))
    }

    /// From first to last.
    pub fn ranking(&self) -> Vec<KartId> {
        let mut ranking: Vec<_> = self.karts().collect();
        ranking.sort_by(|(_, a), (_, b)| {
            let further = || {
                let order = b.progress().partial_cmp(&a.progress());
                order.unwrap_or(Ordering::Equal)
            };
            match (a.finished(), b.finished()) {
                (Some(a), Some(b)) => a.cmp(&b).then_with(further),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => further(),
            }
        });
        ranking.into_iter().map(|(id, _)| id).collect()
    }
}

fn suited(grid: &Grid, tuning: &Tuning) -> Vec<Tuning> {
    let characters = grid.entrants().iter().map(|one| one.vehicle.character());
    characters
        .map(|character| tuning.suited(character))
        .collect()
}

/// Karts are balls of equal weight.
fn collide(karts: &mut [Kart], bounce: f32, events: &mut Vec<Event>) {
    for second in 1..karts.len() {
        let (before, rest) = karts.split_at_mut(second);
        let b = &mut rest[0];
        for (first, a) in before.iter_mut().enumerate().filter(|(_, a)| a.is_solid()) {
            let between = b.body.position - a.body.position;
            let overlap = 2.0 * KART_RADIUS - between.length();
            if overlap <= 0.0 || !b.is_solid() {
                continue;
            }
            let normal = between.normalize_or(Vec3::X);
            a.body.position -= normal * overlap / 2.0;
            b.body.position += normal * overlap / 2.0;
            let closing = (a.body.velocity - b.body.velocity).dot(normal).max(0.0);
            let push = normal * closing * (1.0 + bounce) / 2.0;
            a.body.velocity -= push;
            b.body.velocity += push;
            events.push(Event::Contact {
                karts: [KartId(first), KartId(second)],
                normal,
                speed: closing,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kart::Motion;

    /// Two karts whose centres are `between` apart, closing at 10 m/s.
    fn contact(between: Vec3) -> [Kart; 2] {
        contact_in(between, [Motion::Rolling; 2])
    }

    fn contact_in(between: Vec3, motions: [Motion; 2]) -> [Kart; 2] {
        let source = include_str!("../../../tracks/house.toml");
        let track = Track::parse(source).unwrap();
        let mut karts = [Kart::on_grid(&track.grid()[0], &track); 2];
        karts[1].body.position += between;
        karts[0].body.velocity = Vec3::X * 7.0;
        karts[1].body.velocity = Vec3::X * -3.0;
        karts[0].motion = motions[0];
        karts[1].motion = motions[1];
        collide(&mut karts, 0.5, &mut Vec::new());
        karts
    }

    #[test]
    fn a_grid_travels_as_its_number_of_karts() {
        for karts in 1..=GRID_PLACES as u8 {
            assert_eq!(GridSize::try_from(karts).map(u8::from), Ok(karts));
        }
        for karts in [0, 11] {
            assert_eq!(GridSize::try_from(karts), Err(GridSizeError));
        }
    }

    #[test]
    fn a_contact_separates_and_bounces() {
        let [a, b] = contact(Vec3::X);
        assert!((b.body.position - a.body.position).distance(Vec3::X * 1.6) < 1e-4);
        assert!(a.body.velocity.distance(Vec3::X * -0.5) < 1e-4);
        assert!(b.body.velocity.distance(Vec3::X * 4.5) < 1e-4);
        let middle = (a.body.position + b.body.position) / 2.0;
        let start = contact(Vec3::X * 5.0)[0].body.position;
        assert!(middle.distance(start + Vec3::X * 0.5) < 1e-4);
    }

    #[test]
    fn karts_side_by_side_or_moving_apart_keep_their_speed() {
        for between in [Vec3::X * 1.7, Vec3::NEG_X, Vec3::Z * 1.7] {
            let [a, b] = contact(between);
            assert_eq!(a.body.velocity, Vec3::X * 7.0);
            assert_eq!(b.body.velocity, Vec3::X * -3.0);
        }
    }

    #[test]
    fn karts_at_the_same_point_are_separated() {
        let [a, b] = contact(Vec3::ZERO);
        assert!(b.body.position.x - a.body.position.x > 1.59);
    }

    #[test]
    fn a_returning_kart_cannot_be_hit() {
        let away = Motion::Respawning {
            until: Tick::default(),
        };
        for motions in [[away, Motion::Rolling], [Motion::Rolling, away]] {
            let [a, b] = contact_in(Vec3::X, motions);
            assert_eq!(b.body.position - a.body.position, Vec3::X);
            assert_eq!(a.body.velocity, Vec3::X * 7.0);
        }
    }
}
