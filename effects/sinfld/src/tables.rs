//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/coman.rs`
//! (`wave_word`, `zwave`, the wave tables).
//!
//! The linked wave tables `W1DTA.BIN` and `W2DTA.BIN` (`COMAN/MAIN.C:212-213`), 32,768 signed
//! little-endian words each, and `THELOOP.INC`'s `zwave`.

/// `assets/COMAN/W1DTA.BIN`: the X wave table (`fs:[si]`).
pub const W1DTA: &[u8] = include_bytes!("../../../assets/COMAN/W1DTA.BIN");
/// `assets/COMAN/W2DTA.BIN`: the Y wave table (`gs:[di]`).
pub const W2DTA: &[u8] = include_bytes!("../../../assets/COMAN/W2DTA.BIN");

/// A wave table's words: 65,536 bytes.
const WAVE_WORDS: usize = 32_768;

/// The two wave tables as words.
#[derive(Clone, Debug)]
pub struct Waves {
    pub w1: Vec<i16>,
    pub w2: Vec<i16>,
}

impl Waves {
    /// Both tables, decoded from the vendored assets.
    pub fn load() -> Waves {
        let words = |bytes: &[u8]| -> Vec<i16> {
            assert_eq!(bytes.len(), 2 * WAVE_WORDS, "a wave table is 65,536 bytes");
            bytes
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&w| i16::from_le_bytes(w))
                .collect()
        };
        Waves {
            w1: words(W1DTA),
            w2: words(W2DTA),
        }
    }

    /// The port's `wave_word`: table 0 (W1) or 1 (W2) at byte offset `at`,
    /// whose 16-bit index wraps at 64 KB and whose low bit is not part of
    /// the address.
    #[inline]
    pub fn word(&self, table: usize, at: u16) -> i16 {
        debug_assert!(table < 2, "table {table}: 0 is W1, 1 is W2");
        let words = if table == 0 { &self.w1 } else { &self.w2 };
        words[usize::from(at >> 1)]
    }
}

/// `DOLOOP.C`'s `bail`: 192 ray steps.
const BAIL: f64 = 192.0;

/// `THELOOP.INC`'s `zwave[j] = 16*sin(2*pi*3*j/192)`, truncated by the
/// generator's `int` assignment (the port's `zwave`).
pub fn zwave(j: usize) -> i16 {
    (16.0 * (j as f64 * std::f64::consts::PI * 2.0 * 3.0 / BAIL).sin()) as i16
}

/// The continuous `zwave`: `16·sin(2π·3j/192)`.
pub fn zwave_f(j: f64) -> f64 {
    16.0 * (j * std::f64::consts::PI * 2.0 * 3.0 / BAIL).sin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zwave_is_the_truncated_three_sines() {
        // THELOOP.INC's labels 16, 32, 48 carry `add bx,-224/-240/-256`.
        assert_eq!(zwave(0), 0);
        assert_eq!(zwave(16), 16);
        assert_eq!(zwave(32), 0);
        assert_eq!(zwave(48), -16);
        assert!((zwave_f(8.0) - 16.0 * (std::f64::consts::PI / 4.0).sin()).abs() < 1e-12);
    }

    #[test]
    fn the_waves_are_the_assets_words() {
        let waves = Waves::load();
        assert_eq!((waves.w1.len(), waves.w2.len()), (32_768, 32_768));
        assert_eq!(waves.word(0, 2), i16::from_le_bytes([W1DTA[2], W1DTA[3]]));
        // The low bit is not part of the address.
        assert_eq!(waves.word(1, 7), waves.word(1, 6));
        assert_eq!(waves.word(1, 0xFFFF), waves.w2[32_767]);
    }
}
