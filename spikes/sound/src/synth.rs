//! Every sound is computed, sample by sample. No file, no loop.

use std::f32::consts::TAU;

pub const RATE: f32 = 48_000.0;

pub struct Rng(pub u32);
impl Rng {
    pub fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
    pub fn noise(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
    /// Around 1.
    pub fn about(&mut self, share: f32) -> f32 {
        1.0 + self.noise() * share
    }
}

/// State variable filter: low and band outputs.
#[derive(Default, Clone, Copy)]
pub struct Filter {
    low: f32,
    band: f32,
}
impl Filter {
    pub fn run(&mut self, x: f32, cutoff: f32, damping: f32) -> (f32, f32) {
        let g = (std::f32::consts::PI * cutoff / RATE).tan();
        let a = 1.0 / (1.0 + g * (g + damping));
        let band = a * (self.band + g * (x - self.low));
        let low = self.low + g * band;
        self.band = 2.0 * band - self.band;
        self.low = 2.0 * low - self.low;
        (low, band * damping)
    }
}

fn glide(now: &mut f32, to: f32, seconds: f32) {
    *now += (to - *now) * (1.0 - (-1.0 / (seconds * RATE)).exp());
}

#[derive(Clone, Copy, PartialEq)]
pub enum Timbre {
    /// Small muffled four-stroke.
    Petrol,
    /// Wound-up toy, close to an electric motor.
    Electric,
    /// Round purr, almost a held note.
    Purr,
}

pub struct Engine {
    timbre: Timbre,
    /// Register of this kart, around 1.
    register: f32,
    phase: f32,
    slow: f32,
    wobble: f32,
    beat: f32,
    pitch: f32,
    load: f32,
    a: Filter,
    b: Filter,
    rng: Rng,
}
impl Engine {
    pub fn new(timbre: Timbre, register: f32, seed: u32) -> Self {
        Self {
            timbre, register, phase: 0.0, slow: 0.0, wobble: 0.0, beat: 1.0, pitch: 0.0, load: 0.0,
            a: Filter::default(), b: Filter::default(), rng: Rng(seed * 7919 + 1),
        }
    }
    /// `speed` is 1 at the top speed of the road, `load` 1 when the engine pushes.
    pub fn next(&mut self, speed: f32, load: f32) -> f32 {
        glide(&mut self.pitch, speed.clamp(0.0, 1.4), 0.08);
        glide(&mut self.load, load, 0.12);
        let (pitch, load) = (self.pitch, self.load);
        self.slow = (self.slow + 0.31 * self.register / RATE).fract();
        let noise = self.rng.noise();
        glide(&mut self.wobble, noise, 0.02);
        let drift = 1.0 + 0.006 * (self.slow * TAU).sin() + 0.25 * self.wobble * 0.1;
        let base = match self.timbre {
            Timbre::Petrol => 46.0 + 74.0 * pitch,
            Timbre::Electric => 70.0 + 150.0 * pitch,
            Timbre::Purr => 65.0 + 65.0 * pitch,
        } * self.register * drift;
        self.phase += base / RATE;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            self.beat = self.rng.about(0.12);
        }
        let turn = |n: f32| (self.phase * n * TAU).sin();
        match self.timbre {
            Timbre::Petrol => {
                // Two explosions a cycle, one weaker, never exactly alike.
                let half = (self.phase * 2.0).fract();
                let strength = if self.phase < 0.5 { 1.0 } else { 0.72 };
                let puff = (-half * 5.0).exp() * (half * 40.0).min(1.0) * strength * self.beat - 0.17;
                let air = noise * 0.10 * (0.3 + load) * (-half * 3.0).exp();
                let (x, _) = self.a.run(puff + air, 330.0 + 260.0 * load + 160.0 * pitch, 1.1);
                let (x, _) = self.b.run(x, 900.0, 1.3);
                x * (0.55 + 0.3 * load)
            }
            Timbre::Electric => {
                let x = 0.5 * turn(1.0) + 0.28 * turn(2.0) + 0.16 * turn(3.0) * load
                    + 0.05 * turn(7.0) * load + 0.03 * noise;
                let (x, _) = self.a.run(x, 500.0 + 500.0 * load, 1.2);
                x * (0.35 + 0.25 * load)
            }
            Timbre::Purr => {
                let tremble = 1.0 + 0.22 * (self.phase * 0.5 * TAU).sin() * self.beat;
                let x = (0.55 * turn(1.0) + 0.42 * turn(2.0) + 0.2 * turn(3.0) + 0.1 * turn(4.0)) * tremble
                    + 0.05 * self.wobble * 8.0;
                let (x, _) = self.a.run(x, 380.0 + 220.0 * load, 1.4);
                x * (0.45 + 0.2 * load)
            }
        }
    }
}

