//! Where a sound comes from, for one player: it reaches the far ear later and duller, and what is
//! behind is duller still (Brown and Duda, 1998).

use std::f32::consts::{FRAC_PI_2, PI};

use glam::Vec3;

use crate::signal::{Filter, pace};
use crate::{BLOCK, Frame, RATE};

/// Half the width of a head, in metres.
const HEAD: f32 = 0.0875;
/// Metres per second.
const SOUND: f32 = 343.0;
const LINE: usize = 16_384;
/// What is further comes no later.
const FARTHEST: f32 = 100.0;

/// For the left ear, then the right one.
#[derive(Clone, Copy)]
struct Path {
    /// In samples.
    delays: Frame,
    /// How much of the high sounds comes, 1 when nothing is in the way.
    clear: Frame,
    /// Above this, in hertz, nothing comes.
    cutoff: f32,
}

impl Path {
    /// `from` is to the right, up and ahead of the player.
    fn from(from: Vec3) -> Self {
        let away = from.length();
        let way = from.normalize_or(Vec3::Z);
        let travel = away.min(FARTHEST) / SOUND;
        let ears = [-1.0_f32, 1.0].map(|side| {
            let angle = (way.x * side).clamp(-1.0, 1.0).acos();
            let around = if angle < FRAC_PI_2 {
                -angle.cos()
            } else {
                angle - FRAC_PI_2
            };
            let delay = travel + (around + 1.0) * HEAD / SOUND;
            let shadow = (angle * 180.0 / 150.0).min(PI);
            (delay * RATE as f32, 1.05 + 0.95 * shadow.cos())
        });
        Self {
            delays: ears.map(|(delay, _)| delay),
            clear: ears.map(|(_, clear)| clear),
            cutoff: 9000.0 * 0.07_f32.powf((-way.z).max(0.0)),
        }
    }
}

pub(crate) struct Ears {
    line: Vec<f32>,
    at: usize,
    now: Option<Path>,
    heard: [Frame; 2],
    behind: Filter,
}

impl Ears {
    pub(crate) fn new() -> Self {
        Self {
            line: vec![0.0; LINE],
            at: 0,
            now: None,
            heard: [[0.0; 2]; 2],
            behind: Filter::default(),
        }
    }

    pub(crate) fn play(
        &mut self,
        sound: &[f32; BLOCK],
        from: Vec3,
        mut add: impl FnMut(usize, Frame),
    ) {
        let goal = Path::from(from);
        let before = self.now.unwrap_or(goal);
        let step = pace(0.035);
        let near = |now: f32, to: f32| now + (to - now) * step;
        let after = Path {
            delays: [0, 1].map(|ear| near(before.delays[ear], goal.delays[ear])),
            clear: [0, 1].map(|ear| near(before.clear[ear], goal.clear[ear])),
            cutoff: near(before.cutoff, goal.cutoff),
        };
        self.now = Some(after);
        self.behind.tune(after.cutoff, 1.4);

        let turn = 2.0 * SOUND / HEAD;
        let double = 2.0 * RATE as f32;
        for (n, x) in sound.iter().enumerate() {
            self.line[self.at] = self.behind.low(*x);
            let part = n as f32 / BLOCK as f32;
            let [last, shaded] = self.heard;
            let mut frame = [0.0; 2];
            for ear in [0, 1] {
                let delay = before.delays[ear] + (after.delays[ear] - before.delays[ear]) * part;
                let x = self.read(delay);
                let clear = after.clear[ear] * double;
                let y = (clear + turn) * x + (turn - clear) * last[ear];
                let y = (y - (turn - double) * shaded[ear]) / (double + turn);
                self.heard[0][ear] = x;
                self.heard[1][ear] = y;
                // An engine is too low for a real head to hide it. Helped, or its side is not heard.
                frame[ear] = y * 1.3 * (0.6 + 0.4 * (after.clear[ear] - 0.1) / 1.9);
            }
            add(n, frame);
            self.at = (self.at + 1) % LINE;
        }
    }

    fn read(&self, delay: f32) -> f32 {
        let (whole, part) = (delay as usize, delay.fract());
        let back = |n: usize| self.line[(self.at + LINE - n) % LINE];
        back(whole) * (1.0 - part) + back(whole + 1) * part
    }
}

const _: () = assert!(FARTHEST / SOUND * (RATE as f32) < 0.9 * LINE as f32);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signal::Dice;

    /// How loud noise is in each ear, and how much later it reaches the right one.
    fn heard(from: Vec3) -> (Frame, i32) {
        let (mut ears, mut dice) = (Ears::new(), Dice::new(1));
        let mut frames = Vec::new();
        for _ in 0..1000 {
            let noise = std::array::from_fn(|_| dice.noise());
            ears.play(&noise, from, |_, frame| frames.push(frame));
        }
        let frames = &frames[20_000..];
        let level = |ear: usize| {
            let sum: f32 = frames.iter().map(|frame| frame[ear] * frame[ear]).sum();
            (sum / frames.len() as f32).sqrt()
        };
        let alike = |late: i32| -> f32 {
            let pairs = (100..4000).map(|n| frames[n][0] * frames[(n as i32 + late) as usize][1]);
            pairs.sum()
        };
        let late = (-60..60).max_by(|a, b| alike(*a).total_cmp(&alike(*b)));
        ([level(0), level(1)], late.unwrap())
    }

    #[test]
    fn a_side_is_louder_and_sooner() {
        let ([left, right], late) = heard(Vec3::X * 5.0);
        assert!(right > 1.6 * left, "{left} {right}");
        assert!((-40..-20).contains(&late), "{late}");
        let ([left, right], late) = heard(Vec3::NEG_X * 5.0);
        assert!(left > 1.6 * right, "{left} {right}");
        assert!((20..40).contains(&late), "{late}");
    }

    #[test]
    fn ahead_is_even_and_clearer_than_behind() {
        let ([left, right], late) = heard(Vec3::Z * 5.0);
        assert!((left / right - 1.0).abs() < 0.01 && late == 0);
        let ([behind, _], _) = heard(Vec3::NEG_Z * 5.0);
        assert!(behind < 0.6 * left, "{behind} {left}");
        let ([own, _], _) = heard(Vec3::ZERO);
        assert!((own / left - 1.0).abs() < 0.05);
    }

    #[test]
    fn far_sounds_never_leave_the_line() {
        let ([left, right], _) = heard(Vec3::new(3.0, 1.0, -4.0) * 1000.0);
        assert!(left > 0.0 && right.is_finite());
    }
}
