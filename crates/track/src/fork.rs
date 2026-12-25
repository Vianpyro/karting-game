//! A second road that leaves the lap and joins it again further on.

use std::f32::consts::FRAC_PI_2;
use std::ops::RangeInclusive;

use glam::{Vec3, Vec3Swizzles};

use crate::definition::{self, Visibility};
use crate::road::{Curve, Station};
use crate::track::{
    BRIDGE_CLEARANCE, COARSE, Place, SPACING, Sample, Track, TrackError, Way, are_clear, clearance,
    nearest, orient, turns_too_tight,
};
use crate::{VERGE, track};

pub(crate) const POINTS: RangeInclusive<usize> = 1..=64;
/// The lap may come a little closer than the point of it that is level with the fork.
const MARGIN: f32 = 0.5;
/// Over which a road that is clear of the lap goes from its surface to its own height and banking.
const RAMP: f32 = 12.0;

#[derive(Clone, Debug)]
pub(crate) struct Fork {
    pub(crate) samples: Vec<Sample>,
    pub(crate) visibility: Visibility,
    /// What each sample is worth along the lap. Always increases.
    worth: Vec<f32>,
    /// The first and the last sample whose ground is clear of the lap.
    clear: [usize; 2],
    spacing: f32,
}

impl Fork {
    pub(crate) fn new(from: &definition::Fork, lap: &Track) -> Result<Self, TrackError> {
        let (leaves, joins) = (from.leaves, from.joins);
        let within = leaves > 0.0 && leaves < joins && joins < lap.length();
        if !within {
            return Err(TrackError::ForkEnds);
        }
        let ends = [lap.at(leaves), lap.at(joins)];
        track::check_points(&from.points, &POINTS)?;
        let mut stations: Vec<_> = from.points.iter().map(Station::from).collect();
        let end = |index: usize, beside: Station| Station {
            at: ends[index].position,
            bank: (-ends[index].right.y).asin(),
            ..beside
        };
        stations.insert(0, end(0, stations[0]));
        stations.push(end(1, stations[stations.len() - 1]));
        let too_close = |pair: &[Station]| pair[0].at.distance(pair[1].at) < track::MIN_POINT_GAP;
        if let Some(i) = stations.windows(2).position(too_close) {
            return Err(TrackError::PointsTooClose(i));
        }
        let curve = Curve::between(ends.map(|end| (end.position, end.forward)), stations);
        if curve.length > *track::LENGTHS.end() {
            return Err(TrackError::Length(curve.length));
        }
        let count = (curve.length / SPACING).ceil() as usize;
        let mut stations = curve.resample(count, count + 1);
        let spacing = curve.length / count as f32;
        lay_on(lap, leaves, spacing, &mut stations, 0..=count);
        lay_on(lap, joins, spacing, &mut stations, (0..=count).rev());
        let along = |i: usize| i as f32 / count as f32 * curve.length;
        let samples = orient(
            &stations,
            |i| match i {
                0 => ends[0].forward,
                _ if i == count => ends[1].forward,
                _ => stations[i + 1].at - stations[i - 1].at,
            },
            along,
        )?;
        if let Some(i) = turns_too_tight(&samples, track::TURN_REACH..count + 1 - track::TURN_REACH)
        {
            return Err(TrackError::TurnTooTight(along(i)));
        }

        // Followed from each end, where the lap is known to be.
        let mut worth = vec![0.0; count + 1];
        let mut follow = |indices: &mut dyn Iterator<Item = usize>, end: f32| {
            let mut near = end;
            for i in indices {
                let place = lap.place_on_lap(samples[i].position, near);
                near = place.distance;
                worth[i] = near;
                let (road, under) = (&samples[i], lap.at(near));
                let gap = road.position.xz().distance(under.position.xz());
                if gap >= clearance(road, &under) + MARGIN
                    || (road.position.y - under.position.y).abs() >= BRIDGE_CLEARANCE
                {
                    return Some(i);
                }
            }
            None
        };
        let first = follow(&mut (0..=count), leaves);
        let last = follow(&mut (0..=count).rev(), joins);
        let (Some(first), Some(last)) = (first, last) else {
            return Err(TrackError::ForkStays);
        };
        if first >= last {
            return Err(TrackError::ForkStays);
        }
        let (start, end) = (worth[first], worth[last]);
        for (i, worth) in worth[first..last].iter_mut().enumerate() {
            *worth = start + (end - start) * i as f32 / (last - first) as f32;
        }
        if let Some(i) = worth.windows(2).position(|pair| pair[0] >= pair[1]) {
            return Err(TrackError::ForkGoesBack(along(i)));
        }

        let fork = Self {
            samples,
            visibility: from.visibility,
            worth,
            clear: [first, last],
            spacing,
        };
        fork.check_crossings(lap)?;
        Ok(fork)
    }

