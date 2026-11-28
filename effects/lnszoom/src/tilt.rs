//! Smooth's tilted floor (review round 4's `lnszoom-tilt` experiment, proposal design A; the
//! owner approved it on 2026-11-26 and it is smooth's rotozoomer since review round 5): the
//! rotozoomer's plane tilted into a floor that recedes to a horizon, fogged to black with depth.
//! Classic keeps the original's flat rotozoom.
//!
//! - The plane turns about the screen row through the frame's centre (the hinge), so that row
//!   keeps the flat scale; below it the floor comes nearer, above it recedes. The original's
//!   angle, zoom, centre path and timing are untouched: the tilt only moves where a screen
//!   position lands on the plane before `rotozoom::smooth_uv`.
//! - The angle follows [`tilt_deg`]: flat until the music's order boundary at k 264, up to 50°
//!   by the next (k 522), 58° over k 1040-1299, back to flat over k 1557-1816. So the flash,
//!   the zoom-in, the zero crossing (k 1860) and the whitening (k 1871 on) are the flat frames.
//! - At the peak angle the horizon is [`horizon_fraction`] of the frame's height from its top:
//!   just inside the top in landscape, about 28 % down a 9:16 frame, which shows a long floor.
//!
//! [`ground`] is the CPU reference of `lnszoom.wgsl`'s `rotozoom_tilt` mapping.

use srr_core::Framing;

use crate::rotozoom::smooth_uv;

/// The reference frame's centre, in units: the hinge's position.
const CENTRE: [f64; 2] = [160.0, 120.0];
/// A row is 1.2 units.
const ROW: f64 = 1.2;

/// The rotozoomer frames (k) of the music's order boundaries during the rotozoomer: the first
/// tick of MUSIC1's orders 54-60 is `ROT_START + k`. Checked against the music in
/// `tests/tilt_cues.rs`.
pub const ORDER_KS: [f64; 7] = [264.0, 522.0, 781.0, 1040.0, 1299.0, 1557.0, 1816.0];

/// The first rise, to [`FIRST_DEG`], over orders 54 (k 264-522).
const RISE: (f64, f64) = (ORDER_KS[0], ORDER_KS[1]);
/// The second rise, by [`SECOND_DEG`] more, over order 57 (k 1040-1299).
const LIFT: (f64, f64) = (ORDER_KS[3], ORDER_KS[4]);
/// Back to flat over order 59 (k 1557-1816).
const FALL: (f64, f64) = (ORDER_KS[5], ORDER_KS[6]);
const FIRST_DEG: f64 = 50.0;
const SECOND_DEG: f64 = 8.0;
/// The steepest angle, which places the horizon.
pub const PEAK_DEG: f64 = FIRST_DEG + SECOND_DEG;

/// The horizon's distance from the frame's top at [`PEAK_DEG`], as a fraction of the frame's
/// height: in landscape and 4:3, and from 9:16 on.
const HORIZON_WIDE: f64 = 0.05;
const HORIZON_TALL: f64 = 0.28;
/// The deepest the mapping goes, in multiples of the hinge's depth: the plane stops receding
/// there, so the coordinates stay bounded near and above the horizon. The fog has made it
/// black long before: `exp(-FOG · (Z_MAX - 1))` is below 1e-8.
pub const Z_MAX: f64 = 64.0;
/// The fog's density: the floor's light is `exp(-FOG · (z - 1))` beyond the hinge's depth.
pub const FOG: f64 = 0.35;

fn smoothstep(a: f64, b: f64, x: f64) -> f64 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The plane's tilt in degrees at rotozoomer frame `k` (continuous): 0 before k 264 and from
/// k 1816 on, eased (smoothstep) over each order it changes in.
pub fn tilt_deg(k: f64) -> f64 {
    let up = FIRST_DEG * smoothstep(RISE.0, RISE.1, k) + SECOND_DEG * smoothstep(LIFT.0, LIFT.1, k);
    up * (1.0 - smoothstep(FALL.0, FALL.1, k))
}

