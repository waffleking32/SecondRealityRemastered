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

/// Piecewise-linear interpolation through `knots` (ascending in t),
/// clamped to the end values outside them.
fn lerp_knots(t: f64, knots: &[(f64, f64)]) -> f64 {
    let (first, last) = (knots[0], knots[knots.len() - 1]);
    if t <= first.0 {
        return first.1;
    }
    if t >= last.0 {
        return last.1;
    }
    let i = knots.partition_point(|k| k.0 <= t);
    let (a, b) = (knots[i - 1], knots[i]);
    a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0)
}

/// `H(t)`: the band's half-height, log-linear through (0, r), (2, 50),
/// (k, `COLLAPSE_A[k − 3]`) for k 3..=12, (13, 1); 1 after.
pub fn band_half(t: f64, r: f64) -> f64 {
    let mut knots = vec![(0.0, r.ln()), (2.0, 50f64.ln())];
    knots.extend(
        COLLAPSE_A[..10]
            .iter()
            .enumerate()
            .map(|(k, &a)| ((k + 3) as f64, f64::from(a).ln())),
    );
    knots.push((13.0, 0.0));
    lerp_knots(t, &knots).exp()
}

/// `c(t) = 201 − H/r`: the band's centre row.
pub fn centre(t: f64, r: f64) -> f64 {
    201.0 - band_half(t, r) / r
}

/// `f(t)`: the fade, linear through (0, 0), (1, 3), (2, 20),
/// (k, 63 − `COLLAPSE_A[k − 3]`) for k 3..=12, (13, 60); 60 after.
pub fn fade(t: f64) -> f64 {
    let mut knots = vec![(0.0, 0.0), (1.0, 3.0), (2.0, 20.0)];
    knots.extend(
        COLLAPSE_A[..10]
            .iter()
            .enumerate()
            .map(|(k, &a)| ((k + 3) as f64, f64::from(63 - a))),
    );
    knots.push((13.0, 60.0));
    lerp_knots(t, &knots)
}

/// `w(t) = max(0, 1 − 2|t − 1.5|)`: the flash, classic's white entry 0
/// at tick 1 as a ramp over ticks 1–2.
pub fn flash(t: f64) -> f64 {
    (1.0 - 2.0 * (t - 1.5).abs()).max(0.0)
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
            (1.0, 0.0),
            (1.5, 1.0),
            (1.25, 0.5),
            (2.0, 0.0),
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
}
