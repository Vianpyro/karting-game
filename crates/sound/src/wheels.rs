//! What the wheels tell of the ground: a low bed, and grains hit one by one.

use crate::signal::{Around, Dice, Filter, Wander, fade, pace};
use crate::taste::{Layer, Taste};
use crate::{BLOCK, PERIOD};

/// One kind of ground. Another one only needs another of these.
#[derive(Debug, PartialEq)]
pub struct Terrain {
    /// The even part, in hertz, and how much of it.
    pub bed: (f32, f32),
    /// Short scrapes. Never a note, or they sound like bubbles.
    pub grains: Grains,
    /// Thuds of the wheels for each metre, and how strong.
    pub bumps: (f32, f32),
    /// How much the tyres squeal in a drift, from 0 to 1. Loose ground lets them slide.
    pub squeal: f32,
}

#[derive(Debug, PartialEq)]
pub struct Grains {
    pub per_metre: f32,
    /// In hertz.
    pub pitch: Around,
    /// How long each one lasts.
    pub seconds: f32,
    pub level: f32,
}

pub static ROAD: Terrain = Terrain {
    bed: (230.0, 0.30),
    grains: Grains {
        per_metre: 0.8,
        pitch: Around::new(300.0, 0.4),
        seconds: 0.006,
        level: 0.30,
    },
    bumps: (0.05, 0.25),
    squeal: 1.0,
};

pub static GRAVEL: Terrain = Terrain {
    bed: (150.0, 0.55),
    grains: Grains {
        per_metre: 7.0,
        pitch: Around::new(395.0, 0.57),
        seconds: 0.007,
        level: 0.80,
    },
    bumps: (0.22, 0.9),
    squeal: 0.3,
};

/// The top speed on the road, in metres per second.
const TOP_SPEED: f32 = 25.0;

struct Grain {
    body: Filter,
    level: f32,
    fade: f32,
}

impl Grain {
    fn silent() -> Self {
        Self {
            body: Filter::default(),
            level: 0.0,
            fade: 0.0,
        }
    }

    fn next(&mut self, noise: f32) -> f32 {
        let x = self.body.band(noise * self.level);
        self.level *= self.fade;
        x
    }
}

/// The last grains struck, which ring together.
struct Shower {
    grains: [Grain; 12],
    next: usize,
}

impl Shower {
    fn new() -> Self {
        Self {
            grains: std::array::from_fn(|_| Grain::silent()),
            next: 0,
        }
    }

    fn strike(&mut self, hertz: f32, seconds: f32, level: f32) {
        let grain = &mut self.grains[self.next];
        grain.body.tune(hertz, 0.9);
        grain.level = level;
        grain.fade = fade(seconds);
        self.next = (self.next + 1) % self.grains.len();
    }

    fn next(&mut self, noise: f32) -> f32 {
        let ringing = self.grains.iter_mut().filter(|grain| grain.level > 1e-4);
        ringing.map(|grain| grain.next(noise)).sum()
    }
}

/// Nothing sharp comes from any ground, in hertz.
const CUT: f32 = 1150.0;
/// Sparks are brighter than any ground, and still not shrill.
const SPARK_CUT: f32 = 4200.0;
/// How much of them a full charge brings, next to the tyres.
const ELECTRIC: f32 = 0.4;

/// An electric arc, which catches and breaks, and buzzes while it holds.
struct Sparks {
    dice: Dice,
    is_lit: bool,
    /// Seconds before it breaks or catches again.
    left: f32,
    /// What this arc is multiplied by, in loudness and in pitch.
    strength: f32,
    pitch: f32,
    glow: f32,
    phase: f32,
    grains: Shower,
    crisp: Filter,
}

impl Sparks {
    fn new(seed: u32) -> Self {
        Self {
            dice: Dice::new(seed),
            is_lit: false,
            left: 0.0,
            strength: 0.0,
            pitch: 1.0,
            glow: 0.0,
            phase: 0.0,
            grains: Shower::new(),
            crisp: Filter::default(),
        }
    }

