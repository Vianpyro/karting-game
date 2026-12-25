//! Chance, slow changes and filters.

use std::f32::consts::PI;

use crate::{BLOCK_PERIOD, PERIOD};

/// A value, and how far another kart or another moment may be from it, as a share of the value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Around {
    pub value: f32,
    pub margin: f32,
}

impl Around {
    pub const fn new(value: f32, margin: f32) -> Self {
        Self { value, margin }
    }

    /// `place` goes from -1 to 1, the ends of the margin.
    pub(crate) fn at(self, place: f32) -> f32 {
        self.value * (1.0 + self.margin * place)
    }
}

/// Gives each kart its own values. Karts that follow each other on the grid are far apart.
pub(crate) struct Traits {
    kart: f32,
    drawn: f32,
}

impl Traits {
    pub(crate) fn of(kart: usize) -> Self {
        Self {
            kart: kart as f32,
            drawn: 0.0,
        }
    }

    pub(crate) fn draw(&mut self, around: Around) -> f32 {
        const GOLDEN: f32 = 0.618_034;
        self.drawn += 1.0;
        let place = (self.kart * GOLDEN + self.drawn * 0.377).fract();
        around.at(2.0 * place - 1.0)
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Dice(u32);

impl Dice {
    pub(crate) fn new(seed: u32) -> Self {
        // Neighbouring seeds would otherwise begin alike.
        let mut dice = Self(seed.wrapping_mul(2_654_435_761) | 1);
        (0..4).for_each(|_| _ = dice.unit());
        dice
    }

    /// From 0 to 1.
    pub(crate) fn unit(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }

    /// From -1 to 1.
    pub(crate) fn noise(&mut self) -> f32 {
        2.0 * self.unit() - 1.0
    }

    /// Whether something that happens this often each second happens during a sample.
    pub(crate) fn strikes(&mut self, each_second: f32) -> bool {
        self.unit() < each_second * PERIOD
    }

    pub(crate) fn seed(&mut self) -> u32 {
        (self.unit() * 1e9) as u32
    }
}

/// The share of the way done in one block towards a goal, two thirds of it being done in `seconds`.
pub(crate) fn pace(seconds: f32) -> f32 {
    1.0 - (-BLOCK_PERIOD / seconds).exp()
}

/// What is left after one sample of something that fades to a third in `seconds`.
pub(crate) const fn fade(seconds: f32) -> f32 {
    1.0 - PERIOD / seconds
}

/// Wanders between -1 and 1, slowly enough not to be noticed. Moves once for each block.
#[derive(Clone, Debug)]
pub(crate) struct Wander {
    dice: Dice,
    now: f32,
    goal: f32,
    left: f32,
}

impl Wander {
    pub(crate) fn new(seed: u32) -> Self {
        let mut dice = Dice::new(seed);
        let now = dice.noise();
        Self {
            dice,
            now,
            goal: now,
            left: 0.0,
        }
    }

    pub(crate) fn step(&mut self) -> f32 {
        self.left -= BLOCK_PERIOD;
        if self.left < 0.0 {
            self.left = 4.0 + 10.0 * self.dice.unit();
            self.goal = self.dice.noise();
        }
        self.now += (self.goal - self.now) * (BLOCK_PERIOD / 2.5);
        self.now
    }
}

/// Splits a sound around a frequency.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Filter {
    low: f32,
    band: f32,
    slope: f32,
    damping: f32,
    share: f32,
}

impl Filter {
    /// The less damping, the longer it rings at `hertz`.
    pub(crate) fn tune(&mut self, hertz: f32, damping: f32) {
        self.slope = (PI * hertz.clamp(10.0, 20_000.0) * PERIOD).tan();
        self.damping = damping;
        self.share = 1.0 / (1.0 + self.slope * (self.slope + damping));
    }

    pub(crate) fn tuned(hertz: f32, damping: f32) -> Self {
        let mut filter = Self::default();
        filter.tune(hertz, damping);
        filter
    }

    /// What is below the frequency, and what is around it.
    pub(crate) fn split(&mut self, x: f32) -> (f32, f32) {
        let band = self.share * (self.band + self.slope * (x - self.low));
        let low = self.low + self.slope * band;
        self.band = 2.0 * band - self.band;
        self.low = 2.0 * low - self.low;
        (low, band * self.damping)
    }

