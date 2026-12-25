//! Slow changes that nobody asked for, each layer on its own, as the sliders of myNoise do.

use crate::synth::{RATE, Rng};

pub struct Slow { rng: Rng, now: f32, aim: f32, left: f32, /// From 0, always the same, to 1.
    pub much: f32 }

impl Slow {
    pub fn new(seed: u32, much: f32) -> Self {
        let mut rng = Rng(seed.wrapping_mul(2_654_435_761) | 1);
        for _ in 0..5 { rng.unit(); }
        let now = rng.noise();
        Self { rng, now, aim: now, left: 0.0, much }
    }
    /// From -1 to 1. A new goal comes every 4 to 14 s, and is reached without hurry.
    pub fn next(&mut self) -> f32 {
        self.left -= 1.0 / RATE;
        if self.left < 0.0 {
            self.left = 4.0 + 10.0 * self.rng.unit();
            self.aim = self.rng.noise();
        }
        self.now += (self.aim - self.now) / (2.5 * RATE);
        self.now * self.much
    }
}
