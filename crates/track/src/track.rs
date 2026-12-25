use glam::{Vec2, Vec3, Vec3Swizzles};
use thiserror::Error;

use crate::definition::{Definition, Point};
use crate::road::{Curve, Station};
use crate::{GRID_PLACES, VERGE};

const SPACING: f32 = 0.5;
const POINTS: std::ops::RangeInclusive<usize> = 4..=256;
const COORDINATE_LIMIT: f32 = 1_000.0;
const MIN_POINT_GAP: f32 = 1.0;
const WIDTHS: std::ops::RangeInclusive<f32> = 6.0..=30.0;
const LENGTHS: std::ops::RangeInclusive<f32> = 100.0..=3_000.0;
const MAX_BANK: f32 = 45.0;
const MAX_SLOPE: f32 = 35.0;
/// Between the inner edge of a turn and its centre, so that the verge does not fold.
const MIN_INNER_RADIUS: f32 = VERGE;
/// Between two roads side by side, and between a bridge and the road below.
const SIDE_CLEARANCE: f32 = 2.0 * VERGE;
const BRIDGE_CLEARANCE: f32 = 4.0;

const GRID_FIRST: f32 = 3.0;
const GRID_GAP: f32 = 2.5;
const GRID_OFFSET: f32 = 1.6;
/// Half of a kart, or of an item box, with some room.
const HALF_BODY: f32 = 1.0;
const BOXES: std::ops::RangeInclusive<u8> = 1..=8;

/// How far [`Track::place`] looks on each side of the previous distance.
const SEARCH: f32 = 10.0;

#[derive(Debug, Error, PartialEq)]
pub enum TrackError {
    #[error("unreadable track file: {0}")]
    Syntax(String),
    #[error("a track has 4 to 256 points, not {0}")]
    PointCount(usize),
    #[error("point {0} is out of bounds")]
    PointOutOfBounds(usize),
    #[error("point {0} is too close to the next one")]
    PointsTooClose(usize),
    #[error("the width at point {0} is not between 6 and 30 m")]
    Width(usize),
    #[error("the banking at point {0} exceeds {MAX_BANK} degrees")]
    Bank(usize),
    #[error("a lap is 100 to 3000 m long, not {0:.0}")]
    Length(f32),
    #[error("the road is too steep at {0:.0} m")]
    TooSteep(f32),
    #[error("the turn at {0:.0} m is too tight for the width of the road")]
    TurnTooTight(f32),
    #[error("the road touches itself at {0:.0} m and {1:.0} m")]
    TouchesItself(f32, f32),
    #[error("the item row at {0} m is off the lap or has a wrong number of boxes")]
    ItemRow(f32),
    #[error("the boost pad at {0} m is off the road")]
    BoostPad(f32),
}

/// The road at one point of the lap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub position: Vec3,
    pub forward: Vec3,
    /// Follows the banking of the road.
    pub right: Vec3,
    pub half_width: f32,
}

impl Sample {
    pub fn up(&self) -> Vec3 {
        self.right.cross(self.forward)
    }

    /// A point of the road surface, `offset` metres to the right of the centre.
    pub fn across(&self, offset: f32) -> Vec3 {
        self.position + self.right * offset
    }
}

/// Where a point is, seen from the road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// From the start line, less than the length of the lap.
    pub distance: f32,
    /// To the right of the centre.
    pub offset: f32,
    /// Above the surface.
    pub height: f32,
}

#[derive(Clone, Debug)]
pub struct Track {
    theme: String,
    samples: Vec<Sample>,
    length: f32,
    item_boxes: Vec<Vec3>,
    boost_pads: Vec<Vec3>,
}

impl Track {
    pub fn parse(source: &str) -> Result<Self, TrackError> {
        let definition: Definition =
            toml::from_str(source).map_err(|e| TrackError::Syntax(e.message().to_owned()))?;
        check_points(&definition.points)?;

        let curve = Curve::through(&definition.points);
        let length = curve.length;
        if !LENGTHS.contains(&length) {
            return Err(TrackError::Length(length));
        }
        let count = (length / SPACING).ceil() as usize;
        let samples = orient(&curve.resample(count), length)?;
        let mut track = Self {
            theme: definition.theme,
            samples,
            length,
            item_boxes: Vec::new(),
            boost_pads: Vec::new(),
        };
        track.check_turns()?;
        track.check_crossings()?;

        for row in &definition.item_rows {
            track.add_item_row(row.distance, row.boxes)?;
        }
        for pad in &definition.boost_pads {
            let on_lap = (0.0..length).contains(&pad.distance);
            if !on_lap || pad.offset.abs() + HALF_BODY > track.at(pad.distance).half_width {
                return Err(TrackError::BoostPad(pad.distance));
            }
            track
                .boost_pads
                .push(track.at(pad.distance).across(pad.offset));
        }
        Ok(track)
    }

    pub fn theme(&self) -> &str {
        &self.theme
    }

    pub fn length(&self) -> f32 {
        self.length
    }

    /// Evenly spaced along the lap, from the start line.
    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub fn item_boxes(&self) -> &[Vec3] {
        &self.item_boxes
    }

    pub fn boost_pads(&self) -> &[Vec3] {
        &self.boost_pads
    }

