//! The rotozoomer (spec §4.5): classic's integer walk over `pathdata2`,
//! extended to any sample, and the camera simulation smooth reads.
//!
//! Adapted from the port's `bins/secondreality/src/parts/lnszoom.rs`
//! (`displacements`, `rotate`; `ASM.ASM:274-417`) and `MAIN.C:216-247`'s
//! `SAVEPATH` simulation.

use std::sync::OnceLock;

use crate::data::data;

/// `MAIN.C:211`: the rotozoomer's recorded frames.
const FRAMES: usize = 2000;
/// The simulation's states: every recorded frame and one more to
/// interpolate to.
const SIM_STATES: usize = FRAMES + 1;
/// `ASM.ASM`'s `;aspect ratio`: the row advance is `307/256` of the step.
const ASPECT: i64 = 307;

/// Frame `k`'s walk after the axis test: `(xpos, ypos, xadd, yadd)` in
/// 16.16 texels and whether it samples `rotpic90`.
fn walk(k: u32) -> ([i64; 4], bool) {
    let [x, y, xa, ya] = data().path2[(k as usize).min(FRAMES - 1)].map(i64::from);
    let (mut xpos, mut ypos, mut xadd, mut yadd) = (x << 16, y << 16, xa << 6, ya << 6);
    // `@@s1`–`@@s3`: the direction test and the axis swap.
    let rotated = xadd.abs() > yadd.abs();
    if rotated {
        (xadd, yadd) = (-yadd, xadd);
        (xpos, ypos) = (-ypos, xpos);
    }
    ([xpos, ypos, xadd, yadd], rotated)
}

/// The in-row displacement of sample `n`: the closed form of
/// `ASM.ASM:335-358`'s carry-chained accumulator.
fn displacement(xadd: i64, yadd: i64, n: i64) -> u16 {
    let hi = (((n + 1) * -xadd) >> 16) & 255;
    let lo = (((n + 1) * yadd) >> 16) & 255;
    (hi << 8 | lo) as u16
}

/// Row `r`'s start: the aspect-scaled row step after the table.
fn row_base(walk: [i64; 4], r: i64) -> u16 {
    let [xpos, ypos, xadd, yadd] = walk;
    let (xrow, yrow) = ((ASPECT * xadd) >> 8, (ASPECT * yadd) >> 8);
    let v = ((ypos + (r + 1) * yrow) >> 16) & 255;
    let u = ((xpos + (r + 1) * xrow) >> 16) & 255;
    (v << 8 | u) as u16
}

/// Classic's texel address `v·256 + u` for sample `(n, r)` at frame `k`,
/// with the 16-bit add's carry seam, and whether it is into `rotpic90`.
#[cfg(test)]
fn walk_texel(k: u32, n: i64, r: i64) -> (u16, bool) {
    let (w, rotated) = walk(k);
    let d = displacement(w[2], w[3], n);
    (row_base(w, r).wrapping_add(d), rotated)
}

/// Frame `k`'s walk, set up once (the axis test and the texture), for
/// reading many samples.
#[derive(Clone, Copy)]
pub struct Walk {
    walk: [i64; 4],
    tex: &'static [u8],
}

impl Walk {
    /// Frame `k` (0–1999; later frames hold 1999).
    pub fn new(k: u32) -> Walk {
        let (walk, rotated) = self::walk(k);
        let d = data();
        let tex = if rotated { &d.rotpic90 } else { &d.rotpic };
        Walk { walk, tex }
    }

    /// Row `r`'s start address.
    pub fn row(&self, r: i64) -> u16 {
        row_base(self.walk, r)
    }

    /// Sample `n` of the row starting at `row` ([`Walk::row`]).
    pub fn at(&self, row: u16, n: i64) -> u8 {
        let d = displacement(self.walk[2], self.walk[3], n);
        self.tex[usize::from(row.wrapping_add(d))]
    }
}

/// Classic's sample `(n, r)` at frame `k` (0–1999; later frames hold 1999),
/// for any integers: inside 0–159 × 0–99 the port's `rotate`. Pixel
/// `(X, Y)` shows sample `(X div 2, Y div 2)`.
pub fn walk_index(k: u32, n: i64, r: i64) -> u8 {
    let w = Walk::new(k);
    w.at(w.row(r), n)
}