    pub(crate) fn low(&mut self, x: f32) -> f32 {
        self.split(x).0
    }

    pub(crate) fn band(&mut self, x: f32) -> f32 {
        self.split(x).1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::RATE;

    fn level(sound: impl Iterator<Item = f32>) -> f32 {
        let (sum, count) = sound.fold((0.0, 0.0), |(sum, n), x| (sum + x * x, n + 1.0));
        f32::sqrt(sum / count)
    }

    fn note(hertz: f32) -> impl Iterator<Item = f32> {
        (0..RATE).map(move |n| (n as f32 * PERIOD * hertz * 2.0 * PI).sin())
    }

    #[test]
    fn a_filter_keeps_its_side() {
        let through = |hertz| {
            let mut filter = Filter::tuned(500.0, 1.4);
            level(note(hertz).map(|x| filter.low(x)))
        };
        assert!(through(50.0) > 0.68, "{}", through(50.0));
        assert!(through(5000.0) < 0.02, "{}", through(5000.0));
        let around = |hertz| {
            let mut filter = Filter::tuned(500.0, 0.3);
            level(note(hertz).map(|x| filter.band(x)))
        };
        assert!(around(500.0) > 5.0 * around(100.0));
        assert!(around(500.0) > 5.0 * around(2500.0));
    }

    #[test]
    fn neighbours_on_the_grid_differ_and_stay_in_the_margin() {
        let around = Around::new(100.0, 0.2);
        let drawn: Vec<_> = (0..10).map(|kart| Traits::of(kart).draw(around)).collect();
        assert!(drawn.iter().all(|v| (80.0..=120.0).contains(v)));
        for (at, a) in drawn.iter().enumerate() {
            assert!(drawn[..at].iter().all(|b| (a - b).abs() > 1.0), "{drawn:?}");
        }
        assert!(drawn.windows(2).all(|two| (two[0] - two[1]).abs() > 10.0));
    }

    #[test]
    fn wandering_is_slow_and_never_stops() {
        let mut wander = Wander::new(3);
        let path: Vec<_> = (0..(120.0 / BLOCK_PERIOD) as usize)
            .map(|_| wander.step())
            .collect();
        assert!(path.iter().all(|v| v.abs() <= 1.0));
        assert!(path.windows(2).all(|two| (two[0] - two[1]).abs() < 0.001));
        let minutes = path.chunks(path.len() / 4);
        for part in minutes {
            let most = part.iter().copied().fold(f32::MIN, f32::max);
            let least = part.iter().copied().fold(f32::MAX, f32::min);
            assert!(most - least > 0.1);
        }
    }

    #[test]
    fn chance_is_even() {
        let mut dice = Dice::new(1);
        let mean = (0..10_000).map(|_| dice.unit()).sum::<f32>() / 10_000.0;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
        let struck = (0..RATE * 10).filter(|_| dice.strikes(20.0)).count();
        assert!((150..250).contains(&struck), "{struck}");
        assert_ne!(Dice::new(1).unit(), Dice::new(2).unit());
    }

    #[test]
    fn a_margin_is_a_share_of_the_value() {
        let ends = [-1.0, 0.0, 1.0].map(|place| Around::new(4.0, 0.25).at(place));
        assert_eq!(ends, [3.0, 4.0, 5.0]);
    }

    #[test]
    fn a_wander_keeps_a_goal_for_some_seconds() {
        let mut wander = Wander::new(3);
        let (mut goal, mut since) = (wander.goal, 0.0);
        let mut kept = Vec::new();
        for _ in 0..(3000.0 / BLOCK_PERIOD) as usize {
            wander.step();
            since += BLOCK_PERIOD;
            if goal != wander.goal {
                kept.push(since);
                (goal, since) = (wander.goal, 0.0);
            }
        }
        let kept = kept.into_iter().skip(1);
        let (least, most) = kept.fold((99.0_f32, 0.0_f32), |(a, b), t| (a.min(t), b.max(t)));
        assert!((3.9..5.0).contains(&least), "{least}");
        assert!((13.0..14.1).contains(&most), "{most}");
    }
}
