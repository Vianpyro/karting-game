//! Where a sound comes from, for one listener: the delay and the shadow of a head (Brown and Duda,
//! 1998), the dull sound of what is behind, and the time sound takes to come.

use glam::Vec3;

use crate::synth::{Filter, RATE};

const HEAD: f32 = 0.0875;
const SOUND: f32 = 343.0;
const LINE: usize = 16_384;

pub struct Listener { pub at: Vec3, pub facing: Vec3 }

pub struct Source {
    line: Vec<f32>,
    at: usize,
    back: [f32; 2],
    shade: [f32; 2],
    last: [f32; 2],
    out: [f32; 2],
    behind: Filter,
    dull: f32,
    fresh: bool,
}

impl Source {
    pub fn new() -> Self {
        Self { line: vec![0.0; LINE], at: 0, back: [0.0; 2], shade: [1.0; 2], last: [0.0; 2], out: [0.0; 2], behind: Filter::default(), dull: 9000.0, fresh: true }
    }

    /// Where it goes now: delays in samples and shadows, for each ear, then the cutoff. `free` is the
    /// distance that counts for nothing, that of the listener's own kart.
    pub fn aim(ear: &Listener, at: Vec3, free: f32) -> ([f32; 2], [f32; 2], f32) {
        let way = at - ear.at;
        let far = way.length();
        let way = way.normalize_or(ear.facing);
        let right = ear.facing.cross(Vec3::Y).normalize_or(Vec3::X);
        let side = way.dot(right).clamp(-1.0, 1.0);
        let front = way.dot(ear.facing);
        let travel = (far - free).clamp(0.0, 100.0) / SOUND;
        let mut delays = [0.0; 2];
        let mut shades = [0.0; 2];
        for (ear, sign) in [(0, -1.0_f32), (1, 1.0)] {
            // The angle between the sound and this ear.
            let angle = (side * sign).acos();
            let late = if angle < std::f32::consts::FRAC_PI_2 { -angle.cos() } else { angle - std::f32::consts::FRAC_PI_2 };
            delays[ear] = (travel + (late + 1.0) * HEAD / SOUND) * RATE;
            let shade = 1.05 + 0.95 * (angle / 150.0_f32.to_radians() * std::f32::consts::PI).min(std::f32::consts::PI).cos();
            shades[ear] = shade;
        }
        (delays, shades, if front < 0.0 { 9000.0 * (0.07_f32).powf(-front) } else { 9000.0 })
    }

    pub fn next(&mut self, x: f32, (delays, shades, dull): &([f32; 2], [f32; 2], f32)) -> [f32; 2] {
        if self.fresh {
            (self.back, self.shade, self.dull, self.fresh) = (*delays, *shades, *dull, false);
        }
        self.dull += (dull - self.dull) * 0.0006;
        self.line[self.at] = self.behind.run(x, self.dull, 1.4).0;
        let beta = 2.0 * SOUND / HEAD;
        let k = 2.0 * RATE;
        let out = std::array::from_fn(|ear| {
            self.back[ear] += (delays[ear] - self.back[ear]) * 0.0006;
            self.shade[ear] += (shades[ear] - self.shade[ear]) * 0.0006;
            let back = self.back[ear].clamp(0.0, LINE as f32 - 2.0);
            let (whole, part) = (back as usize, back.fract());
            let read = |n: usize| self.line[(self.at + LINE - n) % LINE];
            let x = read(whole) * (1.0 - part) + read(whole + 1) * part;
            // (alpha s + beta) / (s + beta), by the bilinear transform.
            let alpha = self.shade[ear];
            // A real head hardly shades an engine, too low for it: helped here so that the side is heard.
            let near = 0.60 + 0.40 * (alpha - 0.1) / 1.9;
            let y = ((alpha * k + beta) * x + (beta - alpha * k) * self.last[ear] - (beta - k) * self.out[ear]) / (k + beta);
            self.last[ear] = x;
            self.out[ear] = y;
            // As loud in front as without ears.
            y * near * 1.3
        });
        self.at = (self.at + 1) % LINE;
        out
    }
}