    /// The road at any distance, before the start line and after a lap included.
    pub fn at(&self, distance: f32) -> Sample {
        let position = distance.rem_euclid(self.length) / self.spacing();
        let index = position as usize;
        let from = self.samples[index % self.samples.len()];
        let to = self.samples[(index + 1) % self.samples.len()];
        let t = position.fract();
        let forward = from.forward.lerp(to.forward, t).normalize();
        let right = from
            .right
            .lerp(to.right, t)
            .reject_from(forward)
            .normalize();
        Sample {
            position: from.position.lerp(to.position, t),
            forward,
            right,
            half_width: from.half_width + (to.half_width - from.half_width) * t,
        }
    }

    /// Finds `point` close to a previous distance only. A road passing over another is then not
    /// ambiguous, and cutting across the infield does not gain a lap.
    pub fn place(&self, point: Vec3, near: f32) -> Place {
        let count = self.samples.len();
        let reach = (SEARCH / self.spacing()) as usize;
        let first = (near.rem_euclid(self.length) / self.spacing()) as usize + count - reach;
        let mut best = (f32::INFINITY, 0, 0.0);
        for index in first..first + 2 * reach {
            let from = self.samples[index % count].position;
            let along = self.samples[(index + 1) % count].position - from;
            let t = ((point - from).dot(along) / along.length_squared()).clamp(0.0, 1.0);
            let gap = point.distance_squared(from + along * t);
            if gap < best.0 {
                best = (gap, index, t);
            }
        }
        let distance = ((best.1 as f32 + best.2) * self.spacing()).rem_euclid(self.length);
        let road = self.at(distance);
        let from_centre = point - road.position;
        Place {
            distance,
            offset: from_centre.dot(road.right),
            height: from_centre.dot(road.up()),
        }
    }

    /// The first place is the closest to the start line.
    pub fn grid(&self) -> [Sample; GRID_PLACES] {
        std::array::from_fn(|place| {
            let mut spot = self.at(-GRID_FIRST - GRID_GAP * place as f32);
            let side = if place % 2 == 0 { -1.0 } else { 1.0 };
            spot.position = spot.across(side * GRID_OFFSET);
            spot
        })
    }

    fn spacing(&self) -> f32 {
        self.length / self.samples.len() as f32
    }

    fn check_turns(&self) -> Result<(), TrackError> {
        // Three samples wide, since the radius through close points is mostly rounding.
        const REACH: usize = 3;
        let n = self.samples.len();
        let flat = |i: usize| self.samples[i % n].position.xz();
        for i in 0..n {
            let (a, b, c) = (flat(i + n - REACH), flat(i), flat(i + REACH));
            let inner = radius_through(a, b, c) - self.samples[i].half_width;
            if inner < MIN_INNER_RADIUS {
                return Err(TrackError::TurnTooTight(i as f32 * self.spacing()));
            }
        }
        Ok(())
    }

    fn check_crossings(&self) -> Result<(), TrackError> {
        // One sample every 2 m is enough, since roads are at least three times wider.
        let step = (2.0 / self.spacing()) as usize;
        let picked: Vec<(f32, Sample)> = (0..self.samples.len())
            .step_by(step)
            .map(|i| (i as f32 * self.spacing(), self.samples[i]))
            .collect();
        for (i, &(from, a)) in picked.iter().enumerate() {
            for &(to, b) in &picked[i..] {
                let clearance = a.half_width + b.half_width + SIDE_CLEARANCE;
                // Along the tightest allowed turn, two points this far apart are clear of each other.
                let apart = (to - from).min(self.length - (to - from));
                if apart > clearance * std::f32::consts::FRAC_PI_2
                    && (a.position.y - b.position.y).abs() < BRIDGE_CLEARANCE
                    && a.position.xz().distance(b.position.xz()) < clearance
                {
                    return Err(TrackError::TouchesItself(from, to));
                }
            }
        }
        Ok(())
    }

    fn add_item_row(&mut self, distance: f32, boxes: u8) -> Result<(), TrackError> {
        if !(0.0..self.length).contains(&distance) || !BOXES.contains(&boxes) {
            return Err(TrackError::ItemRow(distance));
        }
        let road = self.at(distance);
        let room = road.half_width - HALF_BODY;
        let gap = 2.0 * room / f32::from(boxes);
        self.item_boxes
            .extend((0..boxes).map(|i| road.across(-room + gap * (f32::from(i) + 0.5))));
        Ok(())
    }
}

fn check_points(points: &[Point]) -> Result<(), TrackError> {
    if !POINTS.contains(&points.len()) {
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
    for (i, point) in points.iter().enumerate() {
        let next = points[(i + 1) % points.len()];
        if Vec3::from(point.at).distance(Vec3::from(next.at)) < MIN_POINT_GAP {
            return Err(TrackError::PointsTooClose(i));
        }
    }
    Ok(())
}

fn orient(road: &[Station], length: f32) -> Result<Vec<Sample>, TrackError> {
    let n = road.len();
    (0..n)
        .map(|i| {
            let forward = (road[(i + 1) % n].at - road[(i + n - 1) % n].at).normalize_or_zero();
            if forward.y.abs() > MAX_SLOPE.to_radians().sin() || forward == Vec3::ZERO {
                return Err(TrackError::TooSteep(i as f32 / n as f32 * length));
            }
            let level = forward.cross(Vec3::Y).normalize();
            let up = level.cross(forward);
            let (sin, cos) = road[i].bank.sin_cos();
            Ok(Sample {
                position: road[i].at,
                forward,
                right: level * cos - up * sin,
                half_width: road[i].half_width,
            })
        })
        .collect()
}

/// Infinite when the points are in line.
fn radius_through(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    let doubled_area = (b - a).perp_dot(c - a).abs();
    a.distance(b) * b.distance(c) * c.distance(a) / (2.0 * doubled_area)
}
