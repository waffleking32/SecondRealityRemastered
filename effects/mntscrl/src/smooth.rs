//! Smooth's continuous palette, strip coordinate and sky level (spec §4.5,
//! §4.6, §4.7; ruling MS5).
//!
//! The palette is classic's (adapted from the port's `ramp`, `black_bands`
//! and fades in `bins/secondreality/src/parts/mntscrl.rs`, via
//! [`crate::classic::palette`]) with continuous steps and no 62 shortfall.

use crate::classic::{FADE_OUT_TICK, FONT_OFFSET, RAMP_TICK, SCROLL_TICK, in_band};
use crate::data::{Data, HEIGHT, WIDTH};

/// The index from which the picture is leaves (below it, sky).
pub const LEAF_INDEX: u8 = 32;
/// The sky level's diffusion steps over the leaves.
pub const SKY_ITERATIONS: usize = 256;

/// The 6-bit palette at continuous tick τ (spec §4.7). τ is clamped to
/// [0, 2043] as classic's tick.
pub fn palette(data: &Data, tau: f64) -> [[f32; 3]; 256] {
    let tau = tau.clamp(0.0, crate::classic::LAST_TICK as f64);
    let fade_out = FADE_OUT_TICK as f64;
    std::array::from_fn(|e| {
        let target = data.pal[e].map(f64::from);
        let out = if tau >= fade_out {
            target.map(|c| (c - (tau - fade_out)).max(0.0))
        } else {
            let level = if in_band(e) {
                ((tau - RAMP_TICK as f64) / 2.0).clamp(0.0, 63.0)
            } else {
                (tau - 1.0).clamp(0.0, 63.0)
            };
            target.map(|c| c.min(level))
        };
        out.map(|c| c as f32)
    })
}

/// The strip coordinate at surface column u and tick τ (spec §4.5):
/// `u + (τ − 136)/3 − 2/3 − 104`. At a whole tick and a list pixel's cell
/// centre, its floor is classic's strip column.
pub fn strip_coord(u: f64, tau: f64) -> f64 {
    u + (tau - SCROLL_TICK as f64) / 3.0 - 2.0 / 3.0 - FONT_OFFSET as f64
}

/// The sky level b̃ per picture pixel (spec §4.6): the index on sky pixels
/// (index < 32); on leaf pixels the Jacobi diffusion of their in-picture
/// 4-neighbours with the sky fixed, 256 iterations from 0.
pub fn sky_level(data: &Data) -> Vec<f32> {
    let sky = |p: usize| data.bg[p] < LEAF_INDEX;
    let mut level: Vec<f32> = (0..WIDTH * HEIGHT)
        .map(|p| if sky(p) { f32::from(data.bg[p]) } else { 0.0 })
        .collect();
    let leaves: Vec<usize> = (0..WIDTH * HEIGHT).filter(|&p| !sky(p)).collect();
    let mut next = level.clone();
    for _ in 0..SKY_ITERATIONS {
        for &p in &leaves {
            let (x, y) = (p % WIDTH, p / WIDTH);
            let (mut sum, mut n) = (0.0f32, 0.0f32);
            let mut tap = |q: usize| {
                sum += level[q];
                n += 1.0;
            };
            if x > 0 {
                tap(p - 1);
            }
            if x + 1 < WIDTH {
                tap(p + 1);
            }
            if y > 0 {
                tap(p - WIDTH);
            }
            if y + 1 < HEIGHT {
                tap(p + WIDTH);
            }
            next[p] = sum / n;
        }
        std::mem::swap(&mut level, &mut next);
    }
    level
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classic;
    use std::sync::OnceLock;

    fn data() -> &'static Data {
        static DATA: OnceLock<Data> = OnceLock::new();
        DATA.get_or_init(|| Data::new().unwrap())
    }

    #[test]
    fn smooth_scroll_agrees_with_classic() {
        let data = data();
        for tick in [138i64, 500, 1881] {
            let n = tick - SCROLL_TICK;
            for (k, list) in data.lists.iter().enumerate() {
                let k = k as i64;
                if n < k {
                    continue;
                }
                for p in list {
                    let u = f64::from(p.col) + (2 - k) as f64 / 3.0 + 1.0 / 6.0;
                    let s = strip_coord(u, tick as f64).floor() as i64;
                    let want = i64::from(p.col) - FONT_OFFSET + (n - k).div_euclid(3);
                    assert_eq!(s, want, "tick {tick}, list {k}, {p:?}");
                }
            }
        }
    }

    #[test]
    fn smooth_palette_is_continuous() {
        let data = data();
        for t in [12i64, 200, 2010] {
            let c = classic::palette(data, t);
            let s = palette(data, t as f64);
            for e in 0..256 {
                for ch in 0..3 {
                    let d = (s[e][ch] - f32::from(c[e][ch])).abs();
                    assert!(d <= 1.0, "tick {t}, entry {e}: {:?} vs {:?}", s[e], c[e]);
                }
            }
        }
        let before = palette(data, 1978.999);
        let at = palette(data, 1979.0);
        for e in 0..256 {
            for ch in 0..3 {
                assert!((before[e][ch] - at[e][ch]).abs() <= 0.01, "entry {e}");
                assert_eq!(at[e][ch], f32::from(data.pal[e][ch]), "entry {e}");
            }
        }
        assert!(palette(data, 2043.0).iter().flatten().all(|&c| c == 0.0));
        // The full ramp: entry 151's blue reaches 63 before the cue.
        assert_eq!(palette(data, 1978.0)[151], [57.0, 54.0, 63.0]);
    }

    #[test]
    fn the_sky_level_keeps_the_sky() {
        let data = data();
        let level = sky_level(data);
        let (mut lo, mut hi) = (f32::MAX, f32::MIN);
        for (p, &b) in data.bg.iter().enumerate() {
            if b < LEAF_INDEX {
                assert_eq!(level[p], f32::from(b), "sky pixel {p}");
            } else {
                lo = lo.min(level[p]);
                hi = hi.max(level[p]);
            }
        }
        eprintln!("sky level over the leaves: {lo} ..= {hi}");
        // The plan expected 1..=18, the converged harmonic bound. 256 Jacobi
        // steps from 0 do not converge inside the larger leaf areas: measured
        // 0.226 ..= 17.637, with 1,764 leaf pixels below 1 (237 of them next
        // to the sky). What holds is the maximum principle's [0, 18].
        assert!(lo >= 0.0 && hi <= 18.0, "leaf levels {lo} ..= {hi}");
        assert!(lo > 0.2, "every leaf pixel has some sky: {lo}");
    }
}
