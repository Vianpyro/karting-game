//! The flames of a boost, behind the pipes of a kart.

use bevy::mesh::MeshTag;
use bevy::prelude::*;

use super::shown_if;
use crate::particles::{self, Paint, Particles, Traits};

/// Of the mouth of a flame, in metres.
const WIDE: f32 = 0.27;
/// Of a flame that burns steadily, in metres.
const LONG: f32 = 1.5;
/// Seconds that the first burst lasts.
const BURST: f32 = 0.12;
/// Seconds before the end of the boost when a flame starts to shrink.
const FADES: f32 = 0.3;
/// How many times the shape of a flame goes through its noise each second.
const FLOWS: f32 = 5.4;

/// Shown while the kart in this place on the grid is boosted.
#[derive(Component, Debug)]
pub(crate) struct Flame {
    pub(super) place: usize,
    /// On the clock of the race.
    lit: Option<f32>,
}

impl Flame {
    pub(super) fn at_pipe(
        place: usize,
        at: Transform,
        square: Handle<Mesh>,
        paint: Handle<Particles>,
    ) -> impl Bundle {
        let flame = Self { place, lit: None };
        (flame, particles::drawn(square, paint), at)
    }

    /// `left` is how many seconds of boost there still are.
    pub(super) fn burn(
        &mut self,
        clock: f32,
        left: f32,
        (at, tag, shown): (&mut Transform, &mut MeshTag, &mut Mut<Visibility>),
    ) {
        shown.set_if_neq(shown_if(left > 0.0));
        if left <= 0.0 {
            self.lit = None;
            return;
        }
        // A race can be moved back while it is drawn.
        let lit = self.lit.filter(|lit| *lit <= clock).unwrap_or(clock);
        self.lit = Some(lit);
        let (long, wide) = size(clock - lit, left);
        at.scale = Vec3::new(wide, long * flicker(clock, self.place), wide);
        *tag = MeshTag::from(Traits {
            paint: Paint::Flame,
            age: (clock * FLOWS).fract(),
            // So that two pipes do not burn alike.
            seed: (at.translation.x * 90.0) as i32 as u8 ^ (self.place * 37) as u8,
        });
    }
}

/// How long and how wide a flame is, this many seconds after the start and before the end.
fn size(since: f32, left: f32) -> (f32, f32) {
    let there = (left / FADES).min(1.0);
    let burst = 1.0 + 0.8 * (-since / BURST).exp();
    (
        LONG * burst * there,
        WIDE * burst.sqrt() * (0.5 + 0.5 * there),
    )
}

fn flicker(clock: f32, place: usize) -> f32 {
    let at = clock * 41.0 + place as f32 * 1.7;
    1.0 + 0.08 * at.sin() + 0.05 * (at * 2.3).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flame_bursts_then_shrinks_with_the_boost() {
        let (burst, steady, end) = (size(0.0, 1.0), size(0.8, 0.5), size(1.25, 0.05));
        assert!(burst.0 > 1.5 * steady.0 && burst.1 > steady.1);
        assert!((steady.0 - LONG).abs() < 0.01);
        assert!(end.0 < 0.2 * steady.0 && end.1 < steady.1);
    }
}