/// How far down the frame the horizon sits at [`PEAK_DEG`]: [`HORIZON_WIDE`] up to 4:3,
/// easing to [`HORIZON_TALL`] at 3:2 portrait and beyond.
pub fn horizon_fraction(frame: &Framing) -> f64 {
    let tall = f64::from(frame.height.max(1)) / f64::from(frame.width.max(1));
    HORIZON_WIDE + (HORIZON_TALL - HORIZON_WIDE) * smoothstep(0.75, 1.5, tall)
}

/// The tilted plane for one frame: what the shader's `u.s.tilt` and `u.s.c.w` carry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tilt {
    /// tan and 1/cos of the angle.
    pub tan: f64,
    pub sec: f64,
    /// The hinge row, in units (y down).
    pub hinge: f64,
    /// The viewer's distance from the hinge row, in units.
    pub depth: f64,
    /// The fog's density.
    pub fog: f64,
}

/// The tilt at rotozoomer frame `k` for `frame`, whose height is `units_per_px · height`
/// units; `None` while the plane is flat, which draws the flat rotozoomer.
pub fn tilt_at(k: f64, frame: &Framing, units_per_px: f64) -> Option<Tilt> {
    let deg = tilt_deg(k);
    if deg <= 0.0 {
        return None;
    }
    let height = units_per_px * f64::from(frame.height);
    let depth = height * (0.5 - horizon_fraction(frame)) * PEAK_DEG.to_radians().tan();
    let phi = deg.to_radians();
    Some(Tilt {
        tan: phi.tan(),
        sec: 1.0 / phi.cos(),
        hinge: CENTRE[1],
        depth,
        fog: FOG,
    })
}

/// Where a screen position lands on the tilted plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    /// The plane position, in units, that `smooth_uv` maps as the flat rotozoomer would.
    pub p: [f64; 2],
    /// The depth relative to the hinge row's (1 on it, less below, more above), clamped to
    /// [`Z_MAX`].
    pub z: f64,
    /// The unclamped depth along the view, in units: 0 on the horizon, negative above it.
    pub w: f64,
}

impl Tilt {
    /// The CPU reference of `rotozoom_tilt`'s mapping for reference position `r` (units).
    pub fn ground(&self, r: [f64; 2]) -> Ground {
        let d = [r[0] - CENTRE[0], r[1] - self.hinge];
        let w = self.depth + d[1] * self.tan;
        let z = self.depth / w.max(self.depth / Z_MAX);
        Ground {
            p: [CENTRE[0] + z * d[0], self.hinge + z * d[1] * self.sec],
            z,
            w,
        }
    }

    /// The horizon's row, in units: above it the screen is black.
    pub fn horizon(&self) -> f64 {
        self.hinge - self.depth / self.tan
    }

    /// The light the floor keeps at `g` (0-1): the fog to black times the horizon's coverage,
    /// a ramp one output pixel (`units_per_px`) tall.
    pub fn light(&self, g: &Ground, units_per_px: f64) -> f64 {
        let cover = (g.w / (self.tan * units_per_px) + 0.5).clamp(0.0, 1.0);
        cover * (-self.fog * (g.z - 1.0).max(0.0)).exp()
    }
}

