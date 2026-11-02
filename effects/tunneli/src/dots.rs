//! The dots (spec §4.5): one instance per dot, 64 per ring, far to near and
//! within a ring in table order. Classic snaps `pcalc[sade(d)]` plus the
//! ring's offset to the original pixel; smooth evaluates the continuous
//! ellipse unrounded and gives the dot a diameter that grows with nearness.
//!
//! Adapted from the port's `bins/secondreality/src/parts/tunneli.rs`
//! (`Tunneli::draw`, `TUN10.PAS:152-198`): ring x's dot a is plotted at
//! `pcalc[sade[x]][a] + H(j) − H(n − 95)`, clipped to the 320×200 screen.

use bytemuck::{Pod, Zeroable};
use srr_core::Style;

use crate::rings::{Ring, rings_at};
use crate::tables::{DOTS, sade, tables};

/// One dot, as the GPU instance reads it (20 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct Dot {
    /// The centre in reference units: `x`.
    pub x: f32,
    /// The centre in reference units: `1.2·row`.
    pub y: f32,
    /// Smooth's diameter in reference units (classic ignores it).
    pub size: f32,
    /// A 6-bit display value (0..=63).
    pub grey: f32,
    /// The opacity, 0..=1 (classic ignores it: its rings are all opaque).
    pub alpha: f32,
}

/// At most 76 rings of 64 dots.
pub const MAX_DOTS: usize = 76 * 64;

/// The original's screen.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 200;

/// A 200-line row is 1.2 square units.
const ROW: f64 = 1.2;

/// The original pixels `(X, Y)` of `ring`'s 64 dots in classic.
fn classic_cells(ring: &Ring) -> impl Iterator<Item = (i64, i64)> + '_ {
    let ellipse = &tables().pcalc[sade(ring.depth) as usize];
    ellipse.iter().map(move |&[px, py]| {
        let snap = |v: f64| (v + 0.5).floor() as i64;
        (
            snap(f64::from(px) + ring.offset[0]),
            snap(f64::from(py) + ring.offset[1]),
        )
    })
}

/// Smooth's ellipse radius at depth `d`, `16384/(7d + 95) + 10`.
fn smooth_z(d: f64) -> f64 {
    16384.0 / (7.0 * d + 95.0) + 10.0
}

/// The dots of `rings` (from [`rings_at`] at time `s` in `style`), in ring
/// order and then a = 0..63. The rings already carry `s` in their depths and
/// offsets. Smooth skips rings of alpha or grey 0 (the camera's ring at d = 5).
pub fn dots(rings: &[Ring], _s: f64, style: Style) -> Vec<Dot> {
    let mut out = Vec::with_capacity(rings.len() * DOTS);
    for ring in rings {
        let grey = ring.grey as f32;
        match style {
            Style::Classic => out.extend(classic_cells(ring).map(|(x, y)| Dot {
                x: (x as f64 + 0.5) as f32,
                y: (ROW * (y as f64 + 0.5)) as f32,
                size: 1.0,
                grey,
                alpha: 1.0,
            })),
            Style::Smooth => {
                if ring.grey <= 0.0 || ring.alpha <= 0.0 {
                    continue;
                }
                let alpha = ring.alpha as f32;
                let z = smooth_z(ring.depth);
                let size = (ROW * (z / smooth_z(80.0)).sqrt()) as f32;
                out.extend((0..DOTS).map(|a| {
                    let angle = a as f64 * std::f64::consts::PI / 32.0;
                    let x = 160.0 + 1.7 * z * angle.sin() + ring.offset[0];
                    let row = 100.0 + z * angle.cos() + ring.offset[1];
                    Dot {
                        x: (x + 0.5) as f32,
                        y: (ROW * (row + 0.5)) as f32,
                        size,
                        grey,
                        alpha,
                    }
                }));
            }
        }
    }
    out
}

