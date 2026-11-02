//! The rings at continuous time (spec §4.2, §4.3): every coloured record
//! inside the style's depth window, at depth `d = j + 100 − s`, far to near.
//!
//! Adapted from the port's `bins/secondreality/src/parts/tunneli.rs`
//! (`Tunneli::draw`, `TUN10.PAS:152-198`, and `ring_colour`): at whole tick
//! n, ring x is record `n − 100 + x` at depth x, offset `H(j) − H(n − 95)`,
//! with colour `c(j) + round(x / 1.3)`.

use srr_core::Style;

use crate::chain::{Ramp, camera, head, ramp};

/// The part's length in ticks: frames 0..=1060 (`veke`).
pub const DURATION_TICKS: f64 = 1061.0;

/// The last whole tick, `veke`.
const LAST_TICK: f64 = DURATION_TICKS - 1.0;

/// Classic's depth window: the port's rings 6..=80 (k ≥ 5 is d ≥ 5.85).
const CLASSIC_NEAR_K: i64 = 5;
const CLASSIC_FAR: f64 = 80.0;
/// Smooth's depth window, `5 ≤ d < 81`.
const SMOOTH_NEAR: f64 = 5.0;
const SMOOTH_FAR: f64 = 81.0;

/// One ring: a chain record at a depth.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    /// The chain record j.
    pub record: i64,
    /// `j + 100 − s`; the port's ring index at whole ticks.
    pub depth: f64,
    /// `head(record) − camera(s)`, in original pixels and rows.
    pub offset: [f64; 2],
    pub ramp: Ramp,
    /// A 6-bit display value (0..=63).
    pub grey: f64,
    /// The opacity, 0..=1: smooth's camera fade, 1 elsewhere.
    pub alpha: f64,
}

/// Classic's depth level, the port's `round(x / 1.3)`.
fn classic_k(d: f64) -> i64 {
    (d / 1.3 + 0.5).floor() as i64
}

/// The grey of a record of ramp `ramp` at depth `d`, a 6-bit display value.
/// Classic: the integer ramps at `k = ⌊d/1.3 + ½⌋`, Bright `64 − k`, Dim
/// `(64 − k)·3 div 5` (the release's 3/5 ramp). Smooth: `64 − d/1.3`, Dim
/// 0.6 of it, times the far fade `clamp(81 − d, 0, 1)`. The camera end fades
/// the opacity instead ([`alpha`]).
pub fn grey(d: f64, ramp: Ramp, style: Style) -> f64 {
    match style {
        Style::Classic => {
            let g = 64 - classic_k(d);
            match ramp {
                Ramp::Bright => g as f64,
                Ramp::Dim => (g * 3 / 5) as f64,
            }
        }
        Style::Smooth => {
            let bright = 64.0 - d / 1.3;
            let base = match ramp {
                Ramp::Bright => bright,
                Ramp::Dim => 0.6 * bright,
            };
            base * (SMOOTH_FAR - d).clamp(0.0, 1.0)
        }
    }
}

/// The opacity of a record at depth `d`. Smooth: the camera fade
/// `clamp(d − 5, 0, 1)`, an opacity so that the ring nearest the camera does
/// not paint near-black dots over the far rings behind it (the far fade can
/// stay a grey: the farthest ring is drawn first, over black). Classic: 1.
pub fn alpha(d: f64, style: Style) -> f64 {
    match style {
        Style::Classic => 1.0,
        Style::Smooth => (d - SMOOTH_NEAR).clamp(0.0, 1.0),
    }
}

fn in_window(d: f64, style: Style) -> bool {
    match style {
        Style::Classic => classic_k(d) >= CLASSIC_NEAR_K && d <= CLASSIC_FAR,
        Style::Smooth => (SMOOTH_NEAR..SMOOTH_FAR).contains(&d),
    }
}

