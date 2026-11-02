//! `GLENZ/MATHSIN.INC`'s `sintable16` and `costable16`: the 16-bit words
//! classic's projection runs on (spec §4.4, "Classic at whole frames").
//!
//! Adapted from the port's `bins/secondreality/src/parts/glenz/tables.rs`
//! (`SIN`, `COS`). `MATH.ASM:56-61` indexes both labels by the same offset
//! and they are contiguous, so `sintable16[a]` reads on into
//! `costable16[a − 900]` for `a ≥ 900`: the first 4,500 words of the file are
//! `sin(a)` over the whole circle, and `costable16` is its last 3,600.

use std::sync::OnceLock;

const MATHSIN_INC: &str = include_str!("../../../assets/GLENZ/MATHSIN.INC");

/// `sintable16` (900 words) followed by `costable16` (3,600 words).
const WORDS: usize = 4500;
const SIN_QUARTER: usize = 900;
/// Angles are tenths of a degree, 0..3599.
pub const CIRCLE: usize = 3600;

/// The first 4,500 `dw` words of `MATHSIN.INC`, in file order.
fn words() -> &'static [i16; WORDS] {
    static WORDS_CELL: OnceLock<[i16; WORDS]> = OnceLock::new();
    WORDS_CELL.get_or_init(|| {
        let mut out = [0i16; WORDS];
        let mut n = 0;
        for line in MATHSIN_INC.lines() {
            let code = line.split(';').next().unwrap_or("").trim();
            let Some(body) = code.strip_prefix("dw") else {
                continue;
            };
            for token in body.split(',') {
                let token = token.trim();
                if token.is_empty() || n == WORDS {
                    continue;
                }
                out[n] = token.parse().expect("MATHSIN.INC holds words");
                n += 1;
            }
        }
        assert_eq!(n, WORDS, "MATHSIN.INC holds 4,500 table words");
        out
    })
}

/// `sin(a · 0.1°)·32768` as the source reads it, `a` in 0..3599.
pub fn sin(a: usize) -> i16 {
    words()[a]
}

/// `cos(a · 0.1°)·32768`: `costable16[a]`, `a` in 0..3599.
pub fn cos(a: usize) -> i16 {
    words()[SIN_QUARTER + a]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spot words, against the port's `tables.rs`, and within 3 of
    /// `32768·sin`/`cos` (the shipped words run up to 2.x low in places).
    #[test]
    fn the_tables_have_the_sources_words() {
        assert_eq!((sin(0), sin(1), sin(9), sin(899)), (0, 57, 515, 32767));
        assert_eq!((cos(0), cos(4), cos(899)), (32767, 32766, 57));
        assert_eq!(sin(900), cos(0));
        assert_eq!(sin(3599), cos(2699));
        for a in 0..CIRCLE {
            let exact = (a as f64 / 10.0).to_radians();
            assert!(
                (f64::from(sin(a)) - 32768.0 * exact.sin()).abs() < 3.0,
                "sin {a}"
            );
            assert!(
                (f64::from(cos(a)) - 32768.0 * exact.cos()).abs() < 3.0,
                "cos {a}"
            );
        }
    }
}