    /// From its own start, in metres.
    pub(crate) fn along(&self, metres: f32) -> Option<Sample> {
        let length = self.spacing * (self.samples.len() - 1) as f32;
        (0.0..length).contains(&metres).then(|| {
            let position = metres / self.spacing;
            self.between(position as usize, position.fract())
        })
    }

    pub(crate) fn at(&self, distance: f32) -> Sample {
        let index = self.index(distance);
        let (from, to) = (self.worth[index], self.worth[index + 1]);
        self.between(index, ((distance - from) / (to - from)).clamp(0.0, 1.0))
    }

    /// None beyond its ends, where only the lap goes on.
    pub(crate) fn place(&self, way: Way, point: Vec3, near: f32) -> Option<Place> {
        let reach = (track::SEARCH / self.spacing) as usize;
        let (index, last) = (self.index(near), self.samples.len() - 1);
        let searched = index.saturating_sub(reach)..(index + reach).min(last);
        let (index, t) = nearest(point, searched, |i| self.samples[i].position);
        if (index == 0 && t <= 0.0) || (index + 1 == last && t >= 1.0) {
            return None;
        }
        let distance = self.worth[index] + (self.worth[index + 1] - self.worth[index]) * t;
        Some(Place::on(&self.between(index, t), way, distance, point))
    }

    /// Where a kart can go from the lap to this road, then from this road to the lap.
    pub(crate) fn openings(&self) -> [RangeInclusive<f32>; 2] {
        let [first, last] = self.clear.map(|i| self.worth[i]);
        [
            self.worth[0]..=first,
            last..=self.worth[self.worth.len() - 1],
        ]
    }

    pub(crate) fn is_open_at(&self, distance: f32) -> bool {
        self.openings().iter().any(|o| o.contains(&distance))
    }

    fn index(&self, distance: f32) -> usize {
        let after = self.worth.partition_point(|worth| *worth <= distance);
        after.clamp(1, self.worth.len() - 1) - 1
    }

    fn between(&self, index: usize, t: f32) -> Sample {
        self.samples[index].towards(&self.samples[index + 1], t)
    }

    fn check_crossings(&self, lap: &Track) -> Result<(), TrackError> {
        let [first, last] = self.clear;
        for (i, road) in self.samples.iter().enumerate().step_by(COARSE) {
            let worth = self.worth[i];
            for (other, sample) in lap.samples().iter().enumerate().step_by(COARSE) {
                let distance = other as f32 * lap.spacing();
                let apart = (distance - worth).abs();
                let is_beside = !(first..=last).contains(&i)
                    && apart.min(lap.length() - apart) <= clearance(road, sample) * FRAC_PI_2;
                if !is_beside && !are_clear(road, sample) {
                    return Err(TrackError::TouchesItself(worth, distance));
                }
            }
            for (other, sample) in self.samples.iter().enumerate().skip(i).step_by(COARSE) {
                let apart = (other - i) as f32 * self.spacing;
                if apart > clearance(road, sample) * FRAC_PI_2 && !are_clear(road, sample) {
                    return Err(TrackError::TouchesItself(worth, self.worth[other]));
                }
            }
        }
        Ok(())
    }

    /// Where this fork touches another one.
    pub(crate) fn touches(&self, other: &Self) -> Option<TrackError> {
        let coarse = |fork: &Self| (0..fork.samples.len()).step_by(COARSE);
        coarse(self).find_map(|i| {
            let j = coarse(other).find(|j| !are_clear(&self.samples[i], &other.samples[*j]))?;
            Some(TrackError::TouchesItself(self.worth[i], other.worth[j]))
        })
    }
}

/// Gives a road the surface of the lap while they overlap, from one end, so that a kart goes from one
/// to the other without a step.
fn lay_on(
    lap: &Track,
    end: f32,
    spacing: f32,
    road: &mut [Station],
    from_end: impl Iterator<Item = usize>,
) {
    let mut near = end;
    let mut since = 0.0;
    for i in from_end {
        let next = (i + 1).min(road.len() - 1);
        let ahead = road[next].at - road[next - 1].at;
        let station = &mut road[i];
        let place = lap.place_on_lap(station.at, near);
        near = place.distance;
        let under = lap.at(near);
        if place.offset.abs() > under.half_width + VERGE + station.half_width {
            since += spacing;
        }
        if since >= RAMP {
            return;
        }
        let t = since / RAMP;
        let own = t * t * (3.0 - 2.0 * t);
        let up = under.up();
        // Of the plane of the lap, straight above or below the station, and across the road.
        let height = (under.position - station.at).dot(up) / up.y;
        let across = ahead.with_y(0.0).cross(Vec3::Y).normalize_or_zero();
        let bank = (up.dot(across) / up.y).atan();
        station.at.y += height * (1.0 - own);
        station.bank = bank + (station.bank - bank) * own;
    }
}
