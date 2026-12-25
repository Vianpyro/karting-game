//! An engine made of explosions sent through a pipe, not of notes.

use crate::slow::Slow;
use crate::synth::{Engine, Filter, RATE, Rng, Timbre};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// The first try, kept to compare.
    Siren,
    /// One cylinder, as in a real kart.
    Single,
    /// Two cylinders that fire unevenly.
    Twin,
}

/// What makes an engine differ from the next one of its kind.
#[derive(Clone, Copy)]
pub struct Build {
    pub register: f32,
    /// The speed at which each gear reaches its highest revs.
    pub gears: [f32; 4],
    /// Seconds without push at each change.
    pub change: f32,
    /// Revs the start is taken at, with the clutch slipping.
    pub launch: f32,
    /// How much it wanders.
    pub wander: f32,
    /// Seconds the revs take to follow the kart.
    pub lag: f32,
    /// How often each second its driver lifts off a little.
    pub lifts: f32,
    /// How much its colour changes over time, up to 1.
    pub much: f32,
}

impl Build {
    pub const PLAIN: Self = Self { register: 1.0, gears: [0.30, 0.52, 0.78, 1.28], change: 0.11, launch: 0.0, wander: 0.035, lag: 0.0, lifts: 0.0, much: 1.0 };

    /// That of a place on the grid, always the same. Neighbours are far apart.
    pub fn of(place: usize) -> Self {
        let spread = |step: usize| ((place * step + step / 2) % 10) as f32 / 9.0 * 2.0 - 1.0;
        let first = 0.30 * (1.0 + 0.30 * spread(3));
        let second = 0.53 * (1.0 + 0.17 * spread(7));
        // Some go flat out in third, high up, and others in fourth, low down.
        let third = if place % 3 == 1 { 1.38 } else { 0.80 * (1.0 + 0.12 * spread(9)) };
        Self {
            register: 1.0 + 0.15 * spread(7),
            gears: [first, second, third, 1.28 * (1.0 + 0.09 * spread(3))],
            change: 0.12 + 0.04 * spread(9),
            launch: 0.52 + 0.20 * spread(1),
            wander: 0.055 + 0.015 * spread(3),
            lag: 0.45 + 0.40 * spread(7),
            lifts: 0.45 + 0.20 * spread(9),
            much: 1.0,
        }
    }
}

pub struct Motor {
    kind: Kind,
    old: Engine,
    build: Build,
    blip: f32,
    followed: f32,
    lift: f32,
    pub shifts: Vec<usize>,
    count: usize,
    pub heard_revs: f32,
    rng: Rng,
    gear: usize,
    /// Seconds left with the clutch down.
    shifting: f32,
    revs: f32,
    load: f32,
    wander: f32,
    calm: f32,
    last: f32,
    phase: f32,
    fired: usize,
    blast: f32,
    thump: f32,
    pop: f32,
    pipe: Vec<f32>,
    at: usize,
    damp: f32,
    bodies: [Filter; 3],
    tone: Filter,
    floor: Filter,
    trim: f32,
    level: Slow,
    tint: Slow,
}

fn glide(now: &mut f32, to: f32, seconds: f32) {
    *now += (to - *now) / (seconds * RATE);
}

impl Motor {
    pub fn new(kind: Kind, build: Build, seed: u32) -> Self {
        let mut motor = Self::raw(kind, build, seed);
        // The same loudness for every kind, or the loudest would win.
        let mut sum = 0.0;
        let count = 4.0 * RATE;
        for n in 0..count as usize {
            let x = motor.next(n as f32 / count, 1.0, 0.0);
            sum += x * x;
        }
        let trim = 0.13 / (sum / count).sqrt();
        Self { trim, ..Self::raw(kind, build, seed) }
    }

    fn raw(kind: Kind, build: Build, seed: u32) -> Self {
        let note = match kind { Kind::Single => 118.0, _ => 84.0 } * build.register;
        Self {
            kind, build, blip: 0.0, followed: 0.0, lift: 0.0, shifts: Vec::new(), count: 0, heard_revs: 0.0, old: Engine::new(Timbre::Petrol, build.register, seed), rng: Rng(seed * 7919 + 11),
            gear: 0, shifting: 0.0, revs: 0.2, load: 0.0, wander: 0.0, calm: 0.0, last: 0.0, phase: 0.0,
            fired: 0, blast: 0.0, thump: 0.0, pop: 0.0, pipe: vec![0.0; (RATE / (2.0 * note)) as usize], at: 0, damp: 0.0,
            bodies: Default::default(), tone: Default::default(), floor: Default::default(), trim: 1.0,
            level: Slow::new(seed * 17 + 1, build.much), tint: Slow::new(seed * 17 + 2, build.much),
        }
    }

