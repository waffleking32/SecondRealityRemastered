//! Smooth's closed-form curves (spec §4.3). Times are ticks (`f64`); band
//! heights and centres are troll rows (the 320×400 picture's rows, 0.6
//! units each).
//!
//! The knots are classic's cues, from the port's `parts/panicend.rs`
//! (`COLLAPSE_A`, the fade tables uploaded per tick, the line loop and
//! the pulse).

use srr_core::Framing;

use crate::replay::COLLAPSE_A;

/// The troll's painted columns, inclusive (TECHNO's `pass.rs` keeps its
/// own copy private; a test checks these against `decode()`).
pub const PAINTED: (usize, usize) = (44, 276);

/// The troll frame's fit, as `techno::pass::troll_transform`'s.
const FIT_W: f64 = (PAINTED.1 + 1 - PAINTED.0) as f64;
const FIT_H: f64 = 240.0;
/// One troll row in units.
const ROW_UNITS: f64 = 0.6;

/// `R`: the output's half-height in troll rows,
/// `fit_inside(233, 240).1 / (2·0.6)`.
pub fn half_rows(frame: &Framing) -> f64 {
    frame.fit_inside(FIT_W, FIT_H).1 / (2.0 * ROW_UNITS)
}

/// The collapse's knots from tick 2: (2, 50), (k, `COLLAPSE_A[k − 3]`) for
/// k 3..=12, (13, 1).
const BAND_KNOTS: [(f64, f64); 12] = {
    let mut k = [(2.0, 50.0); 12];
    let mut i = 0;
    while i < 10 {
        k[i + 1] = ((i + 3) as f64, COLLAPSE_A[i] as f64);
        i += 1;
    }
    k[11] = (13.0, 1.0);
    k
};

/// The fade's knots: (0, 0), (1, 3), (2, 20), (k, 63 − `COLLAPSE_A[k − 3]`)
/// for k 3..=12, (13, 60).
const FADE_KNOTS: [(f64, f64); 14] = {
    let mut k = [(0.0, 0.0); 14];
    k[1] = (1.0, 3.0);
    k[2] = (2.0, 20.0);
    let mut i = 0;
    while i < 10 {
        k[i + 3] = ((i + 3) as f64, (63 - COLLAPSE_A[i]) as f64);
        i += 1;
    }
    k[13] = (13.0, 60.0);
    k
};

/// A knot: (t, value).
type Knot = (f64, f64);

/// The segment of `knots` (ascending in t) holding `t`, and t's fraction
/// along it; `None` outside the knots.
fn segment(t: f64, knots: &[Knot]) -> Option<(Knot, Knot, f64)> {
    if t <= knots[0].0 || t >= knots[knots.len() - 1].0 {
        return None;
    }
    let i = knots.partition_point(|k| k.0 <= t);
    let (a, b) = (knots[i - 1], knots[i]);
    Some((a, b, (t - a.0) / (b.0 - a.0)))
}

/// The end value of `knots` nearer `t`.
fn end_value(t: f64, knots: &[(f64, f64)]) -> f64 {
    if t <= knots[0].0 {
        knots[0].1
    } else {
        knots[knots.len() - 1].1
    }
}

/// Piecewise-linear interpolation through `knots`, clamped to the end
/// values outside them.
fn lerp_knots(t: f64, knots: &[(f64, f64)]) -> f64 {
    match segment(t, knots) {
        Some((a, b, s)) => a.1 + (b.1 - a.1) * s,
        None => end_value(t, knots),
    }
}

/// Interpolation linear in ln v through `knots` (all v > 0), clamped to the
/// end values outside them.
fn log_lerp_knots(t: f64, knots: &[(f64, f64)]) -> f64 {
    match segment(t, knots) {
        Some((a, b, s)) => (a.1.ln() + (b.1.ln() - a.1.ln()) * s).exp(),
        None => end_value(t, knots),
    }
}

/// `H(t)`: the band's half-height, log-linear through (0, r), (2, 50),
/// (k, `COLLAPSE_A[k − 3]`) for k 3..=12, (13, 1); 1 after.
pub fn band_half(t: f64, r: f64) -> f64 {
    if t < BAND_KNOTS[0].0 {
        log_lerp_knots(t, &[(0.0, r), BAND_KNOTS[0]])
    } else {
        log_lerp_knots(t, &BAND_KNOTS)
    }
}

/// `c(t) = 201 − H/r`: the band's centre row.
pub fn centre(t: f64, r: f64) -> f64 {
    201.0 - band_half(t, r) / r
}

/// `f(t)`: the fade, linear through (0, 0), (1, 3), (2, 20),
/// (k, 63 − `COLLAPSE_A[k − 3]`) for k 3..=12, (13, 60); 60 after.
pub fn fade(t: f64) -> f64 {
    lerp_knots(t, &FADE_KNOTS)
}

/// The flash's ramps, in ticks, on each side of its plateau.
const FLASH_RAMP: f64 = 0.25;

/// `w(t)`: the flash, classic's white entry 0 at tick 1 (ruling PE-M3). It
/// is 1 on [1, 2], with linear ramps 0.75–1 and 2–2.25, so at 120 fps at
/// least one frame (and from t 0, two) shows full white, and at 60 Hz one.
pub fn flash(t: f64) -> f64 {
    let outside = (1.0 - t).max(t - 2.0).max(0.0);
    (1.0 - outside / FLASH_RAMP).max(0.0)
}

