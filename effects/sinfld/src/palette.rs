//! The palette (spec §4.7). Adapted from the port:
//! `SecondRealityRust/bins/secondreality/src/parts/coman.rs` (`palette`,
//! `combg_overrun`), `COMAN/MAIN.C:127-164`. Classic draws the port's
//! integers ([`palette`]); smooth the same construction in real arithmetic
//! ([`smooth_palette`]).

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

/// The palette entries the march can reach (`dl >> 1`), the ones drawn.
pub const DRAWN: usize = 128;

/// The mean of what a truncating integer division by `den` drops, over the
/// integers: `(den − 1) / 2·den`.
const fn dropped(den: i32) -> f64 {
    (den - 1) as f64 / (2 * den) as f64
}

/// The mean of what `/ den` and then `* 9 / 6` drop together, in the final
/// units: 9/6 of [`dropped`], and ¼ (the `* 9 / 6` drops ½ from every odd
/// value). Exactly ¾ for 3 and 13/16 for 4.
const fn lost(den: i32) -> f64 {
    (9 * (den - 1)) as f64 / (12 * den) as f64 + 0.25
}

/// What an integer division that truncated toward zero stood for, for a
/// value of either sign: `v` shrunk toward zero by the mean `loss`, and zero
/// within it.
fn shrunk(v: f64, loss: f64) -> f64 {
    (v.abs() - loss).max(0.0).copysign(v)
}

