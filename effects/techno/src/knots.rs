//! Piecewise curves through knots `(t, value)`, ascending in `t`: TECHNO's
//! flashes and PANICEND's collapse and fade.

/// A knot: `(t, value)`.
pub type Knot = (f64, f64);

/// The segment of `knots` holding `t` and `t`'s fraction along it; `None` at
/// or outside the ends.
fn segment(t: f64, knots: &[Knot]) -> Option<(Knot, Knot, f64)> {
    if t <= knots[0].0 || t >= knots[knots.len() - 1].0 {
        return None;
    }
    let i = knots.partition_point(|k| k.0 <= t);
    let (a, b) = (knots[i - 1], knots[i]);
    Some((a, b, (t - a.0) / (b.0 - a.0)))
}

/// The value of the end of `knots` nearer `t`.
fn end_value(t: f64, knots: &[Knot]) -> f64 {
    if t <= knots[0].0 {
        knots[0].1
    } else {
        knots[knots.len() - 1].1
    }
}

/// The flash of the port's `flash_apply` (`mod.rs`) as knots `(tick, a)`:
/// a is 0 at `zero`, then 32, 64 and 192 on the next three ticks and 256 on
/// the fourth. Between whole ticks smooth runs linearly through them.
pub(crate) const fn flash(zero: f64) -> [Knot; 5] {
    [
        (zero, 0.0),
        (zero + 1.0, 32.0),
        (zero + 2.0, 64.0),
        (zero + 3.0, 192.0),
        (zero + 4.0, 256.0),
    ]
}

/// Linear through `knots`, the end values outside them.
pub fn lerp(t: f64, knots: &[Knot]) -> f64 {
    match segment(t, knots) {
        Some((a, b, s)) => a.1 + (b.1 - a.1) * s,
        None => end_value(t, knots),
    }
}

/// Linear in ln v through `knots` (every value above 0), the end values
/// outside them.
pub fn log_lerp(t: f64, knots: &[Knot]) -> f64 {
    match segment(t, knots) {
        Some((a, b, s)) => (a.1.ln() + (b.1.ln() - a.1.ln()) * s).exp(),
        None => end_value(t, knots),
    }
}
