//! JPLOGO's own `SIN1024.INC`: the common 1,024-word sine table scaled to 256,
//! except ±255 at indices 256 and 768 (`JPLOGO/SIN1024.INC:10`, `:26`).
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/jplogo.rs`
//! (`SIN1024`, the two patched entries).

use srr_core::SIN1024 as COMMON;

/// JPLOGO's table: [`COMMON`] with `[256] = 255` and `[768] = -255`.
pub const SIN1024: [i16; 1024] = {
    let mut table = COMMON;
    table[256] = 255;
    table[768] = -255;
    table
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jplogos_table_is_the_common_one_with_255() {
        assert_eq!(
            [SIN1024[0], SIN1024[256], SIN1024[512], SIN1024[768]],
            [0, 255, 0, -255]
        );
        assert_eq!([COMMON[256], COMMON[768]], [256, -256]);
        let differ = (0..1024).filter(|&i| SIN1024[i] != COMMON[i]).count();
        assert_eq!(differ, 2);
    }
}