    /// `speed` is 1 at the top speed of the road, `load` 1 when the engine pushes, `slip` how freely
    /// the wheels turn.
    pub fn next(&mut self, speed: f32, load: f32, slip: f32) -> f32 {
        if self.kind == Kind::Siren {
            return self.old.next(speed, load) * self.trim;
        }
        let dt = 1.0 / RATE;
        let noise = self.rng.noise();
        // A driver never holds the same speed exactly, nor does an engine.
        glide(&mut self.wander, noise * 14.0, 0.35);
        self.count += 1;
        if self.build.lag > 0.0 { glide(&mut self.followed, speed, self.build.lag) } else { self.followed = speed }
        // An engine freed by the wheels answers at once.
        let speed = if slip > 0.0 { speed.max(self.followed) } else { self.followed };
        if speed > 0.3 && self.rng.unit() < self.build.lifts / RATE { self.lift = 0.12 + 0.25 * self.rng.unit(); }
        self.lift -= 1.0 / RATE;
        let lifted = self.lift > 0.0;
        let load = if lifted { load * 0.25 } else { load };

        if self.gear + 1 < self.build.gears.len() && speed > self.build.gears[self.gear] * 0.97 {
            self.gear += 1;
            self.shifting = self.build.change;
            self.shifts.push(self.count);
        } else if self.gear > 0 && speed < self.build.gears[self.gear - 1] * 0.72 {
            self.gear -= 1;
            self.shifting = 0.07;
        }
        self.shifting = (self.shifting - dt).max(0.0);
        let load = if self.shifting > 0.0 { 0.05 } else { load };
        if self.last > 0.5 && load < 0.2 && self.rng.unit() < 0.6 {
            self.pop = 1.0;
        }
        self.last = load;
        glide(&mut self.load, load, 0.05);
        // On the grid, each driver tries the engine in their own time.
        if speed < 0.02 {
            if self.rng.unit() < 1.3 / RATE { self.blip = 0.25 + 0.35 * self.rng.unit(); }
        }
        self.blip -= self.blip / (0.16 * RATE);
        let clutch = if self.gear == 0 && speed > 0.02 { self.build.launch } else { 0.0 };
        let revs = (speed / self.build.gears[self.gear]).max(0.17).max(clutch) + self.blip + 0.14 * slip + self.build.wander * self.wander - if lifted { 0.16 } else { 0.0 };
        let seconds = if revs > self.revs { 0.07 } else { 0.10 };
        glide(&mut self.revs, revs, seconds);
        // An engine that has nothing new to say steps back.
        let news = ((revs - self.revs).abs() * 9.0 + slip * 0.7 + self.pop).min(1.0);
        if news > self.calm { glide(&mut self.calm, news, 0.08) } else { glide(&mut self.calm, news, 1.6) }

        self.heard_revs = self.revs * self.build.register * if self.kind == Kind::Single { 62.0 } else { 43.0 };
        let sound = self.burn(noise);
        let presence = 0.55 + 0.45 * self.calm;
        sound * presence * self.trim * 10.0_f32.powf(0.15 * self.level.next())
    }

    fn burn(&mut self, noise: f32) -> f32 {
        // Turns of a whole cycle, in which each cylinder fires once.
        let (most, firing): (f32, &[f32]) = match self.kind { Kind::Single => (62.0, &[0.0]), _ => (43.0, &[0.0, 0.41]) };
        let before = self.phase;
        self.phase += self.revs * most * self.build.register / RATE;
        let next = firing.get(self.fired).copied().unwrap_or(1.0);
        if before < next && self.phase >= next && self.fired < firing.len() || self.phase >= 1.0 {
            if self.phase >= 1.0 {
                self.phase -= 1.0;
                self.fired = 0;
            }
            self.fired += 1;
            let weak = if self.load < 0.3 && self.rng.unit() < 0.25 { 0.35 } else { 1.0 };
            self.thump = (0.45 + 0.55 * self.load) * self.rng.about(0.3) * weak;
            self.blast = self.thump * (0.5 + 0.5 * self.load) * self.rng.about(0.4);
            if self.pop > 0.1 && self.rng.unit() < 0.35 {
                self.blast += self.pop * 0.9;
                self.pop *= 0.55;
            }
            // Moved a little, so that no two cycles are alike.
            self.phase += self.rng.noise() * 0.018;
        }
        // An explosion lasts as long at any revs, which is what a note does not do.
        self.thump -= self.thump / (0.0028 * RATE);
        self.blast -= self.blast / (0.0065 * RATE);
        let x = self.thump * 0.8 + self.blast * noise * 0.9;

        let back = self.pipe[self.at];
        self.damp += (back - self.damp) * 0.22;
        let out = x - 0.62 * self.damp;
        self.pipe[self.at] = out;
        self.at = (self.at + 1) % self.pipe.len();

        let mut body = 0.35 * out;
        for (filter, (hertz, level)) in self.bodies.iter_mut().zip([(135.0, 1.0), (290.0, 0.75), (610.0, 0.5)]) {
            body += filter.run(out, hertz, 0.35).1 * level;
        }
        let (low, _) = self.tone.run(body, (500.0 + 900.0 * self.load) * (1.0 + 0.4 * self.tint.next()), 1.2);
        // Without what no speaker plays.
        let (deep, _) = self.floor.run(low, 45.0, 1.4);
        (low - deep).tanh()
    }

}
