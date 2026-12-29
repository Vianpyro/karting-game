//! What stops karts beside a road: the walls and the sides of the tunnels.

use glam::{Vec2, Vec3, Vec3Swizzles};

use crate::track::{COARSE, Sample};

/// No part of a kart is further from its position.
const REACH: f32 = 2.0;

/// Stands on the floor along a line, with round ends.
#[derive(Clone, Debug)]
pub struct Barrier {
    /// Its middle, as high as its top.
    line: Vec<Vec3>,
    half: f32,
    low: Vec2,
    high: Vec2,
}

/// The quickest way out of a barrier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayOut {
    pub normal: Vec3,
    pub depth: f32,
}

impl Barrier {
    /// `middle` is a point of its top. None when it is shorter than it is thick.
    pub(crate) fn along<'a>(
        road: impl Iterator<Item = &'a Sample>,
        thickness: f32,
        middle: impl Fn(&Sample) -> Vec3,
    ) -> Option<Self> {
        let half = thickness / 2.0;
        let road: Vec<_> = road.map(middle).collect();
        let last = road.last().copied();
        let mut line: Vec<_> = road.into_iter().step_by(COARSE).chain(last).collect();
        // The round ends stop where the wall does.
        for _ in 0..2 {
            shorten(&mut line, half);
            line.reverse();
        }
        let flat = || line.iter().map(|at| at.xz());
        let (low, high) = (
            flat().fold(Vec2::MAX, Vec2::min) - half,
            flat().fold(Vec2::MIN, Vec2::max) + half,
        );
        (line.len() > 1).then_some(Self {
            line,
            half,
            low,
            high,
        })
    }

    /// Whether a kart at this position may touch it, which is quicker than looking for the way out.
    pub fn is_near(&self, position: Vec3) -> bool {
        let at = position.xz();
        (at + REACH).cmpge(self.low).all() && (at - REACH).cmple(self.high).all()
    }

    /// None when the point is outside.
    pub fn way_out(&self, point: Vec3) -> Option<WayOut> {
        let (first, on) = self.closest(point.xz());
        let from = (point - on).with_y(0.0);
        let aside = self.half - from.length();
        let above = on.y - point.y;
        if aside <= 0.0 || above <= 0.0 {
            return None;
        }
        Some(if above < aside {
            WayOut {
                normal: Vec3::Y,
                depth: above,
            }
        } else {
            let along = (self.line[first + 1] - self.line[first]).with_y(0.0);
            let square = along.cross(Vec3::Y).normalize_or(Vec3::X);
            WayOut {
                normal: from.normalize_or(square),
                depth: aside,
            }
        })
    }

    /// The closest segment, and the point of the line there.
    fn closest(&self, at: Vec2) -> (usize, Vec3) {
        let mut best = (f32::INFINITY, 0, self.line[0]);
        for (i, pair) in self.line.windows(2).enumerate() {
            let (from, along) = (pair[0], pair[1] - pair[0]);
            let flat = along.xz();
            let t = ((at - from.xz()).dot(flat) / flat.length_squared()).clamp(0.0, 1.0);
            let on = from + along * t;
            let gap = on.xz().distance_squared(at);
            if gap < best.0 {
                best = (gap, i, on);
            }
        }
        (best.1, best.2)
    }
}

/// Takes a length off the start of a line.
fn shorten(line: &mut Vec<Vec3>, mut by: f32) {
    while let [first, second, ..] = line[..] {
        let gap = first.xz().distance(second.xz());
        if by < gap {
            line[0] = first.lerp(second, by / gap);
            return;
        }
        by -= gap;
        line.remove(0);
    }
}
