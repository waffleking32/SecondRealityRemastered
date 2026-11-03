//! Smooth's continuous strip coordinates, fades and ripples (spec §4.7,
//! ruling candidates RS3–RS5, RS8).
//!
//! Not adapted from the port: the port's steps are classic's
//! ([`crate::classic`]); these are their continuous counterparts.

use srr_core::TICK_HZ;

use crate::classic::{FADE_OUT_TICK, LAST_TICK, SCROLL_TICK};
use crate::grid::STRIP_A_MAX;
use crate::strip::{col_plus, row};

/// The middle map's scroll: smooth samples the fit at (a + 0.5, b).
pub const STRIP_SHIFT: f64 = 0.5;
/// The scroll's origin: every map shows N = n at T = 656 + 3n.
pub const SCROLL_ORIGIN: f64 = 656.0;
/// The ripples' speed in wavelengths a second (ruling candidate RS5); 0 is
/// the original's still water.
pub const RIPPLE_SPEED: f64 = 0.2;
/// The water reflects the strip (ruling candidate RS4).
pub const WATER_REFLECTS_STRIP: bool = true;
/// The fade-in's first and the fade-out's red start (spec §4.7's table).
pub const FADE_IN_START: f64 = 8.0;
pub const FADE_OUT_START: f64 = FADE_OUT_TICK as f64 - 0.5;
/// A limit no 6-bit colour reaches: no limit.
pub const NO_LIMIT: f64 = 64.0;

/// The continuous window shift N_s(t) = (t − 656)/3, from tick 654.
pub fn n_s(t: f64) -> Option<f64> {
    (t >= SCROLL_TICK as f64).then(|| (t - SCROLL_ORIGIN) / 3.0)
}

/// The strip coordinates (u, v, w) at box-face point (a, b) and tick t:
/// w the window column, u the strip column (texel j covers [j, j + 1)), v
/// the strip row. `None` before 654 and for a > 100.
pub fn strip_coord(a: f64, b: f64, t: f64) -> Option<(f64, f64, f64)> {
    let n = n_s(t)?;
    if a > STRIP_A_MAX {
        return None;
    }
    let w = col_plus(a + STRIP_SHIFT, b) - 1.0;
    let u = n + w - 158.5;
    let v = 33.5 - row(a + STRIP_SHIFT, b);
    Some((u, v, w))
}

/// The ripples' phase φ at tick t, in wavelengths.
pub fn ripple_phase(t_ticks: f64) -> f64 {
    RIPPLE_SPEED * t_ticks / TICK_HZ
}

/// The fade at tick t as per-channel limits and subtractions, 6-bit units:
/// displayed = max(0, min(C, limit) − sub).
pub fn fade_terms(t: f64) -> ([f64; 3], [f64; 3]) {
    if t < FADE_IN_START || t >= LAST_TICK as f64 {
        ([0.0; 3], [0.0; 3])
    } else if t < FADE_OUT_START {
        let r = (t - FADE_IN_START).max(0.0);
        let gb = ((t - 9.0) / 2.0).max(0.0);
        ([r, gb, gb], [0.0; 3])
    } else {
        let r = 2.0 * (t - FADE_OUT_START);
        let gb = (t - FADE_OUT_TICK as f64).max(0.0);
        ([NO_LIMIT; 3], [r, gb, gb])
    }
}

/// The fade of a final display colour, 6-bit units in and out (spec
/// §4.7's table).
pub fn fade(c: [f64; 3], t: f64) -> [f64; 3] {
    let (limit, sub) = fade_terms(t);
    std::array::from_fn(|k| (c[k].min(limit[k]) - sub[k]).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classic;
    use crate::scene::Path;
    use crate::strip::tests::{data, traced_lists};

    #[test]
    fn smooth_scroll_agrees_with_classic() {
        for t in [1001i64, 1499] {
            let n = (t - 656) / 3;
            assert_eq!(n_s(t as f64), Some(n as f64));
            let (mut total, mut u_exact, mut v_exact) = (0, 0, 0);
            for &(_, band, col, hit) in traced_lists() {
                let Some(h) = hit.filter(|h| h.path == Path::Direct) else {
                    continue;
                };
                total += 1;
                let (u, v, _) = strip_coord(h.a, h.b, t as f64).unwrap();
                let j = n - 159 + i64::from(col);
                let (du, dv) = (u.floor() as i64 - j, v.floor() as i64 - i64::from(band));
                assert!(du.abs() <= 1 && dv.abs() <= 1, "{h:?}: {du} {dv}");
                u_exact += usize::from(du == 0);
                v_exact += usize::from(dv == 0);
            }
            eprintln!("T = {t}: {total} direct, ⌊u⌋ exact {u_exact}, ⌊v⌋ exact {v_exact}");
            assert!(u_exact >= 16_700, "{u_exact}");
            assert!(v_exact >= 17_150, "{v_exact}");
        }
        assert_eq!(strip_coord(0.0, 0.0, 653.9), None);
        assert!(strip_coord(0.0, 0.0, 654.0).is_some());
        assert_eq!(strip_coord(100.5, 0.0, 1000.0), None);
        assert!(strip_coord(100.0, 0.0, 1000.0).is_some());
    }

    #[test]
    fn smooth_fades_land_on_classic() {
        let data = data();
        for t in [9i64, 37, 133, 135, 2000] {
            let pal = classic::palette(data, t);
            for e in [39usize, 200] {
                let got = fade(data.pal[e].map(f64::from), t as f64);
                let mut want = pal[e].map(f64::from);
                // Except the 62 hold: smooth shows the full 63 from 135.
                if (134..FADE_OUT_TICK).contains(&t) {
                    want = data.pal[e].map(f64::from);
                }
                for k in 0..3 {
                    assert!(
                        (got[k] - want[k]).abs() <= 1e-9,
                        "t {t} e {e}: {got:?} {want:?}"
                    );
                }
            }
        }
        // Entry 39 shows its 63 blue at 135, classic 62.
        assert_eq!(fade([53.0, 53.0, 63.0], 135.0), [53.0, 53.0, 63.0]);
        assert_eq!(classic::palette(data, 135)[39], [53, 53, 62]);

        let white = [63.0; 3];
        for t in [0.0, 5.0, 7.999, 2052.0, 2100.0] {
            assert_eq!(fade(white, t), [0.0; 3], "t {t}");
        }
        assert_eq!(fade(white, 8.0), [0.0; 3]);
        assert_eq!(fade(white, 9.0), [1.0, 0.0, 0.0]);
        // Continuous across 1987.5 and 1988.
        for t in [1987.5, 1988.0] {
            let (a, b) = (fade(white, t - 1e-9), fade(white, t + 1e-9));
            for k in 0..3 {
                assert!((a[k] - b[k]).abs() < 1e-6, "t {t}: {a:?} {b:?}");
            }
        }
        assert_eq!(fade(white, 1988.0), [62.0, 63.0, 63.0]);
        assert!(fade(white, 2051.999).iter().all(|&v| v < 1e-2));

        assert_eq!(ripple_phase(0.0), 0.0);
        assert!((ripple_phase(TICK_HZ * 5.0) - 1.0).abs() < 1e-12);
        const { assert!(WATER_REFLECTS_STRIP) };
    }
}
