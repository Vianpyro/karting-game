//! What the wheels tell of the ground: a low bed, and grains hit one by one.

use crate::BLOCK;
use crate::signal::{Around, Dice, Filter, Wander, fade, pace};
use crate::taste::{Layer, Taste};

/// One kind of ground. Another one only needs another of these.
#[derive(Debug, PartialEq)]
pub struct Terrain {
    /// The even part, in hertz, and how much of it.
    pub bed: (f32, f32),
    /// Short scrapes. Never a note, or they sound like bubbles.
    pub grains: Grains,
    /// Thuds of the wheels for each metre, and how strong.
    pub bumps: (f32, f32),
    /// What a drift crackles with. The charge brings more of them, stronger
    /// and higher.
    pub slide: Grains,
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
    slide: Grains {
        per_metre: 8.0,
        pitch: Around::new(1300.0, 0.45),
        seconds: 0.0018,
        level: 4.6,
    },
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
    slide: Grains {
        per_metre: 9.0,
        pitch: Around::new(950.0, 0.55),
        seconds: 0.0022,
        level: 3.4,
    },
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
/// The same for a drift, which has to be heard above it.
const DRIFT_CUT: f32 = 3200.0;

pub(crate) struct Wheels {
    dice: Dice,
    bed: Filter,
    soft: Filter,
    crisp: Filter,
    speed: f32,
    slip: f32,
    charge: f32,
    /// The bed of the ground, which changes without a jump.
    ground: [f32; 2],
    swell: f32,
    levels: [Wander; 3],
    grains: Shower,
    crackle: Shower,
    bump: Grain,
}

impl Wheels {
    pub(crate) fn new(kart: usize) -> Self {
        let mut dice = Dice::new(kart as u32 + 200);
        Self {
            bed: Filter::default(),
            soft: Filter::default(),
            crisp: Filter::default(),
            speed: 0.0,
            slip: 0.0,
            charge: 0.0,
            ground: [ROAD.bed.0, ROAD.bed.1],
            swell: 0.0,
            levels: std::array::from_fn(|_| Wander::new(dice.seed())),
            grains: Shower::new(),
            crackle: Shower::new(),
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
        let crackles = match self.slip {
            ..0.01 => 0.0,
            _ => speed * TOP_SPEED * on.slide.per_metre * (1.0 + 0.7 * self.charge) * uneven,
        };

        self.soft.tune(CUT * taste[Layer::Tone], 1.4);
        self.crisp.tune(DRIFT_CUT * taste[Layer::Tone], 1.4);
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
            if self.dice.strikes(crackles) {
                // Many faint ones and a few strong, or they would blend into a hiss.
                let strength = 0.1 + 0.9 * self.dice.unit().powi(4);
                let Grains {
                    pitch,
                    seconds,
                    level,
                    ..
                } = on.slide;
                let hertz = pitch.at(self.dice.noise()) * (1.0 + 0.9 * self.charge);
                let strength = strength * (1.0 + 0.6 * self.charge);
                self.crackle.strike(hertz, seconds, level * strength);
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
            let crackle = self.crisp.low(self.crackle.next(noise));
            // Rounded, so that a strong one does not turn the engine down.
            let crackle = crackle / (1.0 + 1.5 * crackle.abs());
            *sample = self.soft.low(sound) + drift_level * crackle;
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
    fn a_drift_crackles_more_and_higher_as_it_charges() {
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
                let squares: Vec<_> = sound.iter().map(|x| x * x).collect();
                // 3 for a hiss, more for grains that are heard apart.
                let apart = power(&squares) / level.powi(4);

                assert!(apart > 5.0, "a hiss at {charge}: {apart}");
                (level, power(&steps).sqrt() / level)
            });
            for two in heard.windows(2) {
                assert!(two[1].0 > 1.1 * two[0].0, "louder: {heard:?}");
                assert!(two[1].1 > 1.1 * two[0].1, "higher: {heard:?}");
            }
        }
    }
}
