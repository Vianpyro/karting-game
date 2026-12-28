use std::ops::{Range, RangeInclusive};

use glam::{Vec2, Vec3, Vec3Swizzles};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::definition::{BoostPad, Definition, ItemRow, Point, Tunnel, Visibility, Wall};
use crate::fork::Fork;
use crate::road::{Curve, Station};
use crate::{GRID_PLACES, TUNNEL_SIDE, VERGE};

pub(crate) const SPACING: f32 = 0.5;
const POINTS: RangeInclusive<usize> = 4..=256;
const COORDINATE_LIMIT: f32 = 1_000.0;
pub(crate) const MIN_POINT_GAP: f32 = 1.0;
const WIDTHS: RangeInclusive<f32> = 6.0..=30.0;
pub(crate) const LENGTHS: RangeInclusive<f32> = 100.0..=3_000.0;
const MAX_BANK: f32 = 45.0;
const MAX_SLOPE: f32 = 35.0;
/// Between the inner edge of a turn and its centre, so that the verge does not fold.
const MIN_INNER_RADIUS: f32 = VERGE;
/// Between two roads side by side, and between a bridge and the road below.
pub(crate) const SIDE_CLEARANCE: f32 = 2.0 * VERGE;
pub(crate) const BRIDGE_CLEARANCE: f32 = 4.0;

/// Samples between two that are checked against other roads. Every 2 m is enough, since roads are at
/// least three times wider.
pub(crate) const COARSE: usize = 4;
/// Turns are measured three samples wide, since the radius through close points is mostly rounding.
pub(crate) const TURN_REACH: usize = 3;
/// A kart has to know its road in one byte.
const MOST_FORKS: usize = 8;

const GRID_FIRST: f32 = 3.0;
const GRID_GAP: f32 = 2.5;
const GRID_OFFSET: f32 = 1.6;
/// Half of a kart, or of an item box, with some room.
const HALF_BODY: f32 = 1.0;
const BOXES: RangeInclusive<u8> = 1..=8;

/// Thinner than any road with its verges, which could otherwise hide inside a wall.
const THICKNESSES: RangeInclusive<f32> = 0.1..=9.0;
const HEIGHTS: RangeInclusive<f32> = 0.5..=30.0;
/// Further out, a wall is no longer beside the road.
const OFFSETS: RangeInclusive<f32> = -50.0..=50.0;
/// Of a tunnel or a wall. Longer than the gap between two samples.
const SHORTEST: f32 = 1.0;
/// Seen from above, a banked road is a little narrower than it is.
const TOLERANCE: f32 = 0.2;

/// How far [`Track::place`] looks on each side of the previous distance.
pub(crate) const SEARCH: f32 = 10.0;

#[derive(Debug, Error, PartialEq)]
pub enum TrackError {
    #[error("unreadable track file: {0}")]
    Syntax(String),
    #[error("a lap has 4 to 256 points and a fork 1 to 64, not {0}")]
    PointCount(usize),
    #[error("point {0} is out of bounds")]
    PointOutOfBounds(usize),
    #[error("point {0} is too close to the next one")]
    PointsTooClose(usize),
    #[error("the width at point {0} is not between 6 and 30 m")]
    Width(usize),
    #[error("the banking at point {0} exceeds {MAX_BANK} degrees")]
    Bank(usize),
    #[error("a lap is 100 to 3000 m long and a fork at most 3000, not {0:.0}")]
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
    #[error("a track has at most 8 forks, not {0}")]
    ForkCount(usize),
    #[error("fork {0}: {1}")]
    Fork(usize, Box<Self>),
    #[error("a fork leaves the lap after the start line and joins it further on")]
    ForkEnds,
    #[error("the road stays beside the lap")]
    ForkStays,
    #[error("the road goes back along the lap after {0:.0} m")]
    ForkGoesBack(f32),
    #[error("the tunnel at {0} m is off the lap or stands on a road")]
    Tunnel(f32),
    #[error("the wall at {0} m is off the lap, stands on a road or has a wrong size")]
    Wall(f32),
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
    pub(crate) fn towards(&self, other: &Self, t: f32) -> Self {
        let forward = self.forward.lerp(other.forward, t).normalize();
        let right = self.right.lerp(other.right, t);
        Self {
            position: self.position.lerp(other.position, t),
            forward,
            right: right.reject_from(forward).normalize(),
            half_width: self.half_width + (other.half_width - self.half_width) * t,
        }
    }

    pub fn up(&self) -> Vec3 {
        self.right.cross(self.forward)
    }

    /// A point of the road surface, `offset` metres to the right of the centre.
    pub fn across(&self, offset: f32) -> Vec3 {
        self.position + self.right * offset
    }
}

/// One of the roads of a track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Serialize, Deserialize)]
pub enum Way {
    #[default]
    Lap,
    Fork(u8),
}

