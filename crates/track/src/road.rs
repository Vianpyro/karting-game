//! Turns the course of a road into samples evenly spaced along the road.

use glam::Vec3;

/// Fine enough for the length of a curve to be measured by its chords.
#[cfg(feature = "curves")]
const STEPS_PER_SEGMENT: usize = 64;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Station {
    pub(crate) at: Vec3,
    pub(crate) half_width: f32,
    pub(crate) bank: f32,
}

impl Station {
    fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            at: self.at.lerp(other.at, t),
            half_width: self.half_width + (other.half_width - self.half_width) * t,
            bank: self.bank + (other.bank - self.bank) * t,
        }
    }
}

/// A curve measured along its chords.
pub(crate) struct Curve {
    stations: Vec<Station>,
    /// Distance of each station from the first.
    starts: Vec<f32>,
    pub(crate) length: f32,
}

impl Curve {
    /// A closed centripetal Catmull-Rom curve, which has no loop or cusp between two points.
    /// Consecutive points must be distinct.
    #[cfg(feature = "curves")]
    pub(crate) fn through(points: &[Station]) -> Self {
        let n = points.len();
        let at = |i: usize| points[i % n];
        let mut stations = Vec::with_capacity(n * STEPS_PER_SEGMENT);
        for i in 0..n {
            let around = [at(i + n - 1).at, at(i + 2).at];
            stations.extend(segment(around, at(i), at(i + 1)));
        }
        Self::closed(stations)
    }

    /// An open curve through these stations, with the position and direction of the road it
    /// leaves and of the one it joins.
    #[cfg(feature = "curves")]
    pub(crate) fn between([from, to]: [(Vec3, Vec3); 2], through: Vec<Station>) -> Self {
        let n = through.len();
        let gap = |i: usize| through[i].at.distance(through[i + 1].at);
        let before = from.0 - from.1 * gap(0);
        let after = to.0 + to.1 * gap(n - 2);
        let at = |i: usize| through.get(i).map_or(after, |station| station.at);
        let mut stations: Vec<_> = (0..n - 1)
            .flat_map(|i| {
                let behind = i.checked_sub(1).map_or(before, at);
                segment([behind, at(i + 2)], through[i], through[i + 1])
            })
            .collect();
        stations.extend(through.last());
        Self::along(stations)
    }

    /// Goes from the last station back to the first one.
    pub(crate) fn closed(stations: Vec<Station>) -> Self {
        let closing = stations[stations.len() - 1].at.distance(stations[0].at);
        let mut curve = Self::along(stations);
        curve.length += closing;
        curve
    }

    /// How far along the curve a station is. The one after the last is its end.
    pub(crate) fn start_of(&self, station: usize) -> f32 {
        self.starts.get(station).copied().unwrap_or(self.length)
    }

    pub(crate) fn along(stations: Vec<Station>) -> Self {
        let mut length = 0.0;
        let mut starts = vec![0.0];
        starts.extend(stations.windows(2).map(|pair| {
            length += pair[0].at.distance(pair[1].at);
            length
        }));
        Self {
            stations,
            starts,
            length,
        }
    }

    /// The first `count` stations, starting on the first point, that cut the curve in `parts`.
    pub(crate) fn resample(&self, parts: usize, count: usize) -> Vec<Station> {
        (0..count)
            .map(|i| {
                let target = i as f32 / parts as f32 * self.length;
                // The first start is 0, so at least one is not beyond the target.
                let segment = self.starts.partition_point(|start| *start <= target) - 1;
                let from = self.stations[segment];
                let to = self.stations[(segment + 1) % self.stations.len()];
                let span = from.at.distance(to.at);
                from.lerp(to, ((target - self.starts[segment]) / span).min(1.0))
            })
            .collect()
    }
}

/// From one station to just before the next, with the points before and after them.
#[cfg(feature = "curves")]
fn segment(
    [before, after]: [Vec3; 2],
    from: Station,
    to: Station,
) -> impl Iterator<Item = Station> {
    let p = [before, from.at, to.at, after];
    let knots = [
        p[0].distance(p[1]).sqrt(),
        p[1].distance(p[2]).sqrt(),
        p[2].distance(p[3]).sqrt(),
    ];
    (0..STEPS_PER_SEGMENT).map(move |step| {
        let t = step as f32 / STEPS_PER_SEGMENT as f32;
        Station {
            at: catmull_rom(p, knots, t),
            ..from.lerp(to, t * t * (3.0 - 2.0 * t))
        }
    })
}

#[cfg(feature = "curves")]
fn catmull_rom(p: [Vec3; 4], [d0, d1, d2]: [f32; 3], t: f32) -> Vec3 {
    let tangent_1 = ((p[1] - p[0]) / d0 - (p[2] - p[0]) / (d0 + d1) + (p[2] - p[1]) / d1) * d1;
    let tangent_2 = ((p[2] - p[1]) / d1 - (p[3] - p[1]) / (d1 + d2) + (p[3] - p[2]) / d2) * d1;
    let (t2, t3) = (t * t, t * t * t);
    p[1] * (2.0 * t3 - 3.0 * t2 + 1.0)
        + tangent_1 * (t3 - 2.0 * t2 + t)
        + p[2] * (3.0 * t2 - 2.0 * t3)
        + tangent_2 * (t3 - t2)
}
