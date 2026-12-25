use sim::KartId;

/// How one bot differs from another. It comes from the place of its kart on the grid.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    pub(crate) kart: u32,
    /// Its line, from -1.0 on the left side of the road to 1.0 on the right.
    pub(crate) lane: f32,
    /// Share of the top speed it drives at.
    pub(crate) pace: f32,
    /// When it presses drift before the start, 1.0 being the earliest that gives a boost.
    pub(crate) reaction: f32,
}

impl Style {
    pub(crate) fn of(kart: KartId) -> Self {
        let kart = kart.index() as u32;
        let between = |low: f32, high: f32, draw| low + (high - low) * share(kart, draw);
        Self {
            kart,
            lane: between(-0.7, 0.7, 0),
            pace: between(0.92, 1.0, 1),
            reaction: between(0.3, 1.5, 2),
        }
    }

    /// Whether it leaves the lap by this fork during this lap.
    pub(crate) fn takes(&self, fork: u8, lap: i32) -> bool {
        share(self.kart, 3 + u32::from(fork) + 256 * lap.unsigned_abs()) < 0.5
    }
}

/// From 0.0 to 1.0, always the same for the same numbers.
fn share(kart: u32, draw: u32) -> f32 {
    let mut bits = (kart << 16 ^ draw).wrapping_mul(0x9E37_79B1);
    bits = (bits ^ bits >> 15).wrapping_mul(0x85EB_CA77);
    bits = (bits ^ bits >> 13).wrapping_mul(0xC2B2_AE3D);
    (bits >> 16) as f32 / f32::from(u16::MAX)
}

#[cfg(test)]
mod tests {
    use sim::GridSize;

    use super::*;

    #[test]
    fn bots_spread_over_the_road() {
        let lanes: Vec<_> = GridSize::FULL.karts().map(|k| Style::of(k).lane).collect();
        for side in [-1.0, 1.0] {
            assert!(lanes.iter().filter(|lane| *lane * side > 0.2).count() >= 2);
            assert!(lanes.iter().all(|lane| lane * side <= 0.7));
        }
    }
}