/// The camera's state at a frame, before that frame's record.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub d1: f64,
    pub d2: f64,
    pub scale: f64,
}

/// The record `MAIN.C:216-224` writes from a state: `(x, y, xa, ya)`.
fn record(c: &Camera) -> [i32; 4] {
    // C's `int = double` truncates; `x -= xa/16` is C division.
    let mut x = (70.0 * c.d1.sin() - 30.0) as i32;
    let mut y = (70.0 * c.d1.cos() + 60.0) as i32;
    let xa = (-1024.0 * c.d2.sin() * c.scale) as i32;
    let ya = (1024.0 * c.d2.cos() * c.scale) as i32;
    x -= xa / 16;
    y -= ya / 16;
    [x, y, xa, ya]
}

/// `MAIN.C:205-252` replayed once: the state before each frame's record.
fn sim_table() -> &'static [Camera; SIM_STATES] {
    static TABLE: OnceLock<[Camera; SIM_STATES]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [Camera {
            d1: 0.0,
            d2: 0.0,
            scale: 0.0,
        }; SIM_STATES];
        let (mut d1, mut d2, mut d3) = (0.0f64, 0.000_076_543_21f64, 0.0f64);
        let (mut scale, mut scalea) = (2.0f64, -0.01f64);
        for (frame, entry) in table.iter_mut().enumerate() {
            *entry = Camera { d1, d2, scale };
            d1 -= 0.005;
            d2 += d3;
            scale += scalea;
            if frame > 25 && d3 < 0.02 {
                d3 += 0.000_05;
            }
            if frame < 270 {
                if scale < 0.9 && scalea < 1.0 {
                    scalea += 0.0001;
                }
            } else if frame < 400 {
                if scalea > 0.001 {
                    scalea -= 0.0001;
                }
            } else if frame > 1600 {
                if scalea > -0.1 {
                    scalea -= 0.001;
                }
            } else if frame > 1100 {
                let a = (frame as i32 - 900).min(100);
                if scalea < 256.0 {
                    scalea += 0.000_001 * f64::from(a);
                }
            }
        }
        table
    })
}

/// Frame `k`'s state (0–2000) before its record.
pub fn sim(k: u32) -> Camera {
    sim_table()[(k as usize).min(SIM_STATES - 1)]
}

/// Frame `k`'s truncated record: `pathdata2[k]` for k in 0–1999.
pub fn sim_record(k: u32) -> [i32; 4] {
    record(&sim(k))
}

/// Smooth's `(Xp, Yp, XA, YA)` at continuous frame `k`: the state
/// interpolated linearly between ⌊k⌋ and ⌊k⌋ + 1 (clamped to 0–2000), then
/// the record's expressions without the truncations.
pub fn smooth_params(k: f64) -> [f64; 4] {
    let k = k.clamp(0.0, (SIM_STATES - 1) as f64);
    let i = (k.floor() as u32).min(SIM_STATES as u32 - 2);
    let t = k - f64::from(i);
    let (a, b) = (sim(i), sim(i + 1));
    let lerp = |a: f64, b: f64| a + (b - a) * t;
    let (d1, d2, scale) = (lerp(a.d1, b.d1), lerp(a.d2, b.d2), lerp(a.scale, b.scale));
    let xa = -1024.0 * d2.sin() * scale;
    let ya = 1024.0 * d2.cos() * scale;
    [
        70.0 * d1.sin() - 30.0 - xa / 16.0,
        70.0 * d1.cos() + 60.0 - ya / 16.0,
        xa,
        ya,
    ]
}

