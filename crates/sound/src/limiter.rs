use std::collections::VecDeque;

use crate::signal::pace;
use crate::{BLOCK, Frame};

/// Nothing is louder, which leaves some room for the sounds of other programs.
pub(crate) const CEILING: f32 = 0.5;
/// Blocks held back, so that a peak is seen 5 ms before it comes out.
const AHEAD: usize = 8;

/// Turns everything down before a peak, and slowly up again.
pub(crate) struct Limiter {
    held: VecDeque<([Frame; BLOCK], f32)>,
    gain: f32,
}

impl Limiter {
    pub(crate) fn new() -> Self {
        Self {
            held: VecDeque::from([([[0.0; 2]; BLOCK], 0.0); AHEAD]),
            gain: 1.0,
        }
    }

    pub(crate) fn play(&mut self, block: [Frame; BLOCK]) -> [Frame; BLOCK] {
        let peak = |block: &[Frame; BLOCK]| {
            let samples = block.iter().flatten();
            samples.fold(0.0_f32, |most, x| most.max(x.abs()))
        };
        self.held.push_back((block, peak(&block)));
        let (mut out, now) = self.held.pop_front().unwrap_or((block, 0.0));
        let coming = self
            .held
            .iter()
            .fold(now, |most, (_, peak)| most.max(*peak));
        let wanted = (CEILING / coming.max(CEILING)).min(1.0);
        let before = self.gain;
        let seconds = if wanted < before { 0.001 } else { 0.25 };
        self.gain += (wanted - before) * pace(seconds);
        for (n, frame) in out.iter_mut().enumerate() {
            let gain = before + (self.gain - before) * n as f32 / BLOCK as f32;
            *frame = frame.map(|x| (x * gain).clamp(-CEILING, CEILING));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn through(limiter: &mut Limiter, level: f32) -> f32 {
        let out = limiter.play([[level, -level]; BLOCK]);
        out[BLOCK - 1][0]
    }

    #[test]
    fn a_peak_is_seen_before_it_comes() {
        let mut limiter = Limiter::new();
        (0..50).for_each(|_| _ = through(&mut limiter, 0.2));
        assert_eq!(through(&mut limiter, 0.2), 0.2);
        // Turned down smoothly while the quiet part still plays.
        let out: Vec<_> = (0..AHEAD).map(|_| through(&mut limiter, 2.0)).collect();
        assert!(out.windows(2).all(|two| two[1] < two[0]), "{out:?}");
        let gain = limiter.gain;
        assert!((gain * 2.0 - CEILING).abs() < 0.02, "{gain}");
        assert!(through(&mut limiter, 2.0) <= CEILING);
    }

    #[test]
    fn quiet_sounds_come_back_slowly() {
        let mut limiter = Limiter::new();
        (0..50).for_each(|_| _ = through(&mut limiter, 2.0));
        (0..AHEAD * 2).for_each(|_| _ = through(&mut limiter, 0.2));
        assert!(through(&mut limiter, 0.2) < 0.08);
        (0..3000).for_each(|_| _ = through(&mut limiter, 0.2));
        assert!(through(&mut limiter, 0.2) > 0.195);
    }

    #[test]
    fn the_gain_moves_without_a_step() {
        let mut limiter = Limiter::new();
        (0..20).for_each(|_| _ = through(&mut limiter, 0.2));
        let mut before = 0.2;
        for block in 0..AHEAD {
            let level = if block == 0 { 2.0 } else { 0.2 };
            for frame in limiter.play([[level; 2]; BLOCK]) {
                if frame[0] < 0.3 {
                    assert!((before - frame[0]).abs() < 0.01, "{before} {frame:?}");
                    before = frame[0];
                }
            }
        }
        assert!(before < 0.1, "{before}");
    }
}
