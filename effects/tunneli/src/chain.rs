//! The chain as records (spec §4.2): record j's head `H(j)`, its ramp, and
//! the camera, the chain point `s − 95` at continuous time.
//!
//! Adapted from the port's `bins/secondreality/src/parts/tunneli.rs`
//! (`Tunneli::sync`, `TUN10.PAS:200-225`). The port's chain step at the end
//! of tick j writes `H(j)` and shifts it into `putki[99]`, so at tick n ring
//! x holds record `n − 100 + x`, and ring 5, the camera, record `n − 95`.
//! Because `sx = sy = j`, the two `cosit` terms of x cancel.

use srr_core::Style;

use crate::tables::tables;

/// `:220`: from `veke − 102 = 958` the new record's colour is 0, never drawn.
pub const FIRST_UNCOLOURED: i64 = 958;

/// Record j's head, `(x, row)`: (0, 0) for the zeroed chain (j < 0), else
/// `:202-203` in 16-bit wrapping arithmetic, read back as `i16`.
pub fn head(j: i64) -> [i32; 2] {
    if j < 0 {
        return [0, 0];
    }
    let t = tables();
    let w = |v: i16| v as u16;
    let j = j as u64;
    let cos_j = w(t.cosit[(j & 2047) as usize]);
    let x = cos_j
        .wrapping_sub(w(t.sinit[(j.wrapping_mul(3) & 4095) as usize]))
        .wrapping_sub(cos_j);
    // `:203`'s `sinit[y and 4095]`: the global `y` is never written, so 0.
    let y = w(t.sinit[(j.wrapping_mul(2) & 4095) as usize])
        .wrapping_sub(cos_j)
        .wrapping_add(w(t.sinit[0]));
    [x as i16 as i32, y as i16 as i32]
}

/// Which of the two grey ramps a record is drawn in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ramp {
    /// Colour 64: grey `64 − k`.
    Bright,
    /// Colour 128: grey `(64 − k)·3 div 5`.
    Dim,
}

/// `:219-220`: record j is Dim when `((j + 1) & 15) > 7` (the port's `sy`
/// is already incremented), and has no colour for j < 0 or j ≥ 958.
pub fn ramp(j: i64) -> Option<Ramp> {
    if !(0..FIRST_UNCOLOURED).contains(&j) {
        None
    } else if ((j + 1) & 15) > 7 {
        Some(Ramp::Dim)
    } else {
        Some(Ramp::Bright)
    }
}

/// The camera at time `s` (fractional ticks): the chain point `s − 95`.
/// Classic is linear between whole records; smooth is uniform Catmull–Rom
/// through `head` at ⌊s − 95⌋ − 1 ..= ⌊s − 95⌋ + 2. Both are exact at whole
/// ticks.
pub fn camera(s: f64, style: Style) -> [f64; 2] {
    let p = s - 95.0;
    let i = p.floor();
    let t = p - i;
    let i = i as i64;
    let h = |j: i64| {
        let [x, y] = head(j);
        [x as f64, y as f64]
    };
    let (p1, p2) = (h(i), h(i + 1));
    match style {
        Style::Classic => std::array::from_fn(|c| p1[c] + (p2[c] - p1[c]) * t),
        Style::Smooth => {
            let (p0, p3) = (h(i - 1), h(i + 2));
            let (t2, t3) = (t * t, t * t * t);
            std::array::from_fn(|c| {
                0.5 * (2.0 * p1[c]
                    + (p2[c] - p0[c]) * t
                    + (2.0 * p0[c] - 5.0 * p1[c] + 4.0 * p2[c] - p3[c]) * t2
                    + (3.0 * p1[c] - p0[c] - 3.0 * p2[c] + p3[c]) * t3)
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use srr_core::Style;

    #[test]
    fn the_head_follows_the_ports_sync() {
        for j in -5..=14 {
            assert_eq!(head(j), [0, 0], "j = {j}");
        }
        assert_eq!(head(15), [-1, 0]);
        assert_eq!(head(100), [-6, 1]);
        assert_eq!(head(205), [-8, -9]);
        assert_eq!(head(500), [27, -43]);
        assert_eq!(head(605), [-22, -4]);
        assert_eq!(head(1000), [69, -94]);
        assert_eq!(head(1060), [-35, 6]);
        let (mut xs, mut ys) = ((i32::MAX, i32::MIN), (i32::MAX, i32::MIN));
        for j in 0..=1060 {
            let [x, y] = head(j);
            xs = (xs.0.min(x), xs.1.max(x));
            ys = (ys.0.min(y), ys.1.max(y));
        }
        assert_eq!(xs, (-73, 70));
        assert_eq!(ys, (-94, 87));
    }

    #[test]
    fn records_alternate_eight_bright_eight_dim() {
        use Ramp::*;
        let cases = [
            (-1, None),
            (0, Some(Bright)),
            (6, Some(Bright)),
            (7, Some(Dim)),
            (14, Some(Dim)),
            (15, Some(Bright)),
            (957, Some(Dim)),
            (958, None),
        ];
        for (j, want) in cases {
            assert_eq!(ramp(j), want, "j = {j}");
        }
    }

    #[test]
    fn the_camera_is_exact_at_whole_ticks() {
        for style in [Style::Classic, Style::Smooth] {
            assert_eq!(camera(300.0, style), [-8.0, -9.0]);
        }
        let [a, b] = [head(205), head(206)];
        let mid = [(a[0] + b[0]) as f64 / 2.0, (a[1] + b[1]) as f64 / 2.0];
        assert_eq!(camera(300.5, Style::Classic), mid);
    }

    #[test]
    fn the_smooth_camera_is_exact_at_every_whole_tick() {
        for n in 0..=1060 {
            let h = head(n - 95);
            assert_eq!(camera(n as f64, Style::Smooth), [h[0] as f64, h[1] as f64]);
        }
    }
}
