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
        self.is_beside(position, position)
    }

    /// The same for a kart that goes from one position to another.
    pub fn is_beside(&self, from: Vec3, to: Vec3) -> bool {
        let (from, to) = (from.xz(), to.xz());
        (from.max(to) + REACH).cmpge(self.low).all()
            && (from.min(to) - REACH).cmple(self.high).all()
    }

    pub fn half_thickness(&self) -> f32 {
        self.half
    }

    /// The middle of its round ends, as high as its top.
    pub fn ends(&self) -> [Vec3; 2] {
        [self.line[0], self.line[self.line.len() - 1]]
    }

    /// The way back to the side of `from`, for what crossed the middle of the barrier to get to `to`.
    /// None when it did not, or went over the top.
    pub fn way_back(&self, from: Vec3, to: Vec3) -> Option<WayOut> {
        let path = to - from;
        let crossings = self.line.windows(2).filter_map(|pair| {
            let (start, along) = (pair[0], pair[1] - pair[0]);
            let (gap, across) = ((start - from).xz(), path.xz().perp_dot(along.xz()));
            let t = gap.perp_dot(along.xz()) / across;
            let on = gap.perp_dot(path.xz()) / across;
            let is_met = (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&on);
            let is_under = from.y + path.y * t < start.y + along.y * on;
            (is_met && is_under).then_some((t, start, along))
        });
        let (_, start, along) = crossings.min_by(|a, b| a.0.total_cmp(&b.0))?;
        let square = along.cross(Vec3::Y).normalize();
        let is_behind = (from - start).dot(square) < 0.0;
        let normal = if is_behind { -square } else { square };
        Some(WayOut {
            normal,
            depth: self.half - (to - start).dot(normal),
        })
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
