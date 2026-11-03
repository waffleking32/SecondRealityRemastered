//! The palette washes (spec §3, §4.3): the original's integer copies of
//! `PAL.PAL` towards white, which copy shows at a tick in classic, and
//! smooth's continuous wash.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/pam.rs`
//! (`WFADE`, `Pam::washes`, `OPENING_COPY`, and `step`'s `wfade[f]`, shown a
//! tick after its frame).

use crate::anim::palette;
use crate::timeline::{FIRST_DRAW, STEP, WHITE_FROM};

/// `OUTTAA.C:22-26` `wfade[100]`, with the 59 initialisers the source writes;
/// the loop indexes 1–45.
pub const WFADE: [u8; 59] = [
    63, 32, 16, 8, 4, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1,
    2, 4, 6, 9, 14, 20, 28, 37, 46, 56, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63, 63,
    63, 63, 63,
];

/// The copy the setup puts up at the gate and the loop ends on
/// (`OUTTAA.C:41`, `wfade[41..=45]`).
pub const WHITE: u8 = 63;

/// The last step whose copy is a wash knot: step 41 queues `wfade[41]` = 63,
/// shown from [`WHITE_FROM`].
const LAST_KNOT_STEP: i64 = 41;

/// Copy `a` of `PAL.PAL` (`OUTTAA.C:36-37`): entry-wise
/// `⌊(63a + (64 − a)·p) / 64⌋`. Copy 0 is `PAL.PAL`; copy 63 is 62 except
/// where `PAL.PAL` has 63.
pub fn copy(a: u8) -> [[u8; 3]; 256] {
    assert!(a <= WHITE, "copy {a} past the 64 copies");
    let a = u32::from(a);
    palette().map(|rgb| rgb.map(|p| ((63 * a + (64 - a) * u32::from(p)) / 64) as u8))
}

/// The copy classic shows at whole tick `tick` (spec §4.4): 63 before 201,
/// `wfade[⌊(tick − 201)/4⌋ + 1]` for 201 ≤ tick < 361, 63 from 361.
pub fn classic_copy(tick: i64) -> u8 {
    let first = FIRST_DRAW + 1;
    if tick < first || tick >= WHITE_FROM {
        WHITE
    } else {
        WFADE[((tick - first) / STEP + 1) as usize]
    }
}

/// Smooth's wash a_s(t), in copy units 0–63 (spec §4.3, ruling PM6):
/// piecewise-linear through (196, 63), (200, 63) and (201 + 4(f − 1), e_f)
/// for f = 1..=41, where e_f is `wfade[f]` but 0 where `wfade[f]` = 1 (copy 1
/// shows as copy 0); 63 from 361. Before the gate it holds the first knot's
/// value (the hold shows no wash). The shown colour is d′ = w + (1 − w)·d with
/// w = a_s/63, so w is 1 at 196–200 and from 361.
pub fn smooth_wash(t: f64) -> f64 {
    let first = (FIRST_DRAW + 1) as f64;
    let step = STEP as f64;
    if t <= FIRST_DRAW as f64 || t >= WHITE_FROM as f64 {
        return f64::from(WHITE);
    }
    // Between knot f (at 201 + 4(f − 1)) and the one before it: the one
    // before step 1's is (200, 63).
    let (t0, a0, a1) = if t < first {
        (FIRST_DRAW as f64, f64::from(WHITE), effective(1))
    } else {
        let f = (((t - first) / step).floor() as i64 + 1).min(LAST_KNOT_STEP - 1);
        (
            first + step * (f - 1) as f64,
            effective(f),
            effective(f + 1),
        )
    };
    let span = if t < first { 1.0 } else { step };
    a0 + (a1 - a0) * (t - t0) / span
}