/// The classic frame at time `s` on the original's 320×200 grid, row-major:
/// each pixel's 6-bit grey (0 is unlit), the dots painted far to near and
/// clipped to the screen.
pub fn classic_raster(s: f64) -> Vec<u8> {
    let mut raster = vec![0u8; WIDTH * HEIGHT];
    for ring in rings_at(s, Style::Classic) {
        for (x, y) in classic_cells(&ring) {
            if (0..WIDTH as i64).contains(&x) && (0..HEIGHT as i64).contains(&y) {
                raster[y as usize * WIDTH + x as usize] = ring.grey as u8;
            }
        }
    }
    raster
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The dots of the ring of `record` at `s`, or `None` when it is not drawn.
    fn ring_dots(s: f64, record: i64, style: Style) -> Option<Vec<Dot>> {
        let rings = rings_at(s, style);
        let ring = rings.iter().find(|r| r.record == record)?;
        let d = dots(std::slice::from_ref(ring), s, style);
        (!d.is_empty()).then_some(d)
    }

    #[test]
    fn classic_dots_land_on_the_ports_pixels() {
        for (s, record, [px, py]) in [
            (300.0, 280, [149, 142]),
            (300.0, 240, [183, 140]),
            (300.0, 210, [165, 205]),
            (700.0, 680, [191, 191]),
            (700.0, 640, [182, 197]),
            (700.0, 610, [148, 213]),
        ] {
            let d = ring_dots(s, record, Style::Classic).expect("drawn")[0];
            let (x, y) = (px as f64 + 0.5, 1.2 * (py as f64 + 0.5));
            assert!(
                (f64::from(d.x) - x).abs() < 1e-4 && (f64::from(d.y) - y).abs() < 1e-4,
                "s {s} record {record}: {d:?}, not ({x}, {y})"
            );
        }
    }

    #[test]
    fn the_classic_raster_lights_the_ports_pixel_counts() {
        // The port's own frames light 1,406 (tick 60), 3,690 (300), 3,518
        // (700) and 2,678 (1000) pixels: a subset of these, with identical
        // greys. The rest are the original's erase holes (spec §4.6), which
        // the remaster does not reproduce.
        for (t, lit) in [
            (19.0, 0),
            (20.0, 64),
            (30.0, 256),
            (60.0, 1_417),
            (300.0, 3_924),
            (700.0, 3_814),
            (1000.0, 2_768),
            (1040.0, 345),
            (1051.0, 6),
            (1052.0, 0),
        ] {
            let n = classic_raster(t).iter().filter(|&&g| g != 0).count();
            assert_eq!(n, lit, "t = {t}");
        }
    }

    #[test]
    fn smooth_is_within_rounding_of_classic() {
        for s in [300.0, 700.0] {
            let classic = rings_at(s, Style::Classic);
            assert!(!classic.is_empty());
            for ring in &classic {
                let c = ring_dots(s, ring.record, Style::Classic).unwrap();
                let m = ring_dots(s, ring.record, Style::Smooth).expect("smooth draws it");
                assert_eq!(m.len(), DOTS);
                for (a, (c, m)) in c.iter().zip(&m).enumerate() {
                    assert!(
                        (c.x - m.x).abs() <= 2.5 && (c.y - m.y).abs() <= 1.5 * 1.2,
                        "s {s} record {} a {a}: classic {c:?}, smooth {m:?}",
                        ring.record
                    );
                }
            }
        }
    }

    #[test]
    fn smooth_motion_is_continuous() {
        let mut s = 20.0;
        let mut checked = 0;
        while s <= 1050.0 {
            for ring in rings_at(s, Style::Smooth) {
                let (Some(a), Some(b)) = (
                    ring_dots(s, ring.record, Style::Smooth),
                    ring_dots(s + 0.01, ring.record, Style::Smooth),
                ) else {
                    continue;
                };
                for (p, q) in a.iter().zip(&b) {
                    let moved = (p.x - q.x).hypot(p.y - q.y);
                    assert!(moved < 0.5, "s {s} record {}: {moved}", ring.record);
                    checked += 1;
                }
            }
            s += 7.3;
        }
        assert!(checked > 100_000, "{checked}");
    }

    #[test]
    fn the_camera_ring_fades_its_opacity_not_its_grey() {
        // Record 206 is at d = 206 + 100 − 300.5 = 5.5.
        let s = 300.5;
        let rings = rings_at(s, Style::Smooth);
        let ring = rings.iter().find(|r| r.depth == 5.5).unwrap();
        let d = dots(std::slice::from_ref(ring), s, Style::Smooth);
        assert_eq!(d.len(), DOTS);
        let bright = 64.0 - 5.5 / 1.3;
        let want = match ring.ramp {
            crate::chain::Ramp::Bright => bright,
            crate::chain::Ramp::Dim => 0.6 * bright,
        } as f32;
        for dot in &d {
            assert_eq!(dot.alpha, 0.5, "{dot:?}");
            assert_eq!(dot.grey, want, "{dot:?}");
        }
        // Classic dots are always opaque; so are smooth's away from the camera.
        for dot in dots(&rings_at(s, Style::Classic), s, Style::Classic) {
            assert_eq!(dot.alpha, 1.0, "{dot:?}");
        }
        let far: Vec<_> = rings_at(s, Style::Smooth)
            .into_iter()
            .filter(|r| r.depth >= 6.0)
            .collect();
        for dot in dots(&far, s, Style::Smooth) {
            assert_eq!(dot.alpha, 1.0, "{dot:?}");
        }
    }

    #[test]
    fn the_dot_count_is_bounded() {
        for style in [Style::Classic, Style::Smooth] {
            for i in 0..=(1060 * 4) {
                let s = i as f64 * 0.25;
                let n = dots(&rings_at(s, style), s, style).len();
                assert!(n <= MAX_DOTS, "{style:?} s = {s}: {n}");
            }
        }
    }
}