/// The `rotpic` texel coordinates (unwrapped) that reference position `r` (units) samples on
/// the tilted plane: the CPU reference of the shader.
pub fn tilt_uv(params: [f64; 4], tilt: &Tilt, r: [f64; 2]) -> [f64; 2] {
    let p = tilt.ground(r).p;
    smooth_uv(params, p[0], p[1] / ROW)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    #[test]
    fn the_tilt_is_flat_outside_its_span_and_peaks_where_designed() {
        for k in [
            -10.0, 0.0, 100.0, 263.0, 264.0, 1816.0, 1860.0, 1871.0, 1999.0, 2500.0,
        ] {
            assert_eq!(tilt_deg(k), 0.0, "k {k}");
        }
        assert!(tilt_deg(264.5) > 0.0 && tilt_deg(1815.5) > 0.0);
        assert_eq!(tilt_deg(522.0), 50.0);
        assert_eq!(tilt_deg(800.0), 50.0);
        assert_eq!(tilt_deg(1040.0), 50.0);
        assert_eq!(tilt_deg(1299.0), 58.0);
        assert_eq!(tilt_deg(1557.0), 58.0);
        assert!((tilt_deg(393.0) - 25.0).abs() < 1e-9);
        let peak = (0..20000)
            .map(|i| tilt_deg(f64::from(i) * 0.1))
            .fold(0.0, f64::max);
        assert_eq!(peak, PEAK_DEG);
    }

    #[test]
    fn the_tilt_is_continuous_and_eased() {
        // Continuous: no step larger than the steepest smoothstep allows (1.5 · 58° / 258 a k).
        let h = 0.01;
        let mut k = 200.0;
        while k < 1900.0 {
            let step = (tilt_deg(k + h) - tilt_deg(k)).abs();
            assert!(step <= 1.5 * PEAK_DEG / 258.0 * h + 1e-9, "k {k}: {step}");
            k += 0.37;
        }
        // Eased: the rate is zero at every boundary it starts or stops on.
        for k in [264.0, 522.0, 1040.0, 1299.0, 1557.0, 1816.0] {
            let rate = (tilt_deg(k + h) - tilt_deg(k - h)) / (2.0 * h);
            assert!(rate.abs() < 1e-3, "k {k}: {rate}");
        }
    }

    #[test]
    fn flat_frames_have_no_tilt() {
        let f = frame(320, 180);
        assert_eq!(tilt_at(100.0, &f, 4.0 / 3.0), None);
        assert_eq!(tilt_at(1900.0, &f, 4.0 / 3.0), None);
        assert!(tilt_at(700.0, &f, 4.0 / 3.0).is_some());
    }

    /// The horizon at the peak angle is the designed fraction of the frame from its top.
    #[test]
    fn the_horizon_sits_where_designed() {
        for ((w, h), want) in [
            ((3840, 2160), 0.05),
            ((1600, 1200), 0.05),
            ((2160, 3840), 0.28),
        ] {
            let f = frame(w, h);
            let upp = if w * 240 >= h * 320 {
                240.0 / f64::from(h)
            } else {
                320.0 / f64::from(w)
            };
            let t = tilt_at(1400.0, &f, upp).unwrap();
            let top = 120.0 - upp * f64::from(h) / 2.0;
            let at = (t.horizon() - top) / (upp * f64::from(h));
            assert!((at - want).abs() < 1e-9, "{w}x{h}: {at}");
        }
        let square = horizon_fraction(&frame(900, 900));
        assert!(square > 0.05 && square < 0.28, "{square}");
    }

    #[test]
    fn the_mapping_keeps_the_hinge_and_never_fails() {
        let t = tilt_at(1400.0, &frame(2160, 3840), 320.0 / 2160.0).unwrap();
        // The hinge row is the flat mapping's.
        for x in [-50.0, 0.0, 160.0, 333.3] {
            let g = t.ground([x, 120.0]);
            assert!((g.p[0] - x).abs() < 1e-9 && (g.p[1] - 120.0).abs() < 1e-9);
            assert!((g.z - 1.0).abs() < 1e-12);
        }
        // Nearer below, farther above, black above the horizon; finite everywhere.
        assert!(t.ground([160.0, 300.0]).z < 1.0);
        assert!(t.ground([160.0, 60.0]).z > 1.0);
        let mut y = -400.0;
        while y < 500.0 {
            let g = t.ground([17.0, y]);
            assert!(
                g.p.iter().all(|v| v.is_finite()) && g.z.is_finite(),
                "y {y}"
            );
            assert!(g.z > 0.0 && g.z <= Z_MAX);
            let light = t.light(&g, 0.1);
            assert!((0.0..=1.0).contains(&light));
            if y < t.horizon() - 0.05 {
                assert_eq!(light, 0.0, "y {y}");
            }
            y += 0.731;
        }
    }

    #[test]
    fn the_light_fades_to_black_at_the_horizon() {
        let upp = 240.0 / 2160.0;
        let t = tilt_at(1400.0, &frame(3840, 2160), upp).unwrap();
        let light = |y: f64| t.light(&t.ground([160.0, y]), upp);
        assert_eq!(light(120.0), 1.0);
        assert_eq!(light(200.0), 1.0);
        let mut last = 1.0;
        let mut y = 120.0;
        while y > t.horizon() {
            let l = light(y);
            assert!(l <= last + 1e-12, "y {y}");
            last = l;
            y -= 0.25;
        }
        assert!(light(t.horizon() + upp) < 1e-6);
    }
}