/// Step f's effective copy (spec §4.3): `wfade[f]`, but copy 1 shows as copy 0.
fn effective(f: i64) -> f64 {
    match WFADE[f as usize] {
        1 => 0.0,
        a => f64::from(a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wfade_is_outtaa_c() {
        // Spec §3: wfade[1..=45].
        let mut want = vec![32, 16, 8, 4, 2, 1];
        want.extend([0; 23]);
        want.extend([1, 2, 4, 6, 9, 14, 20, 28, 37, 46, 56]);
        want.extend([63; 5]);
        assert_eq!(&WFADE[1..=45], &want[..]);
        assert_eq!(WFADE[0], 63);
        assert!(WFADE[41..].iter().all(|&a| a == 63));
    }

    #[test]
    fn copy_zero_and_one_are_the_palette() {
        let p = palette();
        assert_eq!(copy(0), p);
        assert_eq!(copy(1), p, "⌊63(p + 1)/64⌋ = p for p ≤ 63");
    }

    #[test]
    fn copy_sixty_three_is_sixty_two_but_where_pal_pal_has_sixty_three() {
        let p = palette();
        let white = copy(WHITE);
        let mut has_63 = Vec::new();
        for (e, (w, p)) in white.iter().zip(&p).enumerate() {
            for c in 0..3 {
                let want = if p[c] == 63 { 63 } else { 62 };
                assert_eq!(w[c], want, "entry {e} channel {c}");
            }
            if p.contains(&63) {
                has_63.push(e);
            }
        }
        // Entry 42 is PAL.PAL's pure green (0, 63, 0), entry 43 its white.
        assert_eq!(has_63, [42, 43]);
        assert_eq!(white[42], [62, 63, 62]);
        assert_eq!(white[43], [63, 63, 63]);
    }

    #[test]
    fn copies_follow_the_formula() {
        let p = palette();
        for a in [2u8, 16, 32, 56] {
            let c = copy(a);
            for e in 0..256 {
                for ch in 0..3 {
                    let v = u32::from(p[e][ch]);
                    let a = u32::from(a);
                    assert_eq!(u32::from(c[e][ch]), (63 * a + (64 - a) * v) / 64);
                }
            }
        }
    }

    #[test]
    fn classic_copy_is_the_ports() {
        for t in 196..=200 {
            assert_eq!(classic_copy(t), 63, "tick {t}");
        }
        for t in 201..=204 {
            assert_eq!(classic_copy(t), 32, "tick {t}");
        }
        assert_eq!(classic_copy(205), 16);
        assert_eq!(classic_copy(221), 1);
        assert_eq!(classic_copy(225), 0);
        assert_eq!(classic_copy(316), 0);
        assert_eq!(classic_copy(317), 1);
        assert_eq!(classic_copy(321), 2);
        for t in 357..=360 {
            assert_eq!(classic_copy(t), 56, "tick {t}");
        }
        for t in 361..=376 {
            assert_eq!(classic_copy(t), 63, "tick {t}");
        }
    }

    #[test]
    fn the_smooth_wash_passes_through_the_knots() {
        let knots = [
            (196.0, 63.0),
            (200.0, 63.0),
            (201.0, 32.0),
            (217.0, 2.0),
            (221.0, 0.0),
            (317.0, 0.0),
            (321.0, 2.0),
            (357.0, 56.0),
            (361.0, 63.0),
            (376.0, 63.0),
        ];
        for (t, a) in knots {
            assert_eq!(smooth_wash(t), a, "t = {t}");
        }
        // Linear in between.
        assert_eq!(smooth_wash(203.0), 24.0);
        assert_eq!(smooth_wash(219.0), 1.0);
        assert_eq!(smooth_wash(200.5), 47.5);
        assert_eq!(smooth_wash(359.0), 59.5);
        // Pure white from 361 (ruling PM6).
        for t in [361.0, 361.5, 370.0, 376.0, 376.99] {
            assert_eq!(smooth_wash(t) / 63.0, 1.0, "t = {t}");
        }
    }

    #[test]
    fn the_smooth_wash_is_continuous_and_monotone_between_knots() {
        // Every whole knot equals the effective copy; between knots the wash
        // never leaves the interval of its two ends.
        let mut knots: Vec<(f64, f64)> = vec![(196.0, 63.0), (200.0, 63.0)];
        for f in 1..=41i64 {
            let e = match WFADE[f as usize] {
                1 => 0,
                a => a,
            };
            knots.push(((201 + 4 * (f - 1)) as f64, f64::from(e)));
        }
        for w in knots.windows(2) {
            let ((t0, a0), (t1, a1)) = (w[0], w[1]);
            assert_eq!(smooth_wash(t0), a0);
            let mut prev = a0;
            for i in 1..=64 {
                let t = t0 + (t1 - t0) * f64::from(i) / 64.0;
                let a = smooth_wash(t);
                assert!(a >= a0.min(a1) && a <= a0.max(a1), "t = {t}");
                if a1 >= a0 {
                    assert!(a >= prev, "t = {t}");
                } else {
                    assert!(a <= prev, "t = {t}");
                }
                assert!(
                    (a - prev).abs() <= (a1 - a0).abs() / 64.0 + 1e-9,
                    "jump at {t}"
                );
                prev = a;
            }
            assert_eq!(prev, a1);
        }
    }
}
