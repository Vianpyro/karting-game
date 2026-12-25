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
    /// The slide of a drift, in hertz, and how much of it.
    pub slide: (f32, f32),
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
    slide: (560.0, 1.0),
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
    slide: (430.0, 1.1),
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

/// Nothing sharp comes from any ground, in hertz.
const CUT: f32 = 1150.0;

pub(crate) struct Wheels {
    dice: Dice,
    bed: Filter,
    slide: Filter,
    soft: Filter,
    speed: f32,
    slip: f32,
    /// What the ground changes to, without a jump: the two parts of `bed`, then those of `slide`.
    ground: [f32; 4],
    swell: f32,
    levels: [Wander; 3],
    grains: [Grain; 12],
    next: usize,
    bump: Grain,
}

impl Wheels {
    pub(crate) fn new(kart: usize) -> Self {
        let mut dice = Dice::new(kart as u32 + 200);
        Self {
            bed: Filter::default(),
            slide: Filter::default(),
            soft: Filter::default(),
            speed: 0.0,
            slip: 0.0,
            ground: [ROAD.bed.0, ROAD.bed.1, ROAD.slide.0, ROAD.slide.1],
            swell: 0.0,
            levels: std::array::from_fn(|_| Wander::new(dice.seed())),
            grains: std::array::from_fn(|_| Grain::silent()),
            next: 0,
            bump: Grain::silent(),
            dice,
        }
    }

    /// `speed` is 1 at the top speed on the road, and `slip` 1 for wheels that slide.
    pub(crate) fn play(
        &mut self,
        on: &Terrain,
        speed: f32,
        slip: f32,
        taste: &Taste,
        out: &mut [f32; BLOCK],
    ) {
        let step = pace(0.06);
        self.speed += (speed.clamp(0.0, 1.4) - self.speed) * step;
        self.slip += (slip - self.slip) * step;
        let ground = [on.bed.0, on.bed.1, on.slide.0, on.slide.1];
        for (now, to) in self.ground.iter_mut().zip(ground) {
            *now += (to - *now) * step;
        }
        let [bed, bed_level, slide, slide_level] = self.ground;
        let [louder, denser, higher] = self
            .levels
            .each_mut()
            .map(|level| taste[Layer::Life] * level.step());
        let speed = self.speed;
        self.swell += (self.dice.noise() * 1.1 - self.swell) * pace(0.11);
        let uneven = (1.0 + 2.2 * taste[Layer::Life] * self.swell).clamp(0.3, 1.9);

        self.bed
            .tune(bed * (0.7 + 0.5 * speed) * (1.0 + 0.3 * higher), 0.9);
        self.slide.tune(slide * (1.0 + 0.5 * self.swell), 0.5);
        let bed_level = taste[Layer::Rolling]
            * bed_level
            * speed.powf(1.3)
            * uneven
            * 10.0_f32.powf(0.25 * louder);
        let slide_level = taste[Layer::Drift] * 0.55 * slide_level * self.slip * uneven;

        self.soft.tune(CUT * taste[Layer::Tone], 1.4);
        let metres = speed * TOP_SPEED;
        let sliding = 1.0 + 1.5 * self.slip;
        let grains = metres * on.grains.per_metre * (1.0 + 0.6 * denser) * sliding;
        for sample in out {
            if self.dice.strikes(grains) {
                self.scrape(&on.grains);
            }
            if self.dice.strikes(metres * on.bumps.0) {
                self.bump.body.tune(65.0 + 45.0 * self.dice.unit(), 0.8);
                self.bump.level = on.bumps.1 * (0.3 + 0.7 * self.dice.unit()) * speed;
                self.bump.fade = fade(0.035);
            }
            let noise = self.dice.noise();
            let mut sound = self.bed.band(noise) * bed_level + self.slide.band(noise) * slide_level;
            for grain in self.grains.iter_mut().filter(|grain| grain.level > 1e-4) {
                sound += 1.6 * taste[Layer::Grains] * grain.next(noise);
            }
            sound += 5.0 * taste[Layer::Rolling] * self.bump.next(noise);
            *sample = self.soft.low(sound);
        }
    }

    fn scrape(&mut self, grains: &Grains) {
        let grain = &mut self.grains[self.next];
        grain.body.tune(grains.pitch.at(self.dice.noise()), 0.9);
        let strength = (0.3 + 0.7 * self.dice.unit()) * (0.4 + 0.6 * self.speed);
        grain.level = grains.level * strength;
        grain.fade = fade(grains.seconds);
        self.next = (self.next + 1) % self.grains.len();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::BLOCK_PERIOD;

    fn level(on: &Terrain, speed: f32, slip: f32) -> f32 {
        let mut wheels = Wheels::new(0);
        let (mut sum, mut out) = (0.0, [0.0; BLOCK]);
        let blocks = (3.0 / BLOCK_PERIOD) as usize;
        for _ in 0..blocks {
            wheels.play(on, speed, slip, &Taste::NEUTRAL, &mut out);
            sum += out.iter().map(|x| x * x).sum::<f32>();
        }
        (sum / (blocks * BLOCK) as f32).sqrt()
    }

    #[test]
    fn the_ground_is_heard() {
        assert!(level(&ROAD, 0.0, 0.0) < 1e-4, "a kart that waits is silent");
        assert!(level(&ROAD, 1.0, 0.0) > 2.0 * level(&ROAD, 0.4, 0.0));
        assert!(level(&ROAD, 0.8, 1.0) > 1.5 * level(&ROAD, 0.8, 0.0));
        assert!(level(&GRAVEL, 0.4, 0.0) > 2.0 * level(&ROAD, 0.4, 0.0));
    }
}
