//! The palettes (spec §4.6): classic's 256 entries at a whole tick, and
//! smooth's continuous colour functions.
//!
//! Adapted from the port's `bins/secondreality/src/parts/lnszoom.rs`
//! (`build_fades` and `frame`'s uploads; `MAIN.C:146-151`, `:200`,
//! `:261-275`, `:330-357`).

use crate::data::data;
use crate::timeline::{LENS_START, Phase, ROT_FRAMES, ROT_START, phase_at};

/// `MAIN.C:146`: the lens frames whose fade2 block is uploaded.
const LENS_FADE_FRAMES: i64 = 96;
/// The rotozoomer frame the whitening's block counts from (`MAIN.C:261`).
const WHITEN_FROM: i64 = 1871;

/// Lens frame `f`'s fade2 block (0–31): `max(0, (min(f, 95) − 32) div 2)`.
pub fn fade2_block(f: i64) -> u32 {
    ((f.min(LENS_FADE_FRAMES - 1) - 32) / 2).max(0) as u32
}

/// Rotozoomer frame `k`'s white step: `5·(14 − k)` for k ≤ 14, else 0.
pub fn flash_step(k: i64) -> u32 {
    (5 * (14 - k)).max(0) as u32
}

/// Rotozoomer frame `k`'s whitening block (0–63).
pub fn whiten_block(k: i64) -> u32 {
    if k <= WHITEN_FROM {
        0
    } else {
        ((k - WHITEN_FROM) / 2).min(63) as u32
    }
}

/// Classic's palette at whole tick `tick`, 6-bit (spec §4.6's table).
pub fn classic_palette(tick: i64) -> [[u8; 3]; 256] {
    let p = data().palette;
    match phase_at(tick) {
        Phase::Black if tick == ROT_START - 1 => [[0; 3]; 256],
        Phase::Lens { .. } => {
            // fade2 block a: `P[e] − P[e mod 64]·(31 − a) div 31`.
            let a = fade2_block(tick - LENS_START) as i32;
            let mut out = p;
            for (e, entry) in out.iter_mut().enumerate().skip(64) {
                *entry = std::array::from_fn(|c| {
                    let base = i32::from(p[e % 64][c]);
                    (i32::from(p[e][c]) - base * (31 - a) / 31) as u8
                });
            }
            out
        }
        Phase::Rot { .. } if tick >= ROT_START + ROT_FRAMES - 1 => [[63; 3]; 256],
        Phase::Rot { k } => {
            let k = i64::from(k);
            let (flash, a) = (flash_step(k) as i32, whiten_block(k) as i32);
            let mut out = [[0; 3]; 256];
            for (e, entry) in out.iter_mut().enumerate().take(64) {
                // The flash (`min(63, P + 5·(14 − k))`, `MAIN.C:268-271`)
                // and the whitening's `(P·(63 − a) + 63a) div 63`.
                *entry = std::array::from_fn(|c| {
                    let v = (i32::from(p[e][c]) + flash).min(63);
                    ((v * (63 - a) + 63 * a) / 63) as u8
                });
            }
            out
        }
        _ => p,
    }
}

/// Smooth's lens fade φ at continuous lens frame `f`: fade2's block a/31.
pub fn lens_fade(f: f64) -> f64 {
    ((f - 32.0) / 62.0).clamp(0.0, 1.0)
}

/// Smooth's flash at continuous rotozoomer frame `k`, in 6-bit units.
pub fn flash_add(k: f64) -> f64 {
    5.0 * (14.0 - k).max(0.0)
}

/// Smooth's whitening block at continuous rotozoomer frame `k` (0–63).
pub fn whiten(k: f64) -> f64 {
    ((k - WHITEN_FROM as f64) / 2.0).clamp(0.0, 63.0)
}

/// A 6-bit value as the port's dumps widen it: `round(v·255/63)`.
pub fn to_rgb8(v: u8) -> u8 {
    ((u32::from(v) * 255 + 31) / 63) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::data;

    #[test]
    fn the_palette_steps() {
        assert_eq!(classic_palette(507)[64], [0, 5, 15]);
        assert_eq!(classic_palette(568), classic_palette(300));
        assert_eq!(classic_palette(300), data().palette);
        assert!(classic_palette(1195).iter().all(|e| *e == [0, 0, 0]));
        // The flash, the plain face and the white.
        let p = data().palette;
        let flash = classic_palette(1196);
        for e in 0..64 {
            assert_eq!(flash[e], p[e].map(|v| (v + 70).min(63)));
        }
        assert!(flash[64..].iter().all(|e| *e == [0, 0, 0]));
        assert_eq!(classic_palette(1210)[..64], p[..64]);
        assert_eq!(classic_palette(3068)[..64], p[..64]);
        assert_ne!(classic_palette(3069)[..64], p[..64]);
        assert!(classic_palette(3195).iter().all(|e| *e == [63, 63, 63]));
        assert!(classic_palette(4000).iter().all(|e| *e == [63, 63, 63]));
        assert_eq!((to_rgb8(0), to_rgb8(21), to_rgb8(63)), (0, 85, 255));
    }

    #[test]
    fn the_smooth_colour_functions_track_classic() {
        for f in 0..100i64 {
            let smooth = lens_fade(f as f64) * 31.0;
            let classic = f64::from(fade2_block(f));
            assert!((smooth - classic).abs() <= 1.0, "f {f}");
            if !(32..94).contains(&f) || (f - 32) % 2 == 0 {
                assert!((smooth - classic).abs() < 1e-9, "f {f} is exact");
            }
        }
        for k in 0..2000i64 {
            let flash = flash_add(k as f64);
            assert_eq!(flash, f64::from(flash_step(k)), "k {k}");
            let smooth = whiten(k as f64);
            let classic = f64::from(whiten_block(k));
            assert!((smooth - classic).abs() <= 1.0, "k {k}");
            if k <= 1871 || k >= 1997 || (k - 1871) % 2 == 0 {
                assert!((smooth - classic).abs() < 1e-9, "k {k} is exact");
            }
        }
    }
}
