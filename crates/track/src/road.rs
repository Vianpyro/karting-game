//! Turns control points into samples evenly spaced along the road.

use glam::Vec3;

use crate::definition::Point;

/// Fine enough for the length of a curve to be measured by its chords.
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

/// A closed curve measured along its chords.
pub(crate) struct Curve {
    stations: Vec<Station>,
    /// Distance of each station from the first.
    starts: Vec<f32>,
    pub(crate) length: f32,
}

impl Curve {
    /// A centripetal Catmull-Rom curve, which has no loop or cusp between two points.
    /// Consecutive points must be distinct.
    pub(crate) fn through(points: &[Point]) -> Self {
        let n = points.len();
        let at = |i: usize| Vec3::from(points[i % n].at);
        let mut stations = Vec::with_capacity(n * STEPS_PER_SEGMENT);
        for i in 0..n {
            let p = [at(i + n - 1), at(i), at(i + 1), at(i + 2)];
            let knots = [
                p[0].distance(p[1]).sqrt(),
                p[1].distance(p[2]).sqrt(),
                p[2].distance(p[3]).sqrt(),
            ];
            let edge = |point: Point| Station {
                at: Vec3::ZERO,
                half_width: point.width / 2.0,
                bank: point.bank.to_radians(),
            };
            let (from, to) = (edge(points[i]), edge(points[(i + 1) % n]));
            for step in 0..STEPS_PER_SEGMENT {
                let t = step as f32 / STEPS_PER_SEGMENT as f32;
                stations.push(Station {
                    at: catmull_rom(p, knots, t),
                    ..from.lerp(to, t * t * (3.0 - 2.0 * t))
                });
            }
        }

        let mut length = 0.0;
        let starts = (0..stations.len())
            .map(|i| {
                let start = length;
                length += stations[i]
                    .at
                    .distance(stations[(i + 1) % stations.len()].at);
                start
            })
            .collect();
        Self {
            stations,
            starts,
            length,
        }
    }

    /// `count` stations at equal distances, the first on the first point.
    pub(crate) fn resample(&self, count: usize) -> Vec<Station> {
        (0..count)
            .map(|i| {
                let target = i as f32 / count as f32 * self.length;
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

fn catmull_rom(p: [Vec3; 4], [d0, d1, d2]: [f32; 3], t: f32) -> Vec3 {
    let tangent_1 = ((p[1] - p[0]) / d0 - (p[2] - p[0]) / (d0 + d1) + (p[2] - p[1]) / d1) * d1;
    let tangent_2 = ((p[2] - p[1]) / d1 - (p[3] - p[1]) / (d1 + d2) + (p[3] - p[2]) / d2) * d1;
    let (t2, t3) = (t * t, t * t * t);
    p[1] * (2.0 * t3 - 3.0 * t2 + 1.0)
        + tangent_1 * (t3 - 2.0 * t2 + t)
        + p[2] * (3.0 * t2 - 2.0 * t3)
        + tangent_2 * (t3 - t2)
}