/// A point of a road. Along a fork, the distance is what it is worth along the lap, so that karts
/// on different roads can be compared.
#[derive(Clone, Copy, Debug, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct Spot {
    /// From the start line.
    pub distance: f32,
    pub way: Way,
}

/// On the lap itself.
impl From<f32> for Spot {
    fn from(distance: f32) -> Self {
        Self {
            distance,
            way: Way::Lap,
        }
    }
}

/// Where a point is, seen from the road.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// From the start line, less than the length of the lap.
    pub distance: f32,
    pub way: Way,
    /// To the right of the centre.
    pub offset: f32,
    /// Above the surface.
    pub height: f32,
}

impl Place {
    pub(crate) fn on(road: &Sample, way: Way, distance: f32, point: Vec3) -> Self {
        let from_centre = point - road.position;
        Self {
            distance,
            way,
            offset: from_centre.dot(road.right),
            height: from_centre.dot(road.up()),
        }
    }

    pub fn spot(&self) -> Spot {
        Spot {
            distance: self.distance,
            way: self.way,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Track {
    theme: String,
    samples: Vec<Sample>,
    length: f32,
    item_boxes: Vec<Vec3>,
    boost_pads: Vec<Sample>,
    forks: Vec<Fork>,
    tunnels: Vec<Tunnel>,
    walls: Vec<Wall>,
}

impl Track {
    pub fn parse(source: &str) -> Result<Self, TrackError> {
        let definition: Definition =
            toml::from_str(source).map_err(|e| TrackError::Syntax(e.message().to_owned()))?;
        check_points(&definition.points, &POINTS)?;
        let (first, last) = (
            definition.points[0],
            definition.points[definition.points.len() - 1],
        );
        if are_too_close(&last, &first) {
            return Err(TrackError::PointsTooClose(definition.points.len() - 1));
        }

        let curve = Curve::through(&definition.points);
        let length = curve.length;
        if !LENGTHS.contains(&length) {
            return Err(TrackError::Length(length));
        }
        let count = (length / SPACING).ceil() as usize;
        let samples = {
            let road = curve.resample(count, count);
            let next = |i: usize| road[(i + 1) % count].at - road[(i + count - 1) % count].at;
            orient(&road, next, |i| i as f32 / count as f32 * length)?
        };
        let mut track = Self {
            theme: definition.theme,
            samples,
            length,
            item_boxes: Vec::new(),
            boost_pads: Vec::new(),
            forks: Vec::new(),
            tunnels: definition.tunnels,
            walls: definition.walls,
        };
        if let Some(i) = turns_too_tight(&track.samples, 0..count) {
            return Err(TrackError::TurnTooTight(i as f32 * track.spacing()));
        }
        track.check_crossings()?;

        let on_lap = |distance| {
            (0.0..length)
                .contains(&distance)
                .then(|| track.at(distance))
        };
        let (boxes, pads) = furnish(&definition.item_rows, &definition.boost_pads, on_lap)?;
        track.item_boxes = boxes;
        track.boost_pads = pads;
        track.add_forks(&definition.forks)?;
        track.check_buildings()?;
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

    /// The samples of the lap between two distances from the start line.
    pub fn stretch(&self, from: f32, to: f32) -> impl Iterator<Item = &Sample> {
        let along = (0..).map(|i| i as f32 * self.spacing());
        let within = along.zip(&self.samples);
        within
            .filter(move |(distance, _)| (from..=to).contains(distance))
            .map(|(_, sample)| sample)
    }

    /// The other roads. They start and end on the lap.
    pub fn forks(&self) -> impl Iterator<Item = &[Sample]> {
        self.forks.iter().map(|fork| fork.samples.as_slice())
    }

    /// Every way that leaves the lap, with the distances where a kart can take it and where it can
    /// go back to the lap.
    pub fn openings(&self) -> impl Iterator<Item = (Way, [RangeInclusive<f32>; 2])> {
        let forks = (0..).zip(&self.forks);
        forks.map(|(i, fork)| (Way::Fork(i), fork.openings()))
    }

    pub fn has(&self, way: Way) -> bool {
        self.fork(way).is_some() || way == Way::Lap
    }

    /// A shortcut that nothing on the screen may give away.
    pub fn is_hidden(&self, way: Way) -> bool {
        self.fork(way)
            .is_some_and(|fork| fork.visibility == Visibility::Hidden)
    }

    pub fn item_boxes(&self) -> &[Vec3] {
        &self.item_boxes
    }

    /// Each one lies on its own road, whose centre is moved to that of the pad.
    pub fn boost_pads(&self) -> &[Sample] {
        &self.boost_pads
    }

    pub fn tunnels(&self) -> &[Tunnel] {
        &self.tunnels
    }

    pub fn walls(&self) -> &[Wall] {
        &self.walls
    }

    /// The road at any spot. On the lap, before the start line and after a lap included.
    pub fn at(&self, spot: impl Into<Spot>) -> Sample {
        let Spot { distance, way } = spot.into();
        if let Some(fork) = self.fork(way) {
            return fork.at(distance);
        }
        let position = distance.rem_euclid(self.length) / self.spacing();
        let index = position as usize;
        let from = self.samples[index % self.samples.len()];
        let to = self.samples[(index + 1) % self.samples.len()];
        from.towards(&to, position.fract())
    }

    /// Finds `point` close to a previous spot only. A road passing over another is then not
    /// ambiguous, and cutting across the infield does not gain a lap.
    ///
    /// A point stays on its road as long as it is not beside it. Where a fork leaves or joins the
    /// lap, it then goes to the one it is closest to.
    pub fn place(&self, point: Vec3, near: impl Into<Spot>) -> Place {
        let Spot { distance, way } = near.into();
        let beside = |place: &Place| place.offset.abs() - self.at(place.spot()).half_width;
        let Some(fork) = self.fork(way) else {
            let here = self.place_on_lap(point, distance);
            if beside(&here) <= 0.0 {
                return here;
            }
            let forks = (0..).zip(&self.forks);
            return forks
                .filter(|(_, fork)| fork.is_open_at(distance))
                .filter_map(|(i, fork)| fork.place(Way::Fork(i), point, distance))
                .chain([here])
                .min_by(|a, b| beside(a).total_cmp(&beside(b)))
                .unwrap_or(here);
        };
        let here = fork.place(way, point, distance);
        let there = || self.place_on_lap(point, distance);
        match here {
            None => there(),
            Some(here) if beside(&here) <= 0.0 || !fork.is_open_at(distance) => here,
            Some(here) => {
                let there = there();
                if beside(&there) < beside(&here) {
                    there
                } else {
                    here
                }
            }
        }
    }

    pub(crate) fn place_on_lap(&self, point: Vec3, near: f32) -> Place {
        let count = self.samples.len();
        let reach = (SEARCH / self.spacing()) as usize;
        let first = (near.rem_euclid(self.length) / self.spacing()) as usize + count - reach;
        let (index, t) = nearest(point, first..first + 2 * reach, |i| {
            self.samples[i % count].position
        });
        let distance = ((index as f32 + t) * self.spacing()).rem_euclid(self.length);
        Place::on(&self.at(distance), Way::Lap, distance, point)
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

    fn fork(&self, way: Way) -> Option<&Fork> {
        match way {
            Way::Lap => None,
            Way::Fork(index) => self.forks.get(usize::from(index)),
        }
    }

    pub(crate) fn spacing(&self) -> f32 {
        self.length / self.samples.len() as f32
    }

    fn add_forks(&mut self, forks: &[crate::definition::Fork]) -> Result<(), TrackError> {
        if forks.len() > MOST_FORKS {
            return Err(TrackError::ForkCount(forks.len()));
        }
        for (i, definition) in forks.iter().enumerate() {
            let wrong = |e| TrackError::Fork(i, Box::new(e));
            let fork = Fork::new(definition, self).map_err(wrong)?;
            if let Some(e) = self.forks.iter().find_map(|other| fork.touches(other)) {
                return Err(wrong(e));
            }
            let on_fork = |metres| fork.along(metres);
            let (boxes, pads) =
                furnish(&definition.item_rows, &definition.boost_pads, on_fork).map_err(wrong)?;
            self.item_boxes.extend(boxes);
            self.boost_pads.extend(pads);
            self.forks.push(fork);
        }
        Ok(())
    }

    fn check_buildings(&self) -> Result<(), TrackError> {
        for tunnel in &self.tunnels {
            let beside = |road: &Sample| road.half_width + VERGE;
            let stands = [-1.0, 1.0].iter().all(|side| {
                [0.0, TUNNEL_SIDE].iter().all(|out| {
                    self.is_free(tunnel.from, tunnel.to, |road| side * (beside(road) + out))
                })
            });
            if !stands {
                return Err(TrackError::Tunnel(tunnel.from));
            }
        }
        for wall in &self.walls {
            let is_sized = THICKNESSES.contains(&wall.thickness)
                && HEIGHTS.contains(&wall.height)
                && OFFSETS.contains(&wall.offset);
            let half = wall.thickness / 2.0;
            let faces = [wall.offset - half, wall.offset, wall.offset + half];
            let stands = faces
                .iter()
                .all(|offset| self.is_free(wall.from, wall.to, |_| *offset));
            if !is_sized || !stands {
                return Err(TrackError::Wall(wall.from));
            }
        }
        Ok(())
    }

    /// Whether a line beside the lap touches no road, whatever their heights.
    fn is_free(&self, from: f32, to: f32, offset: impl Fn(&Sample) -> f32) -> bool {
        let lap = 0.0..self.length;
        let is_long_enough = from + SHORTEST <= to;
        if !(lap.contains(&from) && lap.contains(&to) && is_long_enough) {
            return false;
        }
        self.stretch(from, to).all(|road| {
            let at = road.across(offset(road)).xz();
            let mut roads = self.samples.iter().chain(self.forks().flatten());
            roads.all(|s| s.position.xz().distance(at) > s.half_width + VERGE - TOLERANCE)
        })
    }

    fn check_crossings(&self) -> Result<(), TrackError> {
        let picked: Vec<(f32, Sample)> = (0..self.samples.len())
            .step_by(COARSE)
            .map(|i| (i as f32 * self.spacing(), self.samples[i]))
            .collect();
        for (i, &(from, a)) in picked.iter().enumerate() {
            for &(to, b) in &picked[i..] {
                // Along the tightest allowed turn, two points this far apart are clear of each other.
                let apart = (to - from).min(self.length - (to - from));
                if apart > clearance(&a, &b) * std::f32::consts::FRAC_PI_2 && !are_clear(&a, &b) {
                    return Err(TrackError::TouchesItself(from, to));
                }
            }
        }
        Ok(())
    }
}

/// The item boxes and the boost pads of a road, which `at` measures from its start.
fn furnish(
    rows: &[ItemRow],
    pads: &[BoostPad],
    at: impl Fn(f32) -> Option<Sample>,
) -> Result<(Vec<Vec3>, Vec<Sample>), TrackError> {
    let mut boxes = Vec::new();
    for row in rows {
        let road = at(row.distance).filter(|_| BOXES.contains(&row.boxes));
        let road = road.ok_or(TrackError::ItemRow(row.distance))?;
        let room = road.half_width - HALF_BODY;
        let gap = 2.0 * room / f32::from(row.boxes);
        boxes.extend((0..row.boxes).map(|i| road.across(-room + gap * (f32::from(i) + 0.5))));
    }
    let pads = pads.iter().map(|pad| {
        at(pad.distance)
            .filter(|road| pad.offset.abs() + HALF_BODY <= road.half_width)
            .map(|road| Sample {
                position: road.across(pad.offset),
                ..road
            })
            .ok_or(TrackError::BoostPad(pad.distance))
    });
    Ok((boxes, pads.collect::<Result<_, _>>()?))
}

/// Between the centres of two roads that are not joined.
pub(crate) fn clearance(a: &Sample, b: &Sample) -> f32 {
    a.half_width + b.half_width + SIDE_CLEARANCE
}

pub(crate) fn are_clear(a: &Sample, b: &Sample) -> bool {
    (a.position.y - b.position.y).abs() >= BRIDGE_CLEARANCE
        || a.position.xz().distance(b.position.xz()) >= clearance(a, b)
}

/// The closest of these segments, and how far along it. A segment goes from one position to the
/// next.
pub(crate) fn nearest(
    point: Vec3,
    segments: Range<usize>,
    position: impl Fn(usize) -> Vec3,
) -> (usize, f32) {
    let mut best = (f32::INFINITY, segments.start, 0.0);
    for index in segments {
        let from = position(index);
        let along = position(index + 1) - from;
        let t = ((point - from).dot(along) / along.length_squared()).clamp(0.0, 1.0);
        let gap = point.distance_squared(from + along * t);
        if gap < best.0 {
            best = (gap, index, t);
        }
    }
    (best.1, best.2)
}

/// The first sample of a turn whose inner side would fold.
pub(crate) fn turns_too_tight(samples: &[Sample], mut checked: Range<usize>) -> Option<usize> {
    let n = samples.len();
    let flat = |i: usize| samples[i % n].position.xz();
    checked.find(|&i| {
        let (a, b, c) = (flat(i + n - TURN_REACH), flat(i), flat(i + TURN_REACH));
        radius_through(a, b, c) - samples[i].half_width < MIN_INNER_RADIUS
    })
}

fn are_too_close(a: &Point, b: &Point) -> bool {
    Vec3::from(a.at).distance(Vec3::from(b.at)) < MIN_POINT_GAP
}

pub(crate) fn check_points(
    points: &[Point],
    count: &RangeInclusive<usize>,
) -> Result<(), TrackError> {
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

/// `forward` is the direction of the road at each station, and `along` its distance.
pub(crate) fn orient(
    road: &[Station],
    forward: impl Fn(usize) -> Vec3,
    along: impl Fn(usize) -> f32,
) -> Result<Vec<Sample>, TrackError> {
    (0..road.len())
        .map(|i| {
            let forward = forward(i).normalize_or_zero();
            if forward.y.abs() > MAX_SLOPE.to_radians().sin() || forward == Vec3::ZERO {
                return Err(TrackError::TooSteep(along(i)));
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