/// The tyres of a drift. `level` is 0 without one, then 1, 2 and 3 with its charge.
pub struct Slide {
    gain: f32,
    centre: f32,
    flutter: f32,
    phase: f32,
    a: Filter,
    b: Filter,
    rng: Rng,
}
impl Slide {
    pub fn new(seed: u32) -> Self {
        Self { gain: 0.0, centre: 420.0, flutter: 0.0, phase: 0.0, a: Filter::default(), b: Filter::default(), rng: Rng(seed * 104729 + 3) }
    }
    pub fn next(&mut self, level: u8) -> f32 {
        glide(&mut self.gain, if level > 0 { 1.0 } else { 0.0 }, if level > 0 { 0.05 } else { 0.09 });
        glide(&mut self.centre, 400.0 + 170.0 * f32::from(level), 0.07);
        if self.gain < 1e-4 {
            return 0.0;
        }
        let noise = self.rng.noise();
        glide(&mut self.flutter, noise, 0.012);
        let (_, band) = self.a.run(noise, self.centre * (1.0 + 1.2 * self.flutter), 0.45);
        // The charge is a held hum under the tyres, a fifth higher at each level.
        let hum = 147.0 * [1.0, 1.0, 1.5, 2.0][usize::from(level.min(3))];
        self.phase = (self.phase + hum / RATE).fract();
        let tone = if level > 1 { (self.phase * TAU).sin() * 0.16 } else { 0.0 };
        let (low, _) = self.b.run(band * 1.5 + tone, 1500.0, 1.3);
        low * self.gain * (0.75 + 2.0 * self.flutter)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shot {
    /// Length in seconds.
    Boost(f32),
    /// From 0 to 1.
    Hit(f32),
    Landing,
    Fall,
    Back,
    Count,
    Go,
}

/// Draws a recipe for each sound, never the same twice in a row.
pub struct Deck { pub rng: Rng, last: [usize; 7] }
impl Deck {
    pub fn new(seed: u32) -> Self { Self { rng: Rng(seed), last: [9; 7] } }
    fn draw(&mut self, shot: Shot) -> usize {
        let (kind, recipes) = match shot { Shot::Boost(_) => (0, 3), Shot::Hit(_) => (1, 5), Shot::Landing => (2, 3), Shot::Fall => (3, 3), Shot::Back => (4, 2), Shot::Count | Shot::Go => return 0 };
        let mut drawn = (self.rng.unit() * recipes as f32) as usize % recipes;
        if drawn == self.last[kind] { drawn = (drawn + 1) % recipes; }
        self.last[kind] = drawn;
        drawn
    }
}

pub struct Voice {
    shot: Shot,
    recipe: usize,
    /// Two chances of this very sound, from 0 to 1.
    luck: [f32; 2],
    pub gain: [f32; 2],
    pitch: f32,
    at: f32,
    phase: f32,
    a: Filter,
    b: Filter,
    rng: Rng,
}
impl Voice {
    pub fn new(shot: Shot, gain: [f32; 2], deck: &mut Deck) -> Self {
        let recipe = deck.draw(shot);
        let rng = &mut deck.rng;
        let level = match shot { Shot::Count | Shot::Go => 1.0, _ => rng.about(0.15) };
        let pitch = match shot { Shot::Count | Shot::Go => 1.0, _ => rng.about(0.12) };
        let luck = [rng.unit(), rng.unit()];
        Self {
            shot, recipe, luck, gain: gain.map(|g| g * level), pitch, at: 0.0, phase: 0.0,
            a: Filter::default(), b: Filter::default(), rng: Rng((rng.unit() * 1e9) as u32 | 1),
        }
    }
    pub fn length(&self) -> f32 {
        match self.shot {
            Shot::Boost(s) => s + 0.5,
            Shot::Hit(_) => 0.6,
            Shot::Landing => 0.5,
            Shot::Fall => 1.1,
            Shot::Back => 0.6,
            Shot::Count => 0.9,
            Shot::Go => 1.6,
        }
    }
    pub fn wait(&mut self, seconds: f32) {
        self.at = -seconds;
    }
    pub fn is_over(&self) -> bool {
        self.at > self.length()
    }
    fn tone(&mut self, hertz: f32) -> f32 {
        self.phase = (self.phase + hertz * self.pitch / RATE).fract();
        (self.phase * TAU).sin()
    }
    pub fn next(&mut self) -> f32 {
        let t = self.at;
        self.at += 1.0 / RATE;
        if t < 0.0 {
            return 0.0;
        }
        let noise = self.rng.noise();
        let rise = (t * 250.0).min(1.0);
        let [luck, other] = self.luck;
        // A short blow at a moment, which fades in so many seconds.
        let blow = |at: f32, fade: f32| if t < at { 0.0 } else { ((t - at) * 900.0).min(1.0) * (-(t - at) / fade).exp() };
        match (self.shot, self.recipe) {
            // A hollow plastic shell.
            (Shot::Hit(force), 1) => {
                let x = noise * blow(0.0, 0.010);
                let shell = self.a.run(x, (270.0 + 90.0 * luck) * self.pitch, 0.10).1 * 3.2 + self.b.run(x, (520.0 + 200.0 * other) * self.pitch, 0.14).1 * 1.8;
                (shell + self.tone(82.0) * blow(0.0, 0.05) * 0.6) * (0.25 + 0.75 * force)
            }
            // It bounces once or twice.
            (Shot::Hit(force), 2) => {
                let gap = 0.045 + 0.05 * luck;
                let blows = blow(0.0, 0.018) + 0.6 * blow(gap, 0.015) + 0.35 * blow(gap * (1.7 + 0.3 * other), 0.012);
                (self.a.run(noise * blows, 480.0 * self.pitch, 0.7).1 * 2.2 + self.tone(105.0) * blow(0.0, 0.06) * 0.7) * (0.25 + 0.75 * force)
            }
            // Rubber: low and soft.
            (Shot::Hit(force), 3) => {
                let body = self.tone(62.0 + 30.0 * (-t * 25.0).exp()) * blow(0.0, 0.11 + 0.05 * luck);
                (body * 1.1 + self.a.run(noise, 240.0, 1.0).0 * blow(0.0, 0.05)) * (0.3 + 0.7 * force)
            }
            // Two shells that rub.
            (Shot::Hit(force), 4) => {
                let rub = self.a.run(noise, (650.0 - 900.0 * t) * self.pitch, 0.6).1 * blow(0.015, 0.05 + 0.05 * luck) * (0.7 + 0.3 * (t * (60.0 + 40.0 * other) * TAU).sin());
                (rub * 1.5 + self.tone(110.0) * blow(0.0, 0.035)) * (0.25 + 0.75 * force)
            }
            // Two breaths, the second one stronger.
            (Shot::Boost(seconds), 1) => {
                let end = (1.0 - ((t - seconds) / 0.5).clamp(0.0, 1.0)).powi(2);
                let second = 0.10 + 0.05 * luck;
                let swell = (blow(0.0, 0.05) * 0.8 + if t > second { ((t - second) / 0.06).min(1.0) } else { 0.0 }) * end;
                let (low, band) = self.a.run(noise, (300.0 + 650.0 * (-t * 1.6).exp()) * self.pitch, 0.6);
                let body = self.tone(74.0);
                self.b.run(low * 0.6 + band * 0.8 + body * 0.3, 1300.0, 1.3).0 * swell
            }
            // A small turbine that flutters as it gives up.
            (Shot::Boost(seconds), 2) => {
                let end = (1.0 - ((t - seconds) / 0.5).clamp(0.0, 1.0)).powi(2);
                let flutter = 1.0 - 0.45 * (t / seconds).min(1.0) * (0.5 + 0.5 * (t * (13.0 + 8.0 * luck) * TAU).sin());
                let (_, band) = self.a.run(noise, (380.0 + 420.0 * (t / 0.25).min(1.0)) * self.pitch, 0.35);
                let body = self.tone(56.0);
                self.b.run(band * 1.5 + body * 0.3, 1400.0, 1.3).0 * (t / 0.12).min(1.0) * flutter * end
            }
            // The front wheels, then the back ones.
            (Shot::Landing, 1) => {
                let gap = 0.045 + 0.04 * luck;
                let blows = blow(0.0, 0.03) * 0.7 + blow(gap, 0.04);
                self.a.run(noise * blows, 210.0 * self.pitch, 0.6).1 * 2.4 + self.tone(74.0) * blow(gap, 0.06) * 0.5
            }
            // The springs give.
            (Shot::Landing, 2) => {
                let spring = 1.0 + 0.12 * (t * (9.0 + 4.0 * luck) * TAU).sin() * (-t * 6.0).exp();
                self.tone(78.0 * spring) * blow(0.0, 0.10) * 0.7 + self.a.run(noise, 420.0, 0.9).0 * blow(0.0, 0.03)
            }
            // Surprised first, then down.
            (Shot::Fall, 1) => {
                let hertz = 300.0 + 170.0 * (t * 9.0).min(1.5).sin() - 260.0 * (t - 0.2).max(0.0);
                self.tone(hertz.max(70.0)) * 0.4 * (t / 0.03).min(1.0) * (1.0 - t / 1.1).max(0.0).powf(1.3)
            }
            // Only the wind.
            (Shot::Fall, 2) => {
                let (_, band) = self.a.run(noise, (900.0 * (-t * 1.4).exp() + 120.0) * self.pitch * (1.0 + 0.12 * (t * 5.0 * TAU).sin()), 0.3);
                band * 1.8 * (t / 0.12).min(1.0) * (1.0 - t / 1.1).max(0.0)
            }
            (Shot::Back, 1) => {
                let (n, hertz) = match t { t if t < 0.08 => (0.0, 196.0), t if t < 0.16 => (0.08, 247.0), _ => (0.16, 294.0) };
                self.tone(hertz) * 0.45 * (-(t - n) * 9.0).exp() * (t * 120.0).min(1.0)
            }
            (Shot::Boost(seconds), _) => {
                let swell = (t / 0.09).min(1.0) * (1.0 - ((t - seconds) / 0.5).clamp(0.0, 1.0)).powi(2);
                let cutoff = 260.0 + 900.0 * (-(t - 0.12).max(0.0) * 2.2).exp() * (t / 0.12).min(1.0);
                let (low, band) = self.a.run(noise, cutoff * self.pitch, 0.7);
                let body = self.tone(62.0 + 40.0 * (-t * 3.0).exp()) * 0.35;
                let (x, _) = self.b.run(low * 0.7 + band * 0.7 + body, 1400.0, 1.3);
                x * swell
            }
            (Shot::Hit(force), _) => {
                let body = self.tone(95.0 + 85.0 * (-t * 45.0).exp()) * (-t * 13.0).exp();
                let (knock, _) = self.a.run(noise, 420.0 + 500.0 * force, 0.8);
                (body * 0.9 + knock * 1.4 * (-t * 55.0).exp()) * rise * (0.25 + 0.75 * force)
            }
            (Shot::Landing, _) => {
                let body = self.tone(70.0 + 50.0 * (-t * 40.0).exp()) * (-t * 16.0).exp();
                let (dust, _) = self.a.run(noise, 350.0, 1.0);
                (body * 0.6 + dust * 0.8 * (-t * 22.0).exp()) * rise
            }
            (Shot::Fall, _) => {
                let hertz = 420.0 * (-t * 1.5).exp() * (1.0 + 0.02 * (t * 6.5 * TAU).sin());
                let x = self.tone(hertz);
                let (air, _) = self.a.run(noise, 500.0 * (-t).exp(), 0.8);
                (x * 0.45 + air * 0.35) * (t / 0.05).min(1.0) * (1.0 - t / 1.1).max(0.0).powf(1.5)
            }
            (Shot::Back, _) => {
                let hertz = if t < 0.11 { 196.0 } else { 294.0 };
                self.tone(hertz) * 0.45 * (-(if t < 0.11 { t } else { t - 0.11 }) * 9.0).exp() * (t * 120.0).min(1.0)
            }
            (Shot::Count | Shot::Go, _) => {
                let (hertz, fade) = if self.shot == Shot::Count { (220.0, 6.0) } else { (329.6, 3.0) };
                let x = self.tone(hertz);
                // The second partial of a wooden bar, gone at once.
                let bar = (self.phase * 4.0 * TAU).sin() * (-t * 40.0).exp() * 0.25;
                (x + bar) * 0.6 * (-t * fade).exp() * rise
            }
        }
    }
}

/// Holds peaks under the ceiling, seeing them 5 ms before they come out.
pub struct Limiter {
    waiting: std::collections::VecDeque<[f32; 2]>,
    gain: f32,
    pub lowest: f32,
}
impl Limiter {
    const CEILING: f32 = 0.5;
    pub fn new() -> Self {
        Self { waiting: [[0.0; 2]; 240].into(), gain: 1.0, lowest: 1.0 }
    }
    pub fn next(&mut self, x: [f32; 2]) -> [f32; 2] {
        self.waiting.push_back(x);
        let peak = self.waiting.iter().flatten().fold(0.0_f32, |m, v| m.max(v.abs()));
        let wanted = (Self::CEILING / peak.max(1e-6)).min(1.0);
        let seconds = if wanted < self.gain { 0.001 } else { 0.25 };
        glide(&mut self.gain, wanted, seconds);
        self.lowest = self.lowest.min(self.gain);
        let out = self.waiting.pop_front().unwrap_or_default();
        out.map(|v| (v * self.gain).clamp(-Self::CEILING, Self::CEILING))
    }
}
