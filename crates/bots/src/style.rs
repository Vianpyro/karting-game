use input::Acceleration;
use sim::KartId;
use track::GRID_PLACES;

/// The least pace of a bot in a race.
const SLOWEST: f32 = 0.92;
/// Wider in a race that is only watched, so that karts keep meeting.
const SLOWEST_DRAWN: f32 = 0.85;

/// How one bot differs from another. It comes from the place of its kart on the grid.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Style {
    pub(crate) kart: u32,
    /// Its line, from -1.0 on the left side of the road to 1.0 on the right.
    pub(crate) lane: f32,
    /// Every other bot accelerates by hand, so that players of both kinds have someone to race.
    pub(crate) acceleration: Acceleration,
    /// Share of the top speed it drives at.
    pub(crate) pace: f32,
    /// When it presses drift before the start, 1.0 being the earliest that gives a boost.
    pub(crate) reaction: f32,
}

impl Style {
    fn new(kart: u32, slowest: f32) -> Self {
        let between = |low: f32, high: f32, draw| low + (high - low) * share(kart, draw);
        Self {
            kart,
            lane: between(-0.7, 0.7, 0),
            acceleration: if kart.is_multiple_of(2) {
                Acceleration::Automatic
            } else {
                Acceleration::Manual
            },
            pace: between(slowest, 1.0, 1),
            reaction: between(0.3, 1.5, 2),
        }
    }

    /// Whether it leaves the lap by this fork during this lap.
    pub(crate) fn takes(&self, fork: u8, lap: i32) -> bool {
        share(self.kart, 3 + u32::from(fork) + 256 * lap.unsigned_abs()) < 0.5
    }
}

/// The bots of a whole grid.
#[derive(Clone, Copy, Debug)]
pub struct Styles([Style; GRID_PLACES]);

impl Styles {
    /// Those of every race that is driven, on the server as on the stations.
    pub fn of_the_grid() -> Self {
        Self(std::array::from_fn(|kart| Style::new(kart as u32, SLOWEST)))
    }

    /// Others for each seed, for a race that is only watched.
    pub fn drawn(seed: u16) -> Self {
        let first = (u32::from(seed) + 1) * GRID_PLACES as u32;
        Self(std::array::from_fn(|kart| {
            Style::new(first + kart as u32, SLOWEST_DRAWN)
        }))
    }

    pub(crate) fn of(&self, kart: KartId) -> Style {
        self.0[kart.index()]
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
        let lanes: Vec<_> = GridSize::FULL
            .karts()
            .map(|k| Styles::of_the_grid().of(k).lane)
            .collect();
        for side in [-1.0, 1.0] {
            assert!(lanes.iter().filter(|lane| *lane * side > 0.2).count() >= 2);
            assert!(lanes.iter().all(|lane| lane * side <= 0.7));
        }
    }

    #[test]
    fn half_of_the_bots_accelerate_by_hand() {
        let by_hand = |styles: Styles| {
            let bold = |style: &&Style| style.acceleration == Acceleration::Manual;
            styles.0.iter().filter(bold).count()
        };
        assert_eq!(by_hand(Styles::of_the_grid()), GRID_PLACES / 2);
        assert_eq!(by_hand(Styles::drawn(7)), GRID_PLACES / 2);
    }

    #[test]
    fn a_seed_always_draws_the_same_bots_and_another_one_others() {
        let paces = |styles: Styles| styles.0.map(|style| style.pace);
        assert_eq!(paces(Styles::drawn(3)), paces(Styles::drawn(3)));
        assert_ne!(paces(Styles::drawn(3)), paces(Styles::drawn(4)));
        assert_ne!(paces(Styles::drawn(0)), paces(Styles::of_the_grid()));
        let drawn = (0..50).flat_map(|seed| paces(Styles::drawn(seed)));
        let slowest = drawn.fold(1.0, f32::min);
        assert!((0.85..0.86).contains(&slowest), "{slowest}");

        let drawn = (0..20).map(Styles::drawn);
        let all = drawn.chain([Styles::of_the_grid()]);
        let mut karts: Vec<_> = all.flat_map(|styles| styles.0.map(|s| s.kart)).collect();
        karts.sort_unstable();
        karts.dedup();
        assert_eq!(karts.len(), 21 * GRID_PLACES, "two seeds share a bot");
    }
}
