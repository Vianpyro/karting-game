use glam::Vec3;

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

    pub(crate) fn finish(self) -> Fingerprint {
        Fingerprint(self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
