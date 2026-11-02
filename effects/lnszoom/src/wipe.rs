//! The wipe (spec §4.2): two edges a row, six steps a frame, in 1/64-pixel
//! fixed point (`MAIN.C:96-130`; the port's `build_firfade` and `wipe` in
//! `bins/secondreality/src/parts/lnszoom.rs`).

/// `MAIN.C:112`: six steps a frame.
const STEPS: i32 = 6;

/// Row `b`'s seam `f0` and its edges' steps `a1` (rightward) and `a2`
/// (leftward), in 1/64 pixels (`MAIN.C:96-103`).
fn row(b: u32) -> (i32, i32, i32) {
    let b = b as i32;
    let f0 = 170 * 64 + (100 - b) * 50;
    let a1 = (19 + b / 5 + 4) & !7;
    let a2 = (-(19 + (199 - b) / 5 + 4)) & !7;
    (f0, a1, a2)
}

/// Classic's span of row `b` after `n` frames: the picture shows at x in
/// `lo..=hi` (unclipped; empty when `lo > hi`).
pub fn classic_span(b: u32, n: u32) -> (i32, i32) {
    let (f0, a1, a2) = row(b);
    let last = STEPS * n as i32 - 1;
    ((f0 + last * a2) >> 6, (f0 + last * a1) >> 6)
}

/// Smooth's continuous span of row `b` at `n` frames, in pixels:
/// `[start, end)`, empty when `start > end`.
pub fn span(b: u32, n: f64) -> (f64, f64) {
    let (f0, a1, a2) = row(b);
    let x0 = f64::from(f0) / 64.0;
    let last = f64::from(STEPS) * n - 1.0;
    (
        x0 + last * f64::from(a2) / 64.0,
        x0 + last * f64::from(a1) / 64.0 + 1.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classic::classic_frame;
    use crate::data::data;

    fn non_zero(frame: &[u8]) -> usize {
        frame.iter().filter(|&&v| v != 0).count()
    }

    #[test]
    fn the_wipe_closes_at_tick_34() {
        assert_eq!(non_zero(&classic_frame(0)), 0);
        assert_eq!(non_zero(&classic_frame(1)), 1_053);
        assert_eq!(non_zero(&classic_frame(2)), 2_177);
        assert_eq!(classic_frame(34), data().picture);
        assert_ne!(classic_frame(33), data().picture);
        for b in 0..200 {
            for n in 1..=34 {
                let (start, end) = span(b, f64::from(n));
                let (lo, hi) = classic_span(b, n);
                assert_eq!(start.floor() as i32, lo, "row {b} frame {n}");
                assert_eq!((end - 1.0).floor() as i32, hi, "row {b} frame {n}");
            }
            let (start, end) = span(b, 0.0);
            assert!(start > end, "row {b} is empty at 0");
        }
    }
}