    fn next(&mut self, charge: f32) -> f32 {
        self.left -= PERIOD;
        if self.left < 0.0 {
            self.is_lit = !self.is_lit;
            let luck = self.dice.unit();
            self.left = if self.is_lit {
                0.015 + 0.09 * luck * luck + 0.03 * charge
            } else {
                0.008 + (0.07 - 0.045 * charge) * luck
            };
            if self.is_lit {
                self.strength = 0.45 + 0.55 * self.dice.unit();
                self.pitch = 1.0 + 0.3 * self.dice.noise();
            }
        }
        let glow = if self.is_lit { self.strength } else { 0.0 };
        self.glow += (glow - self.glow) * (PERIOD / 0.001);

        let hertz = (1700.0 + 1500.0 * charge) * self.pitch;
        self.phase += (95.0 + 75.0 * charge) * PERIOD;
        if self.phase >= 1.0 {
            // No two beats are as long, or it would be a note.
            self.phase = 0.22 * self.dice.unit();
            let level = self.glow * (0.6 + 0.4 * self.dice.unit());
            self.grains
                .strike(hertz, 0.0016, (6.0 + 3.0 * charge) * level);
        }
        if self.dice.strikes(9.0 + 14.0 * charge) {
            self.grains
                .strike(1.5 * hertz, 0.0009, 9.0 * self.dice.unit());
        }
        // A steady push makes the beats alike, which buzzes. Noise alone would hiss.
        let sound = self.grains.next(0.6 + 0.6 * self.dice.noise());
        let sound = self.crisp.low(sound);
        // Rounded, so that a strong one does not turn the engine down.
        sound / (1.0 + 1.5 * sound.abs())
    }
}

/// Tyres that slide. The rubber grips and lets go hundreds of times each second, never evenly, or
/// it would be a note.
struct Skid {
    dice: Dice,
    tyres: [Tyre; 2],
    /// How hard the rubber rubs now, from 0 to 1, and what it goes to.
    rub: f32,
    next_rub: f32,
    /// Seconds before that changes.
    left: f32,
    body: Filter,
    rubber: Filter,
}

#[derive(Clone, Copy)]
struct Tyre {
    /// Beside the other one.
    pitch: f32,
    phase: f32,
    /// How long and how strong this grip is.
    pace: f32,
    strength: f32,
}

impl Skid {
    fn new(seed: u32) -> Self {
        Self {
            dice: Dice::new(seed),
            tyres: [0.91, 1.12].map(|pitch| Tyre {
                pitch,
                phase: 0.0,
                pace: 1.0,
                strength: 0.0,
            }),
            rub: 0.0,
            next_rub: 0.0,
            left: 0.0,
            body: Filter::default(),
            rubber: Filter::default(),
        }
    }

    fn next(&mut self, charge: f32, squeal: f32) -> f32 {
        self.left -= PERIOD;
        if self.left < 0.0 {
            self.left = 0.02 + 0.07 * self.dice.unit();
            self.next_rub = self.dice.unit();
        }
        self.rub += (self.next_rub - self.rub) * (PERIOD / 0.018);

        // The harder it rubs, the higher it squeals.
        let hertz = (520.0 + 380.0 * charge) * (0.88 + 0.24 * self.rub);
        let mut grips = 0.0;
        for tyre in &mut self.tyres {
            tyre.phase += hertz * tyre.pitch * tyre.pace * PERIOD;
            if tyre.phase >= 1.0 {
                tyre.phase -= 1.0;
                tyre.pace = 1.0 + 0.13 * self.dice.noise();
                tyre.strength = 0.5 + 0.5 * self.dice.unit();
            }
            grips += (1.0 - 2.0 * tyre.phase) * tyre.strength;
        }
        let (low, band) = self.body.split(grips);
        let scrape = self.rubber.band(self.dice.noise());
        let hard = 0.35 + 0.65 * self.rub;
        ((0.30 + 0.14 * charge) * squeal * (0.4 * low + band) + (0.75 - 0.2 * charge) * scrape)
            * hard
            * (0.75 + 0.35 * charge)
    }
}

