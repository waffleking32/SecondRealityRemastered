//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/msrand.rs`.
//!
//! Microsoft C 6.0's `rand()`, the generator DOTS links (`DOTS/MAKEFILE:10-16`,
//! `cl /qc /AL`): a 32-bit LCG, modulus 2³², seed 1,
//! `seed = seed * 214013 + 2531011`, returning `(seed >> 16) & 0x7FFF`. The
//! source never seeds it.

/// `rand()` with the library's state.
#[derive(Clone, Debug)]
pub struct MsRand {
    seed: u32,
}

impl Default for MsRand {
    fn default() -> MsRand {
        MsRand::new()
    }
}

impl MsRand {
    const MULTIPLIER: u32 = 214_013;
    const INCREMENT: u32 = 2_531_011;

    /// `holdrand = 1L`, the library's initial seed.
    pub fn new() -> MsRand {
        MsRand { seed: 1 }
    }

    /// One `rand()`: 0 through 32,767. The multiply wraps at the modulus.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> i32 {
        self.seed = self
            .seed
            .wrapping_mul(Self::MULTIPLIER)
            .wrapping_add(Self::INCREMENT);
        ((self.seed >> 16) & 0x7FFF) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::MsRand;

    /// Microsoft C's seed-1 stream (port `the_first_values_are_microsoft_cs_sequence`).
    #[test]
    fn msrand_is_microsoft_cs() {
        let mut rng = MsRand::new();
        let first: Vec<i32> = (0..4).map(|_| rng.next()).collect();
        assert_eq!(first, [41, 18467, 6334, 26500]);
    }
}
