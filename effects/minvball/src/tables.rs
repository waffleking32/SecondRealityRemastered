//! `DOTS`'s sine lookups over the shared [`SIN1024`] table.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/minvball.rs`
//! (`isin`, `icos`).

use srr_core::SIN1024;

/// `MAIN.C:32-35`: `isin(deg) = sin1024[deg&1023]`.
pub fn isin(deg: i32) -> i32 {
    i32::from(SIN1024[(deg & 1023) as usize])
}

/// `MAIN.C:37-40`: `icos(deg) = sin1024[(deg+256)&1023]`.
pub fn icos(deg: i32) -> i32 {
    i32::from(SIN1024[((deg + 256) & 1023) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lookups_turn_with_the_table() {
        assert_eq!((isin(0), icos(0)), (0, 256));
        assert_eq!((isin(-256), icos(-256)), (-256, 0));
        assert_eq!(isin(1024 + 256), 256);
    }
}