pub(crate) struct Wheels {
    dice: Dice,
    bed: Filter,
    soft: Filter,
    speed: f32,
    slip: f32,
    charge: f32,
    /// The bed of the ground, which changes without a jump.
    ground: [f32; 2],
    swell: f32,
    levels: [Wander; 3],
    grains: Shower,
    skid: Skid,
    squeal: f32,
    sparks: Sparks,
    bump: Grain,
}

impl Wheels {
    pub(crate) fn new(kart: usize) -> Self {
        let mut dice = Dice::new(kart as u32 + 200);
        Self {
            bed: Filter::default(),
            soft: Filter::default(),
            speed: 0.0,
            slip: 0.0,
            charge: 0.0,
            ground: [ROAD.bed.0, ROAD.bed.1],
            swell: 0.0,
            levels: std::array::from_fn(|_| Wander::new(dice.seed())),
            grains: Shower::new(),
            skid: Skid::new(dice.seed()),
            squeal: ROAD.squeal,
            sparks: Sparks::new(dice.seed()),
            bump: Grain::silent(),
            dice,
        }
    }

    /// `speed` is 1 at the top speed on the road, and `drift` how charged a drift is, from 0
    /// to 1.
    pub(crate) fn play(
        &mut self,
        on: &Terrain,
        speed: f32,
        drift: Option<f32>,
        taste: &Taste,
        out: &mut [f32; BLOCK],
    ) {
        let step = pace(0.06);
        self.speed += (speed.clamp(0.0, 1.4) - self.speed) * step;
        let slip = if drift.is_some() { 1.0 } else { 0.0 };
        self.slip += (slip - self.slip) * step;
        // Kept as it was while the drift dies away.
        self.charge += (drift.unwrap_or(self.charge) - self.charge) * step;
        for (now, to) in self.ground.iter_mut().zip([on.bed.0, on.bed.1]) {
            *now += (to - *now) * step;
        }
        self.squeal += (on.squeal - self.squeal) * step;
        let [bed, bed_level] = self.ground;
        let [louder, denser, higher] = self
            .levels
            .each_mut()
            .map(|level| taste[Layer::Life] * level.step());
        let speed = self.speed;
        self.swell += (self.dice.noise() * 1.1 - self.swell) * pace(0.11);
        let uneven = (1.0 + 2.2 * taste[Layer::Life] * self.swell).clamp(0.3, 1.9);

        self.bed
            .tune(bed * (0.7 + 0.5 * speed) * (1.0 + 0.3 * higher), 0.9);
        let bed_level = taste[Layer::Rolling]
            * bed_level
            * speed.powf(1.3)
            * uneven
            * 10.0_f32.powf(0.25 * louder);
        let drift_level = taste[Layer::Drift] * self.slip;

        self.soft.tune(CUT * taste[Layer::Tone], 1.4);
        let clear = taste[Layer::Tone] * (1.0 + 0.75 * self.charge);
        self.skid.body.tune(1100.0 * clear, 1.0);
        self.skid.rubber.tune(1500.0 * clear, 0.9);
        self.sparks.crisp.tune(SPARK_CUT * taste[Layer::Tone], 1.4);
        // Only a hint of electricity, which tells the charge.
        let electric = ELECTRIC * self.charge;
        let metres = speed * TOP_SPEED;
        let sliding = 1.0 + 1.5 * self.slip;
        let grains = metres * on.grains.per_metre * (1.0 + 0.6 * denser) * sliding;
        for sample in out {
            if self.dice.strikes(grains) {
                let strength = (0.3 + 0.7 * self.dice.unit()) * (0.4 + 0.6 * self.speed);
                let Grains {
                    pitch,
                    seconds,
                    level,
                    ..
                } = on.grains;
                let hertz = pitch.at(self.dice.noise());
                self.grains.strike(hertz, seconds, level * strength);
            }
            if self.dice.strikes(metres * on.bumps.0) {
                self.bump.body.tune(65.0 + 45.0 * self.dice.unit(), 0.8);
                self.bump.level = on.bumps.1 * (0.3 + 0.7 * self.dice.unit()) * speed;
                self.bump.fade = fade(0.035);
            }
            let noise = self.dice.noise();
            let mut sound = self.bed.band(noise) * bed_level;
            sound += 1.6 * taste[Layer::Grains] * self.grains.next(noise);
            sound += 5.0 * taste[Layer::Rolling] * self.bump.next(noise);
            *sample = self.soft.low(sound);
            if self.slip > 0.001 {
                let skid = self.skid.next(self.charge, self.squeal);
                let sparks = self.sparks.next(self.charge);
                *sample += drift_level * (skid + electric * sparks);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BLOCK_PERIOD;

    fn level(on: &Terrain, speed: f32, drift: Option<f32>) -> f32 {
        let mut wheels = Wheels::new(0);
        let (mut sum, mut out) = (0.0, [0.0; BLOCK]);
        let blocks = (3.0 / BLOCK_PERIOD) as usize;
        for _ in 0..blocks {
            wheels.play(on, speed, drift, &Taste::NEUTRAL, &mut out);
            sum += out.iter().map(|x| x * x).sum::<f32>();
        }
        (sum / (blocks * BLOCK) as f32).sqrt()
    }

    #[test]
    fn the_ground_is_heard() {
        assert!(
            level(&ROAD, 0.0, None) < 1e-4,
            "a kart that waits is silent"
        );
        assert!(level(&ROAD, 1.0, None) > 2.0 * level(&ROAD, 0.4, None));
        assert!(level(&ROAD, 0.8, Some(0.0)) > 1.5 * level(&ROAD, 0.8, None));
        assert!(level(&GRAVEL, 0.4, None) > 2.0 * level(&ROAD, 0.4, None));
    }

    #[test]
    fn a_drift_squeals_louder_and_higher_as_it_charges() {
        for on in [&ROAD, &GRAVEL] {
            let heard = [0.0, 0.5, 1.0].map(|charge| {
                let mut wheels = Wheels::new(0);
                let taste = Taste::new(|layer| match layer {
                    Layer::Drift | Layer::Tone | Layer::Life => 1.0,
                    _ => 0.0,
                });
                let mut sound = Vec::new();
                for _ in 0..(5.0 / BLOCK_PERIOD) as usize {
                    let mut out = [0.0; BLOCK];
                    wheels.play(on, 0.8, Some(charge), &taste, &mut out);
                    sound.extend(out);
                }
                let power = |x: &[f32]| x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32;
                let steps: Vec<_> = sound.windows(2).map(|two| two[1] - two[0]).collect();
                let level = power(&sound).sqrt();
                // How alike the sound is a few grips later: 1 for a note, 0 for a hiss.
                let alike = |later: usize| {
                    let pairs = sound.iter().zip(&sound[later..]);
                    pairs.map(|(a, b)| a * b).sum::<f32>() / sound.len() as f32 / level.powi(2)
                };
                let best = |lags: std::ops::Range<usize>| {
                    let lags = lags.map(|lag| (alike(lag), lag));
                    lags.max_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
                };
                let ((soon, grip), (late, _)) = (best(40..150), best(1000..1200));
                assert!(late < 0.2, "a note at {charge}: {late}");
                assert!(on != &ROAD || soon > 0.15, "a hiss at {charge}: {soon}");
                (
                    level,
                    power(&steps).sqrt() / level,
                    crate::RATE as usize / grip,
                )
            });
            for two in heard.windows(2) {
                assert!(two[1].0 > 1.1 * two[0].0, "louder: {heard:?}");
                assert!(two[1].1 > 1.04 * two[0].1, "higher: {heard:?}");
                assert!(on != &ROAD || two[1].2 > two[0].2 + 80, "higher: {heard:?}");
            }
        }
    }
}
