use glam::Vec3;
use track::{Spot, Way};

/// Sums up the state of a race. Two races that differ have different ones, bar an accident.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint(u64);

impl Fingerprint {
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    pub const fn to_bits(self) -> u64 {
        self.0
    }
}

/// FNV-1a, which does not change with the version of Rust.
pub(crate) struct Digest(u64);

impl Digest {
    pub(crate) fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub(crate) fn word(&mut self, value: u32) {
        for byte in value.to_le_bytes() {
            self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    pub(crate) fn float(&mut self, value: f32) {
        self.word(value.to_bits());
    }

    pub(crate) fn vector(&mut self, value: Vec3) {
        for part in value.to_array() {
            self.float(part);
        }
    }

    /// The lap adds nothing, which keeps the fingerprints of races recorded before there were forks.
    pub(crate) fn spot(&mut self, Spot { distance, way }: Spot) {
        self.float(distance);
        if let Way::Fork(index) = way {
            self.word(u32::from(index));
        }
    }

    /// From 0.0 to 1.0, for a draw.
    pub(crate) fn share(self) -> f32 {
        // The last bytes only reach the high bits.
        let bits = (self.0 ^ self.0 >> 32).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        (bits >> 40) as f32 / (1 << 24) as f32
    }

    pub(crate) fn finish(self) -> Fingerprint {
        Fingerprint(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draw_is_the_same_on_every_computer() {
        let drawn = |kart| {
            let mut digest = Digest::new();
            digest.word(240);
            digest.word(kart);
            digest.share() * (1 << 24) as f32
        };
        assert_eq!(
            [0, 1, 2].map(drawn),
            [10_144_017.0, 11_904_738.0, 1_272_538.0]
        );
    }

    #[test]
    fn each_part_of_a_vector_counts() {
        let print = |vector| {
            let mut digest = Digest::new();
            digest.vector(vector);
            digest.finish()
        };
        let all = [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z].map(print);
        for (index, one) in all.iter().enumerate() {
            assert!(!all[..index].contains(one));
        }
    }
}