/// `ℓ(t) = clamp((136.5 − 3(t − 14))/120.5, 0, 1)`: the line's half-length
/// as a fraction of the distance from x 160.5 to the output's edge. It
/// applies from t ≥ 13 (it is 1 until 19.33).
pub fn line_fraction(t: f64) -> f64 {
    ((136.5 - 3.0 * (t - 14.0)) / 120.5).clamp(0.0, 1.0)
}

/// The dot's 6-bit brightness: none before tick 61, then
/// `cos((min(t, 120) − 61)/120·6π)·31 + 32`, untruncated.
pub fn dot(t: f64) -> Option<f64> {
    (t >= 61.0).then(|| {
        let a = t.min(120.0) - 61.0;
        (a / 120.0 * 6.0 * std::f64::consts::PI).cos() * 31.0 + 32.0
    })
}

/// `m = clamp((0.5 − h/r)/0.25, 0, 1)`: the box filter's weight against
/// Catmull-Rom.
pub fn mix(h: f64, r: f64) -> f64 {
    ((0.5 - h / r) / 0.25).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, what: &str) {
        assert!((a - b).abs() < 1e-9, "{what}: {a} vs {b}");
    }

    #[test]
    fn the_curves_meet_their_knots() {
        for r in [200.0, 345.18] {
            close(band_half(0.0, r), r, "H(0)");
            close(band_half(1.0, r), (r * 50.0).sqrt(), "H(1)");
            close(band_half(2.0, r), 50.0, "H(2)");
            for k in 3..=12 {
                close(
                    band_half(k as f64, r),
                    f64::from(COLLAPSE_A[k - 3]),
                    &format!("H({k})"),
                );
            }
            close(band_half(13.0, r), 1.0, "H(13)");
            close(band_half(400.0, r), 1.0, "H(400)");
            close(centre(0.0, r), 200.0, "c(0)");
            close(centre(13.0, r), 201.0 - 1.0 / r, "c(13)");
        }
        close(band_half(1.0, 200.0), 100.0, "H(1) at r 200");
        // Log-linear between knots: the geometric mean at a midpoint.
        close(band_half(3.5, 200.0), (32.0f64 * 26.0).sqrt(), "H(3.5)");

        for (t, f) in [
            (0.0, 0.0),
            (1.0, 3.0),
            (2.0, 20.0),
            (7.0, 49.0),
            (13.0, 60.0),
        ] {
            close(fade(t), f, &format!("f({t})"));
        }
        close(fade(12.0), 59.0, "f(12)");
        close(fade(1.5), 11.5, "f(1.5)");
        close(fade(300.0), 60.0, "f(300)");

        for (t, w) in [
            (0.0, 0.0),
            (0.75, 0.0),
            (0.875, 0.5),
            (1.0, 1.0),
            (1.25, 1.0),
            (1.5, 1.0),
            (2.0, 1.0),
            (2.125, 0.5),
            (2.25, 0.0),
            (3.0, 0.0),
        ] {
            close(flash(t), w, &format!("w({t})"));
        }

        close(line_fraction(13.0), 1.0, "l(13)");
        close(line_fraction(19.0), 1.0, "l(19)");
        let l = line_fraction(19.3334);
        assert!(l < 1.0 && l > 0.9999, "l(19.3334) = {l}");
        close(line_fraction(59.5), 0.0, "l(59.5)");
        assert!((line_fraction(39.5) - 0.4979).abs() < 1e-4);

        assert_eq!(dot(60.9), None);
        close(dot(61.0).unwrap(), 63.0, "dot(61)");
        close(dot(81.0).unwrap(), 1.0, "dot(81)");
        for t in [120.0, 300.0] {
            let b = dot(t).unwrap();
            assert!((b - 1.38).abs() < 0.005, "dot({t}) = {b}");
        }
        close(dot(120.0).unwrap(), dot(300.0).unwrap(), "the hold");

        let f = |width, height| Framing { width, height };
        close(half_rows(&f(320, 180)), 200.0, "R 16:9");
        close(half_rows(&f(320, 240)), 200.0, "R 4:3");
        close(half_rows(&f(180, 320)), 233.0 * 16.0 / 9.0 / 1.2, "R 9:16");
        assert!((half_rows(&f(180, 320)) - 345.185).abs() < 0.001);

        close(mix(100.0, 200.0), 0.0, "m at 0.5");
        close(mix(50.0, 200.0), 1.0, "m at 0.25");
        close(mix(75.0, 200.0), 0.5, "m between");
        close(mix(200.0, 200.0), 0.0, "m at 1");
        close(mix(1.0, 200.0), 1.0, "m at the line");
    }

    /// Ruling PE-M3: at 120 fps from t 0, at least two frames inside the
    /// flash show full white.
    #[test]
    fn the_flash_reaches_white_at_120_fps() {
        let step = srr_core::TICK_HZ / 120.0;
        let white = (0..20)
            .map(|n| flash(f64::from(n) * step))
            .filter(|&w| w == 1.0)
            .count();
        assert!(white >= 2, "{white} frames at w = 1");
    }
}
