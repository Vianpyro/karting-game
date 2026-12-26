//! What comes back from the walls: an echo on each side, then what lingers.

use crate::rays::{LATEST, Surroundings};
use crate::signal::{Filter, pace};
use crate::{BLOCK, Frame, RATE};

const LINE: usize = 16_384;
/// In samples. None is a multiple of another, or they would ring together.
const TAILS: [usize; 4] = [1433, 1867, 2381, 2969];

pub(crate) struct Room {
    line: Vec<f32>,
    at: usize,
    now: Surroundings,
    dull: [Filter; 2],
    tails: [Vec<f32>; 4],
    soft: [f32; 4],
}

impl Room {
    pub(crate) fn new() -> Self {
        Self {
            line: vec![0.0; LINE],
            at: 0,
            now: crate::Acoustics::OPEN.views[0],
            dull: [Filter::tuned(1400.0, 1.3); 2],
            tails: TAILS.map(|length| vec![0.0; length]),
            soft: [0.0; 4],
        }
    }

    /// Only what comes back, for the left ear and for the right one.
    pub(crate) fn play(&mut self, sound: &[f32; BLOCK], to: &Surroundings) -> [Frame; BLOCK] {
        let before = self.now;
        for (now, to) in self.now.echoes.iter_mut().zip(to.echoes) {
            now.level += (to.level - now.level) * pace(0.1);
            // A silent echo has no delay worth keeping. A loud one moves slowly, or its pitch would.
            let slowness = if now.level < 0.01 { 0.02 } else { 0.4 };
            now.delay += (to.delay - now.delay) * pace(slowness);
        }
        self.now.closed += (to.closed - self.now.closed) * pace(0.2);
        let closed = self.now.closed;
        let held = (0.4 + 0.5 * closed).min(0.8);
        std::array::from_fn(|n| {
            let part = n as f32 / BLOCK as f32;
            self.line[self.at % LINE] = sound[n];
            let echoes: Frame = std::array::from_fn(|side| {
                let (from, to) = (before.echoes[side], self.now.echoes[side]);
                let delay = from.delay + (to.delay - from.delay) * part;
                let level = from.level + (to.level - from.level) * part;
                let echo = self.read(delay.min(LATEST) * RATE as f32);
                self.dull[side].low(echo) * level
            });
            let tails = self.linger(sound[n], held);
            self.at += 1;
            let wet = 0.9 * closed;
            [
                echoes[0] + (tails[0] - tails[2]) * wet,
                echoes[1] + (tails[1] - tails[3]) * wet,
            ]
        })
    }

    fn read(&self, back: f32) -> f32 {
        let (whole, part) = (back as usize, back.fract());
        let line = |n: usize| self.line[(self.at + LINE - n) % LINE];
        line(whole) * (1.0 - part) + line(whole + 1) * part
    }

    /// Four lines that feed each other, so that nothing repeats.
    fn linger(&mut self, x: f32, held: f32) -> [f32; 4] {
        let reads: [f32; 4] = std::array::from_fn(|n| self.tails[n][self.at % TAILS[n]]);
        let shared = reads.iter().sum::<f32>() / 2.0;
        for (n, read) in reads.iter().enumerate() {
            let fed = (read - shared) * held + 0.3 * x;
            self.soft[n] += (fed - self.soft[n]) * 0.2;
            self.tails[n][self.at % TAILS[n]] = self.soft[n];
        }
        reads
    }
}

const _: () = assert!(LATEST * (RATE as f32) < 0.95 * LINE as f32);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Acoustics, Echo};

    /// What comes back from a click after the room has settled.
    fn answer(to: Surroundings) -> Vec<Frame> {
        let mut room = Room::new();
        (0..10_000).for_each(|_| _ = room.play(&[0.0; BLOCK], &to));
        let mut click = [0.0; BLOCK];
        click[0] = 1.0;
        let mut heard = room.play(&click, &to).to_vec();
        (0..1500).for_each(|_| heard.extend(room.play(&[0.0; BLOCK], &to)));
        heard
    }

    fn energy(heard: &[Frame], ear: usize) -> f32 {
        heard.iter().map(|frame| frame[ear] * frame[ear]).sum()
    }

    #[test]
    fn an_echo_comes_back_on_its_side_after_its_delay() {
        let mut to = Acoustics::OPEN.views[0];
        assert!(answer(to).iter().flatten().all(|x| *x == 0.0));
        to.echoes[1] = Echo {
            delay: 0.1,
            level: 0.5,
        };
        let heard = answer(to);
        assert_eq!(energy(&heard, 0), 0.0);
        assert!(energy(&heard[..4790], 1) < 1e-9);
        assert!(energy(&heard[4790..5000], 1) > 1e-3);
    }

    #[test]
    fn a_closed_place_lingers_and_ends() {
        let closed = |closed| {
            let heard = answer(Surroundings {
                closed,
                ..Acoustics::OPEN.views[0]
            });
            let late = energy(&heard[9600..], 0);
            assert!(late > 0.0 && energy(&heard[43_000..], 0) < 0.02 * late);
            late
        };
        assert!(closed(0.9) > 10.0 * closed(0.3));
    }
}
