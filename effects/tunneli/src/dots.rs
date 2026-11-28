//! The dots (spec §4.5): one instance per dot, 64 per ring, far to near and
//! within a ring in table order. Classic snaps `pcalc[sade(d)]` plus the
//! ring's offset to the original pixel; smooth evaluates the continuous
//! ellipse unrounded and draws a fine point, a fraction of the original pixel
//! across, that grows with nearness and is brightened where it is smaller, so
//! that each dot's light follows the grey ramp alone.
//!
//! Adapted from the port's `bins/secondreality/src/parts/tunneli.rs`
//! (`Tunneli::draw`, `TUN10.PAS:152-198`): ring x's dot a is plotted at
//! `pcalc[sade[x]][a] + H(j) − H(n − 95)`, clipped to the 320×200 screen.

use bytemuck::{Pod, Zeroable};
use srr_core::Style;

use crate::rings::{Ring, rings_at};
use crate::tables::{DOTS, sade, tables};

/// One dot, as the GPU instance reads it (24 bytes).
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
    /// Smooth's multiplier on the grey's linear light, [`smooth_gain`]
    /// (classic ignores it).
    pub gain: f32,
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

/// The depth of the far end, the port's ring 80.
const FAR_DEPTH: f64 = 80.0;
/// The depth of the camera, where smooth's window ends and its dots are the
/// largest.
const CAMERA_DEPTH: f64 = 5.0;

/// Smooth's dot diameter at the far end, in reference units (one unit is an
/// original pixel's width; the original's dot is one pixel, 1 × 1.2 units).
///
/// Chosen in review round 3 ("dots are too big", when this was 1.2), then
/// raised from 0.3 after review: at 0.3 the tunnel gave a quarter of
/// classic's light and the far wall faded into black at viewing size. The
/// tunnel's light goes with the square of this number; 0.6 gives about 0.95
/// of classic's (`smooth_keeps_about_classics_light`), with each dot well
/// under half the old disc. At 3840×2160 (9 output pixels a unit) the dots
/// are 5.4 output pixels across at the far end and 10.6 at the camera (the
/// old discs were 10.8 and 21; 2160×3840, upright since review round 5, has
/// 12 pixels a unit: 7.2 and 14.2), at 1920×1080 2.7 to 5.3:
/// about the original pixel's width at the camera and half of it far away.
/// The shader's 1.5-pixel floor (`FLOOR_DIAMETER_PX` in `tunneli.wgsl`),
/// below which a dot keeps its light and not its size, now only acts under
/// about 1280×720.
pub const DOT_DIAMETER_FAR: f64 = 0.6;

/// Smooth's dot diameter at depth `d`, in reference units:
/// `DOT_DIAMETER_FAR · √(z(d) / z(80))`, 0.6 at the far end, 1.16 at d = 6
/// and 1.18 at the camera. The square root is a mild perspective cue: the
/// ellipse's radius grows 3.9 times from the far end to the camera, the dot
/// under 2 times, so it stays about the original pixel's width or under.
pub fn smooth_diameter(d: f64) -> f64 {
    DOT_DIAMETER_FAR * (smooth_z(d) / smooth_z(FAR_DEPTH)).sqrt()
}

/// Smooth's multiplier on a dot's linear light at depth `d`: the area of the
/// camera's dot over this dot's, `z(5) / z(d)`, 1 at the camera and 3.9 at
/// the far end.
///
/// A point this fine is seen by its light (colour × area), not by its colour
/// alone, and the dot shrinks with depth. The gain cancels the shrinking, so
/// that every dot gives the same share (0.91) of the light of the original's
/// pixel of the same grey: the fog and the bands keep the original's ratios,
/// and the size is an added cue. The brightest gained colour is 0.98 (a
/// bright ring at d = 14), so nothing clips.
pub fn smooth_gain(d: f64) -> f64 {
    let ratio = smooth_diameter(CAMERA_DEPTH) / smooth_diameter(d);
    ratio * ratio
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
                gain: 1.0,
            })),
            Style::Smooth => {
                if ring.grey <= 0.0 || ring.alpha <= 0.0 {
                    continue;
                }
                let alpha = ring.alpha as f32;
                let z = smooth_z(ring.depth);
                let size = smooth_diameter(ring.depth) as f32;
                let gain = smooth_gain(ring.depth) as f32;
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
                        gain,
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

    /// The diameter in reference units of the dots of a smooth ring at depth `d`.
    fn smooth_size(d: f64) -> f64 {
        let ring = Ring {
            record: 0,
            depth: d,
            offset: [0.0, 0.0],
            ramp: crate::chain::Ramp::Bright,
            grey: 32.0,
            alpha: 1.0,
        };
        let dots = dots(std::slice::from_ref(&ring), 0.0, Style::Smooth);
        assert_eq!(dots.len(), DOTS);
        assert!(dots.iter().all(|dot| dot.size == dots[0].size));
        f64::from(dots[0].size)
    }

    #[test]
    fn smooth_dots_are_fine_points() {
        // The original's dot is one pixel, 1 × 1.2 units. Smooth's is a point
        // half its width at the far end, 0.6 units across, growing with the
        // square root of the ellipse's radius to 0.74 at d = 40 and 1.18 at
        // the camera (the old discs were 1.2 and 2.31).
        assert!((smooth_size(80.0) - 0.6).abs() < 1e-6);
        assert!((smooth_size(40.0) - 0.7430).abs() < 1e-4);
        assert!((smooth_size(5.0) - 1.1826).abs() < 1e-4);
        let mut nearer = smooth_size(5.0);
        let mut d = 5.25;
        while d < 81.0 {
            let size = smooth_size(d);
            assert!(size < nearer, "d {d}: {size} is not under {nearer}");
            assert!(size > 0.59 && size < 1.2, "d {d}: {size}");
            nearer = size;
            d += 0.25;
        }
    }

    #[test]
    fn smooth_gain_keeps_each_dots_light_on_the_grey_ramp() {
        // Light is colour × area: the gain cancels the area a dot loses with
        // depth, so gain × diameter² is the camera's diameter² at every depth.
        assert_eq!(smooth_gain(5.0), 1.0);
        assert!((smooth_gain(80.0) - 3.8852).abs() < 1e-3);
        let camera = smooth_diameter(5.0).powi(2);
        let mut brightest: f64 = 0.0;
        let mut d = 5.0;
        while d < 81.0 {
            let (size, gain) = (smooth_diameter(d), smooth_gain(d));
            assert!((gain * size * size - camera).abs() < 1e-12, "d {d}");
            assert!(gain >= 1.0, "d {d}: {gain}");
            // The brightest ring there is, gained, stays under white.
            let grey = crate::rings::grey(d, crate::chain::Ramp::Bright, Style::Smooth);
            let c = grey / 63.0;
            let linear = if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            };
            brightest = brightest.max(linear * gain);
            d += 0.01;
        }
        assert!((brightest - 0.979).abs() < 1e-3, "{brightest}");
        // Every dot of the frame carries its ring's size and gain; classic's
        // are plain.
        for ring in rings_at(300.25, Style::Smooth) {
            for dot in dots(std::slice::from_ref(&ring), 300.25, Style::Smooth) {
                assert_eq!(dot.size, smooth_diameter(ring.depth) as f32);
                assert_eq!(dot.gain, smooth_gain(ring.depth) as f32);
            }
        }
        for dot in dots(&rings_at(300.0, Style::Classic), 300.0, Style::Classic) {
            assert_eq!(dot.gain, 1.0);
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