/// The rings drawn at time `s` (fractional ticks, clamped to `[0, 1060]`),
/// far to near.
pub fn rings_at(s: f64, style: Style) -> Vec<Ring> {
    let s = s.clamp(0.0, LAST_TICK);
    let cam = camera(s, style);
    // d = j + 100 − s in [5, 81) covers both windows.
    let nearest = (s - 100.0 + SMOOTH_NEAR).floor() as i64;
    let farthest = (s - 100.0 + SMOOTH_FAR).ceil() as i64;
    (nearest..=farthest)
        .rev()
        .filter_map(|record| {
            let ramp = ramp(record)?;
            let depth = record as f64 + 100.0 - s;
            if !in_window(depth, style) {
                return None;
            }
            let [hx, hy] = head(record);
            Some(Ring {
                record,
                depth,
                offset: [hx as f64 - cam[0], hy as f64 - cam[1]],
                ramp,
                grey: grey(depth, ramp, style),
                alpha: alpha(depth, style),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chain::Ramp;
    use srr_core::Style;

    fn find(rings: &[Ring], record: i64) -> &Ring {
        rings.iter().find(|r| r.record == record).unwrap()
    }

    #[test]
    fn whole_tick_rings_are_the_ports() {
        let rings = rings_at(300.0, Style::Classic);
        assert_eq!(rings.len(), 75);
        let records: Vec<i64> = rings.iter().map(|r| r.record).collect();
        assert_eq!(records, (206..=280).rev().collect::<Vec<_>>());

        for (record, depth, offset, ramp, grey) in [
            (280, 80.0, [-11.0, 7.0], Ramp::Dim, 1.0),
            (240, 40.0, [23.0, -13.0], Ramp::Bright, 33.0),
            (210, 10.0, [5.0, -4.0], Ramp::Bright, 56.0),
        ] {
            let r = find(&rings, record);
            assert_eq!(r.depth, depth, "record {record}");
            assert_eq!(r.offset, offset, "record {record}");
            assert_eq!(r.ramp, ramp, "record {record}");
            assert_eq!(r.grey, grey, "record {record}");
        }

        let rings = rings_at(700.0, Style::Classic);
        for (record, offset) in [
            (680, [31.0, 56.0]),
            (640, [22.0, 44.0]),
            (610, [-12.0, 4.0]),
        ] {
            assert_eq!(find(&rings, record).offset, offset, "record {record}");
        }
    }

    #[test]
    fn the_classic_greys_are_the_ramps() {
        for (d, bright, dim) in [(80.0, 2.0, 1.0), (40.0, 33.0, 19.0), (6.0, 59.0, 35.0)] {
            assert_eq!(grey(d, Ramp::Bright, Style::Classic), bright, "d = {d}");
            assert_eq!(grey(d, Ramp::Dim, Style::Classic), dim, "d = {d}");
        }
    }

    #[test]
    fn the_smooth_greys_fade_at_both_ends() {
        assert_eq!(grey(40.0, Ramp::Bright, Style::Smooth), 64.0 - 40.0 / 1.3);
        assert_eq!(
            grey(40.0, Ramp::Dim, Style::Smooth),
            0.6 * (64.0 - 40.0 / 1.3)
        );
        assert_eq!(
            grey(80.5, Ramp::Bright, Style::Smooth),
            0.5 * (64.0 - 80.5 / 1.3)
        );
        // The camera end fades the opacity, not the grey (ruling T3): a
        // near-black opaque ring would occlude the far dots behind it.
        assert_eq!(grey(5.5, Ramp::Bright, Style::Smooth), 64.0 - 5.5 / 1.3);
        assert_eq!(grey(5.0, Ramp::Bright, Style::Smooth), 64.0 - 5.0 / 1.3);
        assert_eq!(alpha(5.5, Style::Smooth), 0.5);
        assert_eq!(alpha(5.0, Style::Smooth), 0.0);
        assert_eq!(alpha(6.0, Style::Smooth), 1.0);
        assert_eq!(alpha(80.5, Style::Smooth), 1.0);
        assert_eq!(alpha(5.85, Style::Classic), 1.0);
    }

    #[test]
    fn the_tunnel_forms_and_empties_on_the_ports_ticks() {
        let c = |s| rings_at(s, Style::Classic);
        assert!(c(19.0).is_empty());
        let r = c(20.0);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].record, r[0].depth), (0, 80.0));
        assert_eq!(c(97.0).len(), 75);
        assert_eq!(c(978.0)[0].depth, 79.0);
        let r = c(1051.0);
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].record, r[0].depth), (957, 6.0));
        assert!(c(1052.0).is_empty());
        assert!(rings_at(18.9, Style::Smooth).is_empty());
        assert!(rings_at(1060.0, Style::Smooth).is_empty());
    }

    #[test]
    fn rings_never_exceed_76() {
        for style in [Style::Classic, Style::Smooth] {
            for i in 0..=(1060 * 4) {
                let s = i as f64 * 0.25;
                let rings = rings_at(s, style);
                assert!(rings.len() <= 76, "{style:?} s = {s}: {}", rings.len());
                assert!(
                    rings.windows(2).all(|w| w[0].depth > w[1].depth),
                    "{style:?} s = {s}: not far to near"
                );
            }
        }
    }

    #[test]
    fn whole_tick_dot_zero_is_the_ports() {
        // Spec §5: dot 0 of `pcalc[sade(d)]` plus the offset.
        let t = crate::tables::tables();
        for (s, record, row, dot0) in [
            (300.0, 280, 25, [149, 142]),
            (300.0, 240, 43, [183, 140]),
            (300.0, 210, 99, [165, 205]),
            (700.0, 680, 25, [191, 191]),
            (700.0, 640, 43, [182, 197]),
            (700.0, 610, 99, [148, 213]),
        ] {
            let rings = rings_at(s, Style::Classic);
            let r = find(&rings, record);
            assert_eq!(crate::tables::sade(r.depth), row);
            let p = t.pcalc[row as usize][0];
            let got = [p[0] as f64 + r.offset[0], p[1] as f64 + r.offset[1]];
            assert_eq!(
                got,
                [dot0[0] as f64, dot0[1] as f64],
                "s {s} record {record}"
            );
        }
    }
}