/// Smooth's palette (spec §4.7; review round 3): entries 0..127 in real
/// arithmetic, six-bit units. [`palette`]'s formula has five integer
/// divisions; they leave its ramps as stairs, up to three entries flat and
/// then a step of up to 3, which smooth's interpolation between entries draws
/// as bands. Here every division is real and each is centred on what its
/// truncation dropped on average, as PLZPART's `ease` is, so the entries stay
/// on the original's (within 1.8, 0.6 rms) and no ramp entry repeats its
/// neighbour:
///
/// - entry `e` is written last by the largest integer `a` under
///   `(224 − e)·26/22`: on average `a = (224 − e)·26/22 − ½`;
/// - red `(40 − min(|a − 220|, 40))/3` and blue `(255 − a)/3` drop ⅓, and
///   green's `(230 − a)/4` ⅜, before the `*9/6`, which drops ¼ more;
/// - green's `sin1024[4a]/32`, the real `8·sin(2πa/256)`, truncates toward
///   zero from either side: it is shrunk toward zero by 31/64;
/// - zero stays zero and 63 stays the ceiling (the original's own clamps).
///   Entries 0..7 are never written and stay black.
pub fn smooth_palette() -> [[f32; 3]; DRAWN] {
    // The first entry the loop writes: a = 255 lands on 223 − 255·22/26.
    const FIRST: usize = 8;
    std::array::from_fn(|e| {
        if e < FIRST {
            return [0.0; 3];
        }
        let a = (224.0 - e as f64) * 26.0 / 22.0 - 0.5;
        let wave = 8.0 * (a * std::f64::consts::TAU / 256.0).sin();
        let red = (40.0 - (a - 220.0).abs().min(40.0)) / 3.0;
        let green = (230.0 - a) / 4.0 + shrunk(wave, dropped(32));
        let blue = (255.0 - a) / 3.0;
        [(red, 3), (green, 4), (blue, 3)]
            .map(|(v, den)| (v * 9.0 / 6.0 - lost(den)).clamp(0.0, 63.0) as f32)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Over entries 14..=127 (the ones the terrain reaches): how many
    /// neighbours are equal, the largest step between neighbours and the
    /// largest change of step at an entry, a channel.
    fn evenness(pal: &[[f32; 3]]) -> ([usize; 3], [f32; 3], [f32; 3]) {
        let (mut flat, mut step, mut bend) = ([0; 3], [0.0f32; 3], [0.0f32; 3]);
        for c in 0..3 {
            for e in 14..127 {
                let d = pal[e + 1][c] - pal[e][c];
                flat[c] += usize::from(d == 0.0);
                step[c] = step[c].max(d.abs());
                if e > 14 {
                    bend[c] = bend[c].max((d - (pal[e][c] - pal[e - 1][c])).abs());
                }
            }
        }
        (flat, step, bend)
    }

    #[test]
    fn the_smooth_palette_has_ramps_where_the_classic_has_stairs() {
        let classic: Vec<[f32; 3]> = palette()[..DRAWN]
            .iter()
            .map(|rgb| rgb.map(f32::from))
            .collect();
        let smooth = smooth_palette();
        // Classic: most neighbours are equal, and then step by 2 or 3.
        let (flat, step, bend) = evenness(&classic);
        assert_eq!(flat, [91, 84, 73]);
        assert_eq!(step, [2.0, 3.0, 2.0]);
        assert_eq!(bend, [2.0, 4.0, 2.0]);
        // Smooth: the only equal neighbours are the constant runs (no red
        // from entry 70, no green to 55, blue at 63 from 116); a step is
        // under 0.8 and bends by under 0.7 (red's peak at entry 37).
        let (flat, step, bend) = evenness(&smooth);
        assert_eq!(flat, [57, 41, 11]);
        assert!(step.iter().all(|&s| s < 0.8), "{step:?}");
        assert!(bend.iter().all(|&b| b < 0.7), "{bend:?}");
        assert!((14..70).all(|e| smooth[e][0] != smooth[e + 1][0]));
        assert!((70..128).all(|e| smooth[e][0] == 0.0));
        assert!((14..=55).all(|e| smooth[e][1] == 0.0));
        assert!((55..127).all(|e| smooth[e][1] < smooth[e + 1][1]));
        assert!((14..116).all(|e| smooth[e][2] < smooth[e + 1][2]));
        assert!((116..128).all(|e| smooth[e][2] == 63.0));
        // So a ramp has far more levels: the distinct values a channel takes
        // over the drawn entries.
        let levels = |pal: &[[f32; 3]], c: usize| {
            let mut v: Vec<u32> = pal[14..].iter().map(|rgb| rgb[c].to_bits()).collect();
            v.sort_unstable();
            v.dedup();
            v.len()
        };
        assert_eq!([0, 1, 2].map(|c| levels(&classic, c)), [14, 28, 41]);
        // Every entry of a smooth ramp is its own level: 2.5 to 4 times as
        // many as the classic's.
        assert_eq!([0, 1, 2].map(|c| levels(&smooth, c)), [57, 73, 103]);
    }

    #[test]
    fn the_smooth_palette_stays_on_the_classic() {
        let classic = palette();
        let smooth = smooth_palette();
        for (e, rgb) in smooth.iter().enumerate().take(8) {
            assert_eq!(*rgb, [0.0; 3], "entry {e}");
        }
        let mut worst = [0.0f64; 3];
        let mut sum = [0.0f64; 3];
        let mut squares = [0.0f64; 3];
        for e in 8..DRAWN {
            for c in 0..3 {
                assert!((0.0..=63.0).contains(&smooth[e][c]), "entry {e}");
                let d = f64::from(smooth[e][c]) - f64::from(classic[e][c]);
                worst[c] = worst[c].max(d.abs());
                sum[c] += d;
                squares[c] += d * d;
            }
        }
        let n = (DRAWN - 8) as f64;
        // Six-bit units: within 0.87, 1.76 and 1.0 of every classic entry
        // (green's stairs are the tallest), on it on average, 0.36, 0.57 and
        // 0.48 rms.
        assert!(
            worst[0] < 0.87 && worst[1] < 1.76 && worst[2] <= 1.0,
            "{worst:?}"
        );
        for c in 0..3 {
            assert!(
                (sum[c] / n).abs() < 0.12,
                "channel {c}: mean {}",
                sum[c] / n
            );
            assert!((squares[c] / n).sqrt() < 0.58, "channel {c}");
        }
        for (e, rgb) in [
            (8, [1.864, 0.0, 0.0]),
            (37, [19.0, 0.0, 16.5]),
            (70, [0.0, 6.498, 36.0]),
            (100, [0.0, 26.254, 53.727]),
            (127, [0.0, 45.915, 63.0]),
        ] {
            for c in 0..3 {
                assert!(
                    (f64::from(smooth[e][c]) - rgb[c]).abs() < 1e-3,
                    "entry {e}: {:?}",
                    smooth[e]
                );
            }
        }
    }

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
