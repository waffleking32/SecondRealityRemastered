//! The four wipes (spec §4.5, ticks 1250–1437): four columns cleared from the
//! top on the beat, and the flash that whitens the screen between them. The
//! pass lays the columns out in the frame's `srr_core::StripLayout`: in a
//! portrait smooth frame they are four strips across, the first at the top.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/techno/`
//! `bars.rs` (`mode16`, `wipe_iteration`, `row_wait`, `wipe_flash_tick`) and
//! `mod.rs` (`flash_apply` over `mode16`'s `flash_pal`).

use srr_core::Style;

/// Each band's first iteration tick.
pub const WIPE_STARTS: [i64; 4] = [1303, 1339, 1371, 1404];
/// The beats whose row wait ends each band (their flashes follow).
pub const WIPE_BEATS: [i64; 4] = [1335, 1367, 1400, 1432];
/// The white page's first tick.
pub const WHITE_TICK: i64 = 1250;
/// One past the wipes' last tick (doit1's first draw).
pub const END_TICK: i64 = 1438;
/// A band's iterations: `for(a=256;a>-400;a-=32)`.
const ITERATIONS: f64 = 21.0;

/// One wipe frame: each column's cleared rows from the top (of 200), and the
/// flash amount a (0–256).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wipe {
    pub cleared: [f64; 4],
    pub flash: f64,
}

/// The flash's knots (tick, a); a is piecewise linear between them, 256
/// before the first and after the last.
const KNOTS: [(f64, f64); 29] = knots();

const fn knots() -> [(f64, f64); 29] {
    let mut k = [(WHITE_TICK as f64, 256.0); 29];
    let mut b = 0;
    while b < 4 {
        let (s, w) = (WIPE_STARTS[b] as f64, WIPE_BEATS[b] as f64);
        let at = 1 + 7 * b;
        k[at] = (s + 1.0, 256.0);
        k[at + 1] = (s + 9.0, 0.0);
        k[at + 2] = (w, 0.0);
        k[at + 3] = (w + 1.0, 32.0);
        k[at + 4] = (w + 2.0, 64.0);
        k[at + 5] = (w + 3.0, 192.0);
        k[at + 6] = (w + 4.0, 256.0);
        b += 1;
    }
    k
}

fn smooth_flash(t: f64) -> f64 {
    if t <= KNOTS[0].0 {
        return KNOTS[0].1;
    }
    for w in KNOTS.windows(2) {
        let ((t0, a0), (t1, a1)) = (w[0], w[1]);
        if t <= t1 {
            return a0 + (a1 - a0) * (t - t0) / (t1 - t0);
        }
    }
    256.0
}

fn smooth_cleared(t: f64, start: i64) -> f64 {
    let n = (t - start as f64 + 1.0).clamp(0.0, ITERATIONS);
    (n * (n + 1.0) / 2.0).min(200.0)
}

/// The wipe at a tick in [1250, 1438).
///
/// - Classic: whole ticks. Band b's i-th iteration at `S_b + i` clears rows
///   `[0, (i+1)(i+2)/2)`, and a steps per tick.
/// - Smooth: the iteration count `n = t − S_b + 1` is fractional,
///   `z = n(n+1)/2`, and a is piecewise linear through the table's points.
///
/// At whole ticks the two agree.
pub fn at(ticks: f64, style: Style) -> Wipe {
    assert!(
        (WHITE_TICK as f64..END_TICK as f64).contains(&ticks),
        "tick {ticks} is outside the wipes"
    );
    let t = match style {
        Style::Classic => ticks.floor(),
        Style::Smooth => ticks,
    };
    Wipe {
        cleared: WIPE_STARTS.map(|s| smooth_cleared(t, s)),
        flash: smooth_flash(t),
    }
}

/// `mode16`'s `flash_pal` entry 15.
const BLUE: [f64; 3] = [45.0, 52.0, 60.0];

/// The 6-bit colours of index 0 (cleared) and index 15 (the page) under
/// flash a: index 0 is `63a >> 8`, index 15 is
/// `((45, 52, 60)·(256 − a) + 63a) >> 8`. Smooth drops the shift's
/// truncation.
pub fn colours(flash: f64, style: Style) -> ([f32; 3], [f32; 3]) {
    let mix = |c: f64| match style {
        Style::Classic => {
            let a = flash as i32;
            f64::from(((c as i32) * (256 - a) + 63 * a) >> 8)
        }
        Style::Smooth => (c * (256.0 - flash) + 63.0 * flash) / 256.0,
    };
    let zero = mix(0.0) as f32;
    ([zero; 3], BLUE.map(|c| mix(c) as f32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classic(t: i64) -> Wipe {
        at(t as f64, Style::Classic)
    }

    #[test]
    fn the_wipes_fall_and_flash() {
        let w = classic(1305);
        assert_eq!((w.cleared[0], w.cleared[1], w.flash), (6.0, 0.0, 224.0));
        assert_eq!(
            colours(224.0, Style::Classic),
            ([55.0; 3], [60.0, 61.0, 62.0])
        );
        assert_eq!(classic(1320).cleared[0], 171.0);
        assert!(classic(1322).cleared[0] >= 200.0);
        for (t, a) in [(1336, 32.0), (1337, 64.0), (1338, 192.0), (1339, 256.0)] {
            assert_eq!(classic(t).flash, a, "tick {t}");
        }
        // Index 0 at the first beat's flashes: 7, 15, 47.
        for (a, g) in [(32.0, 7.0), (64.0, 15.0), (192.0, 47.0)] {
            assert_eq!(colours(a, Style::Classic).0, [g; 3]);
        }
        assert_eq!(classic(1339).cleared[1], 1.0);
        for t in [1436, 1437] {
            let w = classic(t);
            assert!(w.cleared.iter().all(|&z| z >= 200.0), "tick {t}");
            assert_eq!(w.flash, 256.0, "tick {t}");
        }
        let w = classic(1280);
        assert_eq!((w.cleared, w.flash), ([0.0; 4], 256.0));
        // Between a band's ninth iteration and its beat the flash is 0.
        assert_eq!(classic(1330).flash, 0.0);
        assert_eq!(classic(1304).flash, 256.0);
    }

    #[test]
    fn smooth_wipes_are_continuous() {
        assert_eq!(at(1304.5, Style::Smooth).cleared[0], 2.5 * 3.5 / 2.0);
        assert_eq!(at(1305.5, Style::Smooth).flash, 208.0);
        assert_eq!(at(1336.5, Style::Smooth).flash, 48.0);
        let (z, f) = colours(128.0, Style::Smooth);
        assert_eq!(z, [31.5; 3]);
        assert_eq!(f[0], (45.0 * 128.0 + 63.0 * 128.0) / 256.0);
    }
}
