//! What the surroundings do to a sound, found by rays from each kart that has a view.

use glam::{Quat, Vec3, Vec3Swizzles};
use track::{Track, VERGE};

use crate::synth::{Filter, RATE};

const FLOOR: f32 = -7.0;
const SOUND: f32 = 343.0;
const RAYS: usize = 96;
const BOUNCES: usize = 3;
const FAR: f32 = 60.0;

struct Block { at: Vec3, half: Vec3, turn: Quat }

pub struct Surroundings(Vec<Block>);

#[derive(Clone, Copy, Default, Debug)]
pub struct Heard {
    /// To the left and to the right: seconds before the sound comes back, and how much of it.
    pub sides: [(f32, f32); 2],
    /// Share of the rays that never leave.
    pub closed: f32,
    /// Mean way between two walls, in seconds.
    pub size: f32,
}

impl Surroundings {
    /// The blocks of `scenery.rs`, by the same rule.
    pub fn new(track: &Track, covered: bool) -> Self {
        let blocks = (0..(track.length() / 24.0) as usize).filter_map(|i| {
            let road = track.at(i as f32 * 24.0);
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let half = 2.0 + (i * 7 % 5) as f32 * 0.6;
            let height = 9.0 + (i * 5 % 7) as f32 * 1.6;
            let at = road.across(side * (road.half_width + VERGE + 4.0 + half));
            track.samples().iter().chain(track.forks().flatten())
                .all(|s| s.position.xz().distance(at.xz()) > s.half_width + VERGE + half * 1.5)
                .then(|| Block { at: Vec3::new(at.x, FLOOR + height / 2.0, at.z), half: Vec3::new(half, height / 2.0, half), turn: Quat::from_rotation_y(i as f32) })
        });
        let mut blocks: Vec<_> = blocks.collect();
        // Under a piece of furniture: a floor, two sides and a top, in pieces of 4 m.
        for i in 0..if covered { 38 } else { 0 } {
            let road = track.at(250.0 + i as f32 * 4.0);
            let wide = road.half_width + VERGE;
            let turn = Quat::from_rotation_y(-road.forward.x.atan2(-road.forward.z));
            for (across, up, half) in [
                (0.0, -0.6, Vec3::new(wide + 2.0, 0.5, 2.6)), (0.0, 5.5, Vec3::new(wide + 2.0, 0.5, 2.6)),
                (wide + 1.0, 2.5, Vec3::new(0.5, 3.0, 2.6)), (-wide - 1.0, 2.5, Vec3::new(0.5, 3.0, 2.6)),
            ] {
                blocks.push(Block { at: road.across(across) + Vec3::Y * up, half, turn });
            }
        }
        Self(blocks)
    }

    fn hit(&self, from: Vec3, way: Vec3) -> Option<(f32, Vec3)> {
        let mut best = (way.y < -1e-4).then(|| ((FLOOR - from.y) / way.y, Vec3::Y));
        for block in &self.0 {
            let (o, d) = (block.turn.inverse() * (from - block.at), block.turn.inverse() * way);
            let (a, b) = ((-block.half - o) / d, (block.half - o) / d);
            let (near, far) = (a.min(b), a.max(b));
            let (enter, leave) = (near.max_element(), far.min_element());
            if enter > 1e-3 && enter < leave && best.is_none_or(|(t, _)| enter < t) {
                let axis = if near.x == enter { Vec3::X } else if near.y == enter { Vec3::Y } else { Vec3::Z };
                best = Some((enter, block.turn * (axis * -d.dot(axis).signum())));
            }
        }
        best.filter(|(t, _)| *t < FAR)
    }

    pub fn hides(&self, from: Vec3, to: Vec3) -> bool {
        let way = to - from;
        self.hit(from, way.normalize_or(Vec3::Y)).is_some_and(|(t, _)| t < way.length() - 1.0)
    }

