//! The palette (spec §4.7). Adapted from the port:
//! `SecondRealityRust/bins/secondreality/src/parts/coman.rs` (`palette`,
//! `combg_overrun`), `COMAN/MAIN.C:127-164`.

use crate::tables::SIN1024;

/// The palette, six bits a component. The formula writes entries 223 down
/// to 8, the `*9/6` pass brightens 0..239, the dark-red bar writes
/// 255..232, entry 0 is forced black and the `combg` overrun (zeros: the
/// shipped link carries no background) overwrites 240..255 last.
pub fn palette() -> [[u8; 3]; 256] {
    let mut bytes = [0u8; 768];
    for a in 0..256i32 {
        let uc = ((223 - a * 22 / 26) * 3) as usize;
        let green = (230 - a) / 4 + i32::from(SIN1024[((a * 4) & 1023) as usize]) / 32;
        bytes[uc + 1] = green.clamp(0, 63) as u8;
        bytes[uc + 2] = ((255 - a) / 3).min(63) as u8;
        bytes[uc] = ((40 - (a - 220).abs().min(40)) / 3) as u8;
    }
    for byte in bytes.iter_mut().take(720) {
        *byte = (i32::from(*byte) * 9 / 6).min(63) as u8;
    }
    for a in 0..24i32 {
        let uc = ((255 - a) * 3) as usize;
        bytes[uc..uc + 3].copy_from_slice(&[((a - 4).max(0) / 2) as u8, 0, 0]);
    }
    bytes[..3].fill(0);
    bytes[720..768].fill(0);
    std::array::from_fn(|i| [bytes[3 * i], bytes[3 * i + 1], bytes[3 * i + 2]])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_palette_is_the_ports() {
        let pal = palette();
        for (i, rgb) in [
            (0, [0, 0, 0]),
            (1, [0, 0, 0]),
            (8, [1, 0, 0]),
            (30, [15, 0, 12]),
            (37, [19, 0, 16]),
            (50, [12, 0, 24]),
            (70, [0, 7, 36]),
            (100, [0, 27, 54]),
            (117, [0, 39, 63]),
            (127, [0, 46, 63]),
            (223, [0, 63, 63]),
        ] {
            assert_eq!(pal[i], rgb, "entry {i}");
        }
        for i in (1..8).chain(224..232).chain(240..256) {
            assert_eq!(pal[i], [0, 0, 0], "entry {i}");
        }
        for a in 16..24i32 {
            let i = (255 - a) as usize;
            assert_eq!(pal[i], [((a - 4).max(0) / 2) as u8, 0, 0], "entry {i}");
        }
    }
}