/// The `rotpic` texel coordinates `(U, V)` (column, row; unwrapped) that the
/// reference position `(px, py)`, in pixels and rows of the original frame,
/// samples: the CPU reference of the shader's mapping.
pub fn smooth_uv(params: [f64; 4], px: f64, py: f64) -> [f64; 2] {
    let [xp, yp, xa, ya] = params;
    let (row, col) = ((py + 1.0) / 2.0, (px + 1.0) / 2.0);
    let aspect = ASPECT as f64 / 256.0;
    [
        xp + row * xa * aspect / 1024.0 + col * ya / 1024.0,
        yp + row * ya * aspect / 1024.0 - col * xa / 1024.0,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_simulation_is_lens_exp() {
        let path2 = &data().path2;
        for (k, want) in path2.iter().enumerate() {
            assert_eq!(sim_record(k as u32), want.map(i32::from), "frame {k}");
        }
        assert!((sim(200).scale - 0.4095).abs() < 1e-4, "{}", sim(200).scale);
        assert!(
            (sim(1700).scale - 14.7246).abs() < 1e-4,
            "{}",
            sim(1700).scale
        );
        let smallest = (0..2000u32)
            .min_by(|&a, &b| sim(a).scale.abs().total_cmp(&sim(b).scale.abs()))
            .unwrap();
        assert_eq!(smallest, 1860);
    }

    /// The port's `displacements`, transcribed.
    fn accumulator(xadd: i32, yadd: i32) -> [u16; 160] {
        let mut disp = [0u16; 160];
        let (mut yv, mut al) = (0u16, 0u8);
        let (mut xv, mut ah) = (0u16, 0u8);
        let ylo = yadd as u16;
        let yhi = (yadd as u32 >> 16) as u8;
        let nx = xadd.wrapping_neg();
        let xlo = nx as u16;
        let xhi = (nx as u32 >> 16) as u8;
        for entry in disp.iter_mut() {
            let (ny, cy) = yv.overflowing_add(ylo);
            yv = ny;
            al = al.wrapping_add(yhi).wrapping_add(u8::from(cy));
            let (nxv, cx) = xv.overflowing_add(xlo);
            xv = nxv;
            ah = ah.wrapping_add(xhi).wrapping_add(u8::from(cx));
            *entry = u16::from(ah) << 8 | u16::from(al);
        }
        disp
    }

    #[test]
    fn the_closed_form_walk_is_the_ports() {
        for k in [0u32, 304, 552, 1252, 1904] {
            let (w, _) = walk(k);
            let want = accumulator(w[2] as i32, w[3] as i32);
            let got: Vec<u16> = (0..160).map(|n| displacement(w[2], w[3], n)).collect();
            assert_eq!(got, want, "frame {k}");
        }
    }

    /// The 256-torus distance between a coordinate and a texel.
    fn torus(a: f64, texel: u8) -> f64 {
        let d = (a - f64::from(texel)).rem_euclid(256.0);
        d.min(256.0 - d)
    }

    #[test]
    fn smooth_follows_classic_within_three_texels() {
        for k in [552u32, 1252] {
            let params = smooth_params(f64::from(k));
            let mut worst = [0.0f64; 3];
            for r in 0..100i64 {
                for n in 0..160i64 {
                    let (at, rotated) = walk_texel(k, n, r);
                    let (x, y) = ((at & 255) as u8, (at >> 8) as u8);
                    // `rotpic90` (x', y') is `rotpic` (y', 255 - x').
                    let (u, v) = if rotated { (y, 255 - x) } else { (x, y) };
                    let [uu, vv] = smooth_uv(params, (2 * n + 1) as f64, (2 * r + 1) as f64);
                    let (du, dv) = (torus(uu, u), torus(vv, v));
                    worst = [
                        worst[0].max(du),
                        worst[1].max(dv),
                        worst[2].max(du.hypot(dv)),
                    ];
                }
            }
            assert!(worst[0] <= 3.0 && worst[1] <= 3.0, "frame {k}: {worst:?}");
        }
    }

    #[test]
    fn smooth_rotozoom_is_continuous() {
        let centre = |k: f64| smooth_uv(smooth_params(k), 160.0, 100.0);
        let step = |p: f64, q: f64| {
            let d = (q - p).rem_euclid(256.0);
            d.min(256.0 - d)
        };
        // The interpolated scale's one sign flip, just before frame 1860.
        let flips: Vec<u32> = (0..2000)
            .filter(|&k| sim(k).scale.signum() != sim(k + 1).scale.signum())
            .collect();
        assert_eq!(flips, [1859]);
        let (a, b) = (sim(1859).scale, sim(1860).scale);
        let crossing = 1859.0 + a / (a - b);
        let (mut k, mut worst) = (0.0f64, 0.0f64);
        while k <= 1998.0 {
            let (p, q) = (centre(k), centre(k + 0.01));
            let moved = step(p[0], q[0]).hypot(step(p[1], q[1]));
            if (k - crossing).abs() >= 0.05 {
                worst = worst.max(moved);
            }
            k += 3.7;
        }
        assert!(worst < 0.5, "moved {worst}");
    }
}