    pub fn listen(&self, from: Vec3, right: Vec3) -> Heard {
        let mut heard = Heard::default();
        let (mut legs, mut length, mut returned) = (0, 0.0, 0);
        let mut sides = [(0.0_f32, 0.0_f32); 2];
        for n in 0..RAYS {
            // Evenly over the sphere.
            let y = 1.0 - 2.0 * (n as f32 + 0.5) / RAYS as f32;
            let angle = n as f32 * 2.399_963;
            let r = (1.0 - y * y).sqrt();
            let (mut at, mut way) = (from, Vec3::new(r * angle.cos(), y, r * angle.sin()));
            for bounce in 0..BOUNCES {
                let Some((t, normal)) = self.hit(at, way) else { break };
                let point = at + way * t + normal * 0.01;
                length += t;
                legs += 1;
                if bounce == 0 {
                    let side = usize::from(way.dot(right) > 0.0);
                    let much = way.dot(right).abs() / (1.0 + t / 4.0);
                    sides[side].0 += t * much;
                    sides[side].1 += much;
                } else if !self.hides(point, from) {
                    returned += 1;
                }
                at = point;
                way -= 2.0 * way.dot(normal) * normal;
            }
        }
        heard.sides = sides.map(|(t, much)| if much > 0.0 { (2.0 * t / much / SOUND, (much / RAYS as f32 * 6.0).min(0.8)) } else { (0.05, 0.0) });
        heard.closed = returned as f32 / (RAYS * (BOUNCES - 1)) as f32;
        heard.size = if legs > 0 { length / legs as f32 / SOUND } else { 0.05 };
        heard
    }
}

/// Echoes of one kart, then what lingers.
pub struct Room {
    line: Vec<f32>,
    at: usize,
    now: Heard,
    dull: [Filter; 2],
    tail: [Vec<f32>; 4],
    place: [usize; 4],
    soft: [f32; 4],
}

impl Room {
    pub fn new() -> Self {
        Self {
            line: vec![0.0; 24_000], at: 0, now: Heard { sides: [(0.05, 0.0); 2], ..Heard::default() }, dull: Default::default(),
            tail: [1433, 1867, 2381, 2969].map(|n| vec![0.0; n]), place: [0; 4], soft: [0.0; 4],
        }
    }

    pub fn next(&mut self, x: f32, to: &Heard) -> [f32; 2] {
        let step = 1.0 / (0.09 * RATE);
        self.line[self.at] = x;
        let mut out = [0.0; 2];
        for side in 0..2 {
            let (now, to) = (&mut self.now.sides[side], to.sides[side]);
            now.0 += (to.0 - now.0) * step * 0.6;
            now.1 += (to.1 - now.1) * step;
            let back = (now.0 * RATE).clamp(1.0, 23_000.0);
            let (whole, part) = (back as usize, back.fract());
            let read = |n: usize| self.line[(self.at + 24_000 - n) % 24_000];
            let echo = read(whole) * (1.0 - part) + read(whole + 1) * part;
            out[side] = self.dull[side].run(echo, 900.0, 1.3).0 * now.1;
        }
        self.at = (self.at + 1) % 24_000;
        self.now.closed += (to.closed - self.now.closed) * step;
        let held = (0.35 + 0.9 * self.now.closed).min(0.82);
        let reads: [f32; 4] = std::array::from_fn(|i| self.tail[i][self.place[i]]);
        let sum: f32 = reads.iter().sum::<f32>() / 2.0;
        for i in 0..4 {
            let back = (reads[i] - sum) * held + x * 0.3;
            self.soft[i] += (back - self.soft[i]) * 0.16;
            self.tail[i][self.place[i]] = self.soft[i];
            self.place[i] = (self.place[i] + 1) % self.tail[i].len();
        }
        let wet = self.now.closed * 1.4;
        [out[0] + (reads[0] - reads[2]) * wet, out[1] + (reads[1] - reads[3]) * wet]
    }
}
