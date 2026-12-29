//! Roads of any shape, through points. Tests need circles and stadiums that no piece makes.

use std::ops::RangeInclusive;

use glam::Vec3;
use serde::Deserialize;

use crate::build::{BoostPad, ItemRow, Tunnel, Visibility, Wall};
use crate::road::{Curve, Station};
use crate::track::{Track, TrackError, Way, check_forks};

const POINTS: RangeInclusive<usize> = 4..=256;
const FORK_POINTS: RangeInclusive<usize> = 1..=64;
const COORDINATE_LIMIT: f32 = 1_000.0;
const MIN_POINT_GAP: f32 = 1.0;
const WIDTHS: RangeInclusive<f32> = 6.0..=30.0;
const MAX_BANK: f32 = 45.0;

/// Units are metres and degrees, Y is up, and distances run from the start line.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    theme: String,
    points: Vec<Point>,
    #[serde(default)]
    item_rows: Vec<ItemRow>,
    #[serde(default)]
    boost_pads: Vec<BoostPad>,
    #[serde(default)]
    forks: Vec<Fork>,
    #[serde(default)]
    tunnels: Vec<Tunnel>,
    #[serde(default)]
    walls: Vec<Wall>,
}

/// The distances of its own rows and pads run from where it leaves.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Fork {
    leaves: f32,
    joins: f32,
    #[serde(default)]
    visibility: Visibility,
    points: Vec<Point>,
    #[serde(default)]
    item_rows: Vec<ItemRow>,
    #[serde(default)]
    boost_pads: Vec<BoostPad>,
}

/// The road passes through every point in order, then returns to the first.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Point {
    at: [f32; 3],
    width: f32,
    /// Positive lowers the right side.
    #[serde(default)]
    bank: f32,
}

impl From<&Point> for Station {
    fn from(point: &Point) -> Self {
        Self {
            at: Vec3::from(point.at),
            half_width: point.width / 2.0,
            bank: point.bank.to_radians(),
        }
    }
}

impl Track {
    /// Reads the format that has points instead of pieces.
    pub fn curved(source: &str) -> Result<Self, TrackError> {
        let definition: Definition =
            toml::from_str(source).map_err(|e| TrackError::Syntax(e.message().to_owned()))?;
        let points = &definition.points;
        check_points(points, &POINTS)?;
        check_forks(definition.forks.len())?;
        if are_too_close(&points[points.len() - 1], &points[0]) {
            return Err(TrackError::PointsTooClose(points.len() - 1));
        }
        let stations: Vec<_> = points.iter().map(Station::from).collect();
        let mut track = Self::around(definition.theme, &Curve::through(&stations))?;
        track.furnish(Way::Lap, &definition.item_rows, &definition.boost_pads)?;
        for (i, fork) in definition.forks.iter().enumerate() {
            let wrong = |e| TrackError::Fork(i, Box::new(e));
            let ends = [fork.leaves, fork.joins];
            track.check_ends(ends).map_err(wrong)?;
            let curve = fork.curve(&track).map_err(wrong)?;
            let way = track.add_fork(ends, fork.visibility, &curve)?;
            track
                .furnish(way, &fork.item_rows, &fork.boost_pads)
                .map_err(wrong)?;
        }
        track.build(definition.tunnels, definition.walls)?;
        Ok(track)
    }
}

impl Fork {
    fn curve(&self, lap: &Track) -> Result<Curve, TrackError> {
        check_points(&self.points, &FORK_POINTS)?;
        let ends = [lap.at(self.leaves), lap.at(self.joins)];
        let mut stations: Vec<_> = self.points.iter().map(Station::from).collect();
        let end = |index: usize, beside: Station| Station {
            at: ends[index].position,
            bank: (-ends[index].right.y).asin(),
            ..beside
        };
        stations.insert(0, end(0, stations[0]));
        stations.push(end(1, stations[stations.len() - 1]));
        let too_close = |pair: &[Station]| pair[0].at.distance(pair[1].at) < MIN_POINT_GAP;
        if let Some(i) = stations.windows(2).position(too_close) {
            return Err(TrackError::PointsTooClose(i));
        }
        let ends = ends.map(|end| (end.position, end.forward));
        Ok(Curve::between(ends, stations))
    }
}

fn are_too_close(a: &Point, b: &Point) -> bool {
    Vec3::from(a.at).distance(Vec3::from(b.at)) < MIN_POINT_GAP
}

fn check_points(points: &[Point], count: &RangeInclusive<usize>) -> Result<(), TrackError> {
    if !count.contains(&points.len()) {
        return Err(TrackError::PointCount(points.len()));
    }
    for (i, point) in points.iter().enumerate() {
        // `contains` is false for a value that is not a number.
        let bounds = -COORDINATE_LIMIT..=COORDINATE_LIMIT;
        if !point.at.iter().all(|c| bounds.contains(c)) {
            return Err(TrackError::PointOutOfBounds(i));
        }
        if !WIDTHS.contains(&point.width) {
            return Err(TrackError::Width(i));
        }
        if !(-MAX_BANK..=MAX_BANK).contains(&point.bank) {
            return Err(TrackError::Bank(i));
        }
    }
    let too_close = points
        .windows(2)
        .position(|pair| are_too_close(&pair[0], &pair[1]));
    too_close.map_or(Ok(()), |i| Err(TrackError::PointsTooClose(i)))
}
