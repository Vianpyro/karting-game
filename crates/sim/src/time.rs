pub const TICKS_PER_SECOND: u32 = 120;

/// Seconds in one tick.
pub(crate) const STEP: f32 = 1.0 / TICKS_PER_SECOND as f32;

pub(crate) const fn ticks(seconds: f32) -> u32 {
    (seconds * TICKS_PER_SECOND as f32) as u32
}

/// Counted from the moment the karts appear on the grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Tick(pub(crate) u32);

impl Tick {
    pub(crate) const fn after(self, seconds: f32) -> Self {
        Self(self.0 + ticks(seconds))
    }

    /// Negative when `earlier` is in fact later.
    pub fn seconds_since(self, earlier: Self) -> f32 {
        (f64::from(self.0) - f64::from(earlier.0)) as f32 * STEP
    }
}
