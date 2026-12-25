//! What the wheels say of the ground: a low bed, and grains hit one by one. One row per terrain.

use crate::slow::Slow;
use crate::synth::{Filter, RATE, Rng};

#[derive(Clone, Copy, Debug)]
pub struct Terrain {
    pub name: &'static str,
    /// The bed: its pitch in hertz and its level.
    bed: (f32, f32),
    /// Grains for each metre, the range of their pitch, how long they last in seconds, their level.
    grains: (f32, [f32; 2], f32, f32),
    /// Thuds of the wheels for each metre, and their level.
    bumps: (f32, f32),
    /// The slide of a drift: its pitch, its level.
    slide: (f32, f32),
    /// How bright the engine stays.
    engine: f32,
}

pub const ROAD: Terrain = Terrain { name: "route", bed: (230.0, 0.30), grains: (0.8, [180.0, 420.0], 0.006, 0.30), bumps: (0.05, 0.25), slide: (560.0, 1.0), engine: 1.0 };
pub const TERRAINS: [Terrain; 6] = [
    ROAD,
    // Gravel: many short scrapes, and a road that is not flat.
    Terrain { name: "terre", bed: (150.0, 0.55), grains: (7.0, [170.0, 620.0], 0.0070, 0.80), bumps: (0.22, 0.9), slide: (430.0, 1.1), engine: 0.9 },
    Terrain { name: "herbe", bed: (480.0, 0.26), grains: (5.0, [350.0, 750.0], 0.014, 0.28), bumps: (0.12, 0.6), slide: (640.0, 0.5), engine: 0.75 },
    Terrain { name: "sable", bed: (330.0, 0.62), grains: (3.0, [250.0, 600.0], 0.012, 0.25), bumps: (0.04, 0.4), slide: (300.0, 1.1), engine: 0.55 },
    Terrain { name: "route mouillee", bed: (520.0, 0.42), grains: (4.0, [380.0, 800.0], 0.008, 0.30), bumps: (0.05, 0.2), slide: (820.0, 0.7), engine: 0.9 },
    // Almost nothing rolls: a thin scrape, which the drift brings out.
    Terrain { name: "glace", bed: (900.0, 0.045), grains: (1.2, [1100.0, 2200.0], 0.003, 0.10), bumps: (0.0, 0.0), slide: (1500.0, 0.38), engine: 0.8 },
];

#[derive(Clone, Copy, Default)]
struct Grain { body: Filter, hertz: f32, level: f32, fade: f32 }

pub struct Wheels {
    rng: Rng,
    bed: Filter,
    slide: Filter,
    soft: Filter,
    bed_now: (f32, f32),
    slide_now: (f32, f32),
    slip: f32,
    speed: f32,
    swell: f32,
    grains: [Grain; 12],
    bump: Grain,
    /// Levels of the player, for the bed and the grains.
    pub levels: [f32; 2],
    slow: [Slow; 3],
    next: usize,
    pub engine: f32,
}

impl Wheels {
    pub fn new(seed: u32, much: f32) -> Self {
        Self {
            rng: Rng(seed * 15_485_863 + 5), bed: Filter::default(), slide: Filter::default(), soft: Filter::default(),
            bed_now: ROAD.bed, slide_now: ROAD.slide, slip: 0.0, speed: 0.0, swell: 0.0, grains: Default::default(), bump: Grain::default(), levels: [1.0; 2], slow: std::array::from_fn(|i| Slow::new(seed * 31 + i as u32, much)), next: 0, engine: 1.0,
        }
    }

    /// `speed` is 1 at the top speed of the road, `drift` 1 when sliding.
    pub fn next(&mut self, on: &Terrain, speed: f32, drift: f32) -> f32 {
        // About a tenth of a second from one ground to the next.
        let step = 1.0 / (0.06 * RATE);
        let near = |now: &mut f32, to: f32| *now += (to - *now) * step;
        near(&mut self.bed_now.0, on.bed.0);
        near(&mut self.bed_now.1, on.bed.1);
        near(&mut self.slide_now.0, on.slide.0);
        near(&mut self.slide_now.1, on.slide.1);
        near(&mut self.engine, on.engine);
        near(&mut self.slip, drift);
        near(&mut self.speed, speed.clamp(0.0, 1.4));
        let speed = self.speed;
        let [bed_drift, grain_drift, pitch_drift] = std::array::from_fn(|i| self.slow[i].next());
        let noise = self.rng.noise();
        self.swell += (noise * 9.0 - self.swell) / (0.11 * RATE);
        let uneven = (1.0 + 2.2 * self.swell).clamp(0.3, 1.9);

        let (_, bed) = self.bed.run(noise, self.bed_now.0 * (0.7 + 0.5 * speed) * (1.0 + 0.3 * pitch_drift), 0.9);
        let bed = bed * self.bed_now.1 * speed.powf(1.3) * uneven * 10.0_f32.powf(0.25 * bed_drift) * self.levels[0];
        let (_, slide) = self.slide.run(noise, self.slide_now.0 * (1.0 + 0.5 * self.swell), 0.5);
        let slide = slide * self.slide_now.1 * self.slip * uneven * 0.55;

        let (often, [low, high], ring, level) = on.grains;
        let metres = speed * 25.0 / RATE;
        if self.rng.unit() < metres * often * (1.0 + 0.6 * grain_drift) * (1.0 + 1.5 * self.slip) {
            let u = self.rng.unit();
            self.grains[self.next] = Grain { body: self.grains[self.next].body, hertz: low * (high / low).powf(u), level: level * (0.3 + 0.7 * self.rng.unit()) * (0.4 + 0.6 * speed), fade: 1.0 / (ring * RATE) };
            self.next = (self.next + 1) % self.grains.len();
        }
        let (often, level) = on.bumps;
        if self.rng.unit() < metres * often {
            self.bump = Grain { body: self.bump.body, hertz: 65.0 + 45.0 * self.rng.unit(), level: level * (0.3 + 0.7 * self.rng.unit()) * speed, fade: 1.0 / (0.035 * RATE) };
        }
        // A grain is a scrape, never a note: noise through a wide band.
        let mut hits = 0.0;
        for grain in self.grains.iter_mut().filter(|g| g.level > 1e-4) {
            hits += grain.body.run(noise * grain.level, grain.hertz, 0.9).1 * 1.6;
            grain.level -= grain.level * grain.fade;
        }
        hits *= self.levels[1];
        let thud = self.bump.body.run(noise * self.bump.level, self.bump.hertz, 0.8).1 * 5.0 * self.levels[0];
        self.bump.level -= self.bump.level * self.bump.fade;
        // Nothing sharp, whatever the ground.
        self.soft.run(bed + slide + hits + thud, 1150.0, 1.4).0
    }
}
