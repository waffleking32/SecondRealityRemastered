//! Smooth's world, in continuous form (spec §4.5, §4.6): a rigid camera
//! over a fixed Euclidean height field, the march's pinhole and drop, the
//! colour formula and the patch list. The column basis is the port's
//! `Coman::render` directions (`SecondRealityRust/bins/secondreality/src/parts/coman.rs`).

use std::f64::consts::TAU;

use srr_core::Framing;

use crate::tables::{Waves, zwave_f};

/// The angle between the two tables' axes: W2 is walked at `r + 177`.
pub const PHI: f64 = TAU * 177.0 / 1024.0;
/// The forward length of one march step, in bytes of table.
pub const STEP_BYTES: f64 = 160.0;
/// One height unit, in bytes: the scale under which the pinhole's focal
/// length is the same both ways.
pub const Z_PER_H: f64 = 15.36;
/// The focal length in reference units (both ways).
pub const FOCAL: f64 = 320.0;
/// The principal point's x in reference units.
pub const PRINCIPAL_X: f64 = 161.0;
/// The principal point's row (not the visible horizon: the drop bends the
/// ground up).
pub const HORIZON_ROW: f64 = 79.5;
/// The far fade starts at this forward depth in steps...
pub const J_FADE: f64 = 168.0;
/// ...and the ground ends here.
pub const J_MAX: f64 = 192.0;
/// The march's ground is `W1 + W2 + zwave − 240`.
pub const GROUND_OFFSET: f64 = 240.0;
/// Smooth's heights: each table averaged over this many words, which smooths
/// the raw tables' word-to-word roughness away.
pub const AVERAGE_WORDS: usize = 256;
/// The mesh's square, in bytes.
pub const CELL_BYTES: f64 = 48.0;
/// A patch is this many squares a side (1,536 bytes).
pub const PATCH_QUADS: u32 = 32;
/// The most patches [`patches_into`] lists.
pub const MAX_PATCHES: usize = 2048;

/// A patch's side in bytes.
const PATCH_BYTES: f64 = PATCH_QUADS as f64 * CELL_BYTES;
/// A table's words; its byte period is twice this.
const WORDS: usize = 32_768;
/// The reference frame both styles fit inside the output: 320 × 240 units, a
/// row of the 200-line screen 1.2 units tall, centred on (160, row 100).
pub(crate) const REF_W: f64 = 320.0;
pub(crate) const REF_H: f64 = 240.0;
pub(crate) const ROW_UNITS: f64 = 1.2;
pub(crate) const CENTRE_X: f64 = 160.0;
pub(crate) const CENTRE_ROW: f64 = 100.0;
/// The drop's slope halves past this depth (the march's double steps).
const BAIL_HALVE: f64 = 64.0;
/// The colour formula: `v = h + zwave − 240 + 140 − j/8`.
const COLOUR_OFFSET: f64 = 140.0;
/// The palette's last entry smooth reaches: it clamps where classic's index
/// wraps to the dark entries.
const MAX_INDEX: f64 = 127.0;
/// The picture's top row at `sr = 0` (`docopy`'s copy destination row 70),
/// and the rows `sr` spans to the bottom: `sr = 130` puts it at the bottom
/// edge.
pub(crate) const TOP_ROW: i32 = 70;
pub(crate) const SINK_ROWS: i32 = 130;

/// World (X, Y) to table (P, Q): `P = X`, `Q = −sin φ·X + cos φ·Y`.
pub fn to_pq(xy: [f64; 2]) -> [f64; 2] {
    [xy[0], -PHI.sin() * xy[0] + PHI.cos() * xy[1]]
}

/// Table (P, Q) to world (X, Y).
pub fn from_pq(pq: [f64; 2]) -> [f64; 2] {
    [pq[0], (pq[1] + PHI.sin() * pq[0]) / PHI.cos()]
}

/// Each table circularly averaged over the 256 words `i − 128 ..= i + 127`.
pub fn averaged(waves: &Waves) -> [Vec<f32>; 2] {
    let half = AVERAGE_WORDS / 2;
    let one = |w: &[i16]| -> Vec<f32> {
        assert_eq!(w.len(), WORDS);
        let at = |i: usize| i64::from(w[i % WORDS]);
        let mut sum: i64 = (0..AVERAGE_WORDS).map(|o| at(WORDS - half + o)).sum();
        let mut out = Vec::with_capacity(WORDS);
        for i in 0..WORDS {
            // The sum of i − 128 ..= i + 127; exact in f32 (|sum| < 2^24).
            out.push(sum as f32 / AVERAGE_WORDS as f32);
            sum += at(i + half) - at(i + WORDS - half);
        }
        out
    };
    [one(&waves.w1), one(&waves.w2)]
}

/// The slope under smooth's light: for each of [`averaged`]'s tables, at
/// each word, the table's mean slope per word over the 256 words around it,
/// `(t[i + 128] − t[i − 128]) / 256`, circular.
///
/// Not the difference of neighbouring words: an averaged table moves in steps
/// of 1/256, and its neighbouring differences are the difference of two raw
/// words 256 apart, as rough as the raw table, jumping by up to 8/256 from
/// one word to the next in W1 (2/256 in W2), 5% of the light, which shows as
/// bands. The mean over the averaging window moves by at most 15/65,536 a
/// word, and [`sample`] interpolates it between words, so the light is
/// continuous. The waves lose under 2% of their slope (W1's shortest is
/// 2,341 words long).
pub fn slopes(tables: &[Vec<f32>; 2]) -> [Vec<f32>; 2] {
    let half = AVERAGE_WORDS / 2;
    let one = |t: &[f32]| -> Vec<f32> {
        assert_eq!(t.len(), WORDS);
        // Multiples of 1/256 less than 2^7: the difference and the division
        // are exact in f32.
        (0..WORDS)
            .map(|i| (t[(i + half) % WORDS] - t[(i + WORDS - half) % WORDS]) / AVERAGE_WORDS as f32)
            .collect()
    };
    [one(&tables[0]), one(&tables[1])]
}

/// A table at word `u`, linear between words, wrapping at 32,768.
fn sample(table: &[f32], u: f64) -> f64 {
    let u = u.rem_euclid(WORDS as f64);
    let i = (u.floor() as usize).min(WORDS - 1);
    let f = u - i as f64;
    let a = f64::from(table[i]);
    let b = f64::from(table[(i + 1) % WORDS]);
    a + f * (b - a)
}

/// `h = W1s(P/2) + W2s(Q/2)` at table point `pq`.
pub fn height(tables: &[Vec<f32>; 2], pq: [f64; 2]) -> f64 {
    sample(&tables[0], pq[0] / 2.0) + sample(&tables[1], pq[1] / 2.0)
}

/// The light's `∇h` per byte in world X and Y at table point `pq`, from
/// [`slopes`]' tables: `W1'·(1, 0) + W2'·(−sin φ, cos φ)`, the slopes per
/// byte.
pub fn gradient(slopes: &[Vec<f32>; 2], pq: [f64; 2]) -> [f64; 2] {
    let d1 = sample(&slopes[0], pq[0] / 2.0) / 2.0;
    let d2 = sample(&slopes[1], pq[1] / 2.0) / 2.0;
    [d1 - PHI.sin() * d2, PHI.cos() * d2]
}

/// A view: the eye in world bytes (one step ahead of the cursor), the
/// heading ψ in radians and the rise's shift in rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: [f64; 2],
    pub psi: f64,
    pub shift: f64,
}

impl Camera {
    /// `(cos ψ, −sin ψ)`.
    pub fn right(&self) -> [f64; 2] {
        [self.psi.cos(), -self.psi.sin()]
    }

    /// `(sin ψ, cos ψ)`.
    pub fn forward(&self) -> [f64; 2] {
        [self.psi.sin(), self.psi.cos()]
    }
}

/// The march's drop `d(n)` at forward depth `n` steps (spec §4.2): one
/// height unit a label, and past 64 a label is two steps.
pub fn drop(n: f64) -> f64 {
    if n <= BAIL_HALVE {
        n
    } else {
        BAIL_HALVE + (n - BAIL_HALVE) / 2.0
    }
}

/// The ground's eye-relative height in bytes for table height `h` at depth
/// `j` steps: `15.36·(h − 240 + zwave(j) + d(j))`.
pub fn ground_z(h: f64, j: f64) -> f64 {
    Z_PER_H * (h - GROUND_OFFSET + zwave_f(j) + drop(j))
}

/// The pinhole: an eye-relative point at lateral `l`, forward `f` and
/// height `z` (bytes) lands at `(x_ref, row)`: `161 + 320·l/f` and
/// `79.5 + shift − (320/1.2)·z/f`.
pub fn project(cam: &Camera, l: f64, f: f64, z: f64) -> (f64, f64) {
    (
        PRINCIPAL_X + FOCAL * l / f,
        HORIZON_ROW + cam.shift - FOCAL / ROW_UNITS * z / f,
    )
}

/// Smooth's palette index: `min((h + zwave(j) − 100 − j/8 + 256)/2, 127)`,
/// clamped where classic's wraps to the dark entries.
pub fn colour_index(h: f64, j: f64) -> f64 {
    let v = h + zwave_f(j) - GROUND_OFFSET + COLOUR_OFFSET - j / 8.0;
    ((v + 256.0) / 2.0).min(MAX_INDEX)
}

/// The output's bottom edge in 200-line rows under `fit_inside(320, 240)`
/// (200 in 4:3 and 16:9, 337.04 at 9:16).
pub fn bottom_row(frame: &Framing) -> f64 {
    let (_, h) = frame.fit_inside(REF_W, REF_H);
    CENTRE_ROW + h / 2.0 / ROW_UNITS
}

/// The rise's shift in rows, anchored to the output's bottom edge `B` so the
/// terrain rises from and sinks below the bottom in every shape:
/// `sr·(B − 70)/130`.
pub fn shift(sr: f64, frame: &Framing) -> f64 {
    sr * (bottom_row(frame) - f64::from(TOP_ROW)) / f64::from(SINK_ROWS)
}

/// Whether triangle `tri` and the box `lo..hi` overlap (separating axes).
fn overlaps(tri: &[[f64; 2]; 3], lo: [f64; 2], hi: [f64; 2]) -> bool {
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    let span = |pts: &[[f64; 2]], n: [f64; 2]| {
        pts.iter()
            .map(|p| p[0] * n[0] + p[1] * n[1])
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), d| {
                (a.min(d), b.max(d))
            })
    };
    let edge = |i: usize| {
        let (a, b) = (tri[i], tri[(i + 1) % 3]);
        [a[1] - b[1], b[0] - a[0]]
    };
    let axes = [[1.0, 0.0], [0.0, 1.0], edge(0), edge(1), edge(2)];
    axes.iter().all(|&n| {
        let (t0, t1) = span(tri, n);
        let (b0, b1) = span(&corners, n);
        t0 <= b1 && b0 <= t1
    })
}

/// The eye-relative origins of the 1,536-byte patches (origins multiples
/// of 1,536 in world X and Y) that lie within one patch of the view wedge:
/// the output's full width, out to `J_MAX` steps, into `out` (cleared first,
/// so a frame loop reuses its list). At most [`MAX_PATCHES`]: beyond that
/// (aspects past about 9:1) the nearest are kept and the truncation is logged
/// once.
pub fn patches_into(cam: &Camera, frame: &Framing, out: &mut Vec<[f32; 2]>) {
    candidates_into(cam, frame, out);
    if out.len() > MAX_PATCHES {
        static LOG: std::sync::Once = std::sync::Once::new();
        let n = out.len();
        LOG.call_once(|| {
            eprintln!(
                "sinfld: {n} terrain patches at {}x{}, keeping the nearest {MAX_PATCHES}",
                frame.width, frame.height
            )
        });
        out.sort_unstable_by(|&a, &b| distance2(a).total_cmp(&distance2(b)));
        out.truncate(MAX_PATCHES);
    }
}

/// The squared distance from the eye to the centre of the patch at
/// eye-relative origin `o`.
fn distance2(o: [f32; 2]) -> f64 {
    let half = PATCH_BYTES / 2.0;
    let (x, y) = (f64::from(o[0]) + half, f64::from(o[1]) + half);
    x * x + y * y
}

/// Every patch within one patch of the wedge, untruncated.
fn candidates_into(cam: &Camera, frame: &Framing, out: &mut Vec<[f32; 2]>) {
    out.clear();
    let (w, _) = frame.fit_inside(REF_W, REF_H);
    let far = J_MAX * STEP_BYTES;
    let (rt, fw) = (cam.right(), cam.forward());
    let corner = |x_ref: f64| {
        let s = (x_ref - PRINCIPAL_X) / FOCAL;
        [
            cam.eye[0] + far * (fw[0] + s * rt[0]),
            cam.eye[1] + far * (fw[1] + s * rt[1]),
        ]
    };
    let tri = [
        cam.eye,
        corner(CENTRE_X - w / 2.0),
        corner(CENTRE_X + w / 2.0),
    ];
    let cell = |axis: usize, f: fn(f64, f64) -> f64| {
        let v = tri.iter().map(|p| p[axis]).fold(tri[0][axis], f);
        (v / PATCH_BYTES).floor() as i64
    };
    for iy in cell(1, f64::min) - 1..=cell(1, f64::max) + 1 {
        for ix in cell(0, f64::min) - 1..=cell(0, f64::max) + 1 {
            let o = [ix as f64 * PATCH_BYTES, iy as f64 * PATCH_BYTES];
            // The patch grown by one patch each way: the margin.
            let lo = [o[0] - PATCH_BYTES, o[1] - PATCH_BYTES];
            let hi = [o[0] + 2.0 * PATCH_BYTES, o[1] + 2.0 * PATCH_BYTES];
            if overlaps(&tri, lo, hi) {
                out.push([(o[0] - cam.eye[0]) as f32, (o[1] - cam.eye[1]) as f32]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::march::dirs;
    use crate::tables::{Waves, zwave_f};
    use crate::timeline::Timeline;
    use srr_core::Framing;

    fn patches(cam: &Camera, frame: &Framing) -> Vec<[f32; 2]> {
        let mut out = Vec::new();
        patches_into(cam, frame, &mut out);
        out
    }

    #[test]
    fn the_world_basis_reproduces_the_columns() {
        let mut worst: f64 = 0.0;
        for r in 0..=165 {
            let cam = Camera {
                eye: [0.0, 0.0],
                psi: std::f64::consts::TAU * f64::from(r) / 1024.0,
                shift: 0.0,
            };
            let (rt, fw) = (cam.right(), cam.forward());
            for x in -107..=106 {
                let x_f = f64::from(x);
                let step = [
                    x_f * rt[0] + STEP_BYTES * fw[0],
                    x_f * rt[1] + STEP_BYTES * fw[1],
                ];
                let pq = to_pq(step);
                let (xa, ya) = dirs(r, x);
                let d = (pq[0] - f64::from(xa))
                    .abs()
                    .max((pq[1] - f64::from(ya)).abs());
                worst = worst.max(d);
                assert!(d <= 2.0, "r {r} x {x}: {pq:?} against ({xa}, {ya})");
            }
        }
        assert!(worst > 1.5, "worst {worst}");
    }

    #[test]
    fn to_pq_and_from_pq_invert() {
        for v in [[294_000.0, -18_644.0], [-5.0, 7.0]] {
            for back in [from_pq(to_pq(v)), to_pq(from_pq(v))] {
                assert!(
                    (back[0] - v[0]).abs() < 1e-9 && (back[1] - v[1]).abs() < 1e-9,
                    "{v:?} -> {back:?}"
                );
            }
        }
        // P = X; Q = −sin φ·X + cos φ·Y.
        let pq = to_pq([1.0, 0.0]);
        assert!((pq[0] - 1.0).abs() < 1e-12 && (pq[1] + PHI.sin()).abs() < 1e-12);
    }

    #[test]
    fn the_projection_is_the_marchs() {
        assert_eq!(drop(64.0), 64.0);
        assert_eq!(drop(100.0), 82.0);
        assert_eq!(drop(192.0), 128.0);
        assert_eq!(drop(10.0), 10.0);
        let cam = Camera {
            eye: [0.0, 0.0],
            psi: 0.0,
            shift: 0.0,
        };
        // Flat bx = −200 at label 100, zwave left out.
        let z = Z_PER_H * (-200.0 + drop(100.0));
        let (x, row) = project(&cam, 4000.0, 16_000.0, z);
        assert!((x - 241.0).abs() < 1e-9, "x {x}");
        assert!((row - 109.708).abs() < 1e-9, "row {row}");
        for f in [1.0, 160.0, 30_720.0] {
            assert_eq!(project(&cam, 0.0, f, 0.0), (161.0, 79.5));
        }
        let lifted = Camera { shift: 12.5, ..cam };
        assert_eq!(project(&lifted, 0.0, 160.0, 0.0), (161.0, 92.0));
        // ground_z adds zwave and the drop to h − 240.
        let want = Z_PER_H * (30.0 - 240.0 + zwave_f(100.0) + 82.0);
        assert!((ground_z(30.0, 100.0) - want).abs() < 1e-9);
    }

    #[test]
    fn the_tables_are_averaged() {
        let s = averaged(&Waves::load());
        assert_eq!(s[0].len(), 32_768);
        assert_eq!(s[1].len(), 32_768);
        assert_eq!(f64::from(s[0][0]), 1.070_312_5);
        assert_eq!(f64::from(s[0][1000]), 2.441_406_25);
        assert_eq!(f64::from(s[1][0]), 0.664_062_5);
        assert_eq!(f64::from(s[1][1000]), 2.382_812_5);
        assert_eq!(f64::from(s[0][32_767]), 1.078_125);
        // h = W1s(P/2) + W2s(Q/2), linear between words, wrapping.
        let h = |p: f64, q: f64| height(&s, [p, q]);
        let want = f64::from(s[0][1000]) + f64::from(s[1][0]);
        assert!((h(2000.0, 0.0) - want).abs() < 1e-9);
        let mid = 0.5 * f64::from(s[0][1000] + s[0][1001]) + f64::from(s[1][0]);
        assert!((h(2001.0, 0.0) - mid).abs() < 1e-6);
        assert!((h(2000.0 + 65_536.0, -65_536.0) - want).abs() < 1e-9);
        let wrap = 0.5 * f64::from(s[0][32_767] + s[0][0]) + f64::from(s[1][0]);
        assert!((h(65_535.0, 0.0) - wrap).abs() < 1e-6);
    }

    #[test]
    fn the_lights_slope_is_continuous() {
        let s = averaged(&Waves::load());
        let d = slopes(&s);
        // The mean slope per word over the 256 words around a word, wrapping.
        for (t, i, want) in [
            (0, 1000, (s[0][1128] - s[0][872]) / 256.0),
            (1, 1000, (s[1][1128] - s[1][872]) / 256.0),
            (0, 5, (s[0][133] - s[0][32_645]) / 256.0),
            (1, 32_700, (s[1][60] - s[1][32_572]) / 256.0),
        ] {
            assert_eq!(d[t][i], want, "table {t} word {i}");
        }
        assert_eq!(f64::from(d[0][1000]), 219.0 / 65_536.0);
        assert_eq!(f64::from(d[1][1000]), 416.0 / 65_536.0);
        // From one word to the next, in 1/65,536: the plain difference of
        // neighbouring words, which the light used, jumps by up to 2,048 in
        // W1 and 512 in W2; this slope moves by at most 15 and 12.
        let jump = |v: &dyn Fn(usize) -> f32| {
            (0..32_768)
                .map(|i| ((v((i + 1) % 32_768) - v(i)) * 65_536.0).abs() as i32)
                .max()
                .unwrap()
        };
        let plain = |t: usize| jump(&|i| s[t][(i + 1) % 32_768] - s[t][i]);
        assert_eq!([plain(0), plain(1)], [2048, 512]);
        assert_eq!([jump(&|i| d[0][i]), jump(&|i| d[1][i])], [15, 12]);
        // The gradient per byte in X and Y is the height's central
        // difference over the same window, 256 bytes each way along each
        // table's axis: exact between words too.
        for xy in [[1234.5, -987.25], [40_000.3, 7_777.7], [65_535.0, 3.0]] {
            let [p, q] = to_pq(xy);
            let g = gradient(&d, [p, q]);
            let span = AVERAGE_WORDS as f64;
            let d1 = (height(&s, [p + span, q]) - height(&s, [p - span, q])) / (2.0 * span);
            let d2 = (height(&s, [p, q + span]) - height(&s, [p, q - span])) / (2.0 * span);
            let want = [d1 - PHI.sin() * d2, PHI.cos() * d2];
            assert!(
                (g[0] - want[0]).abs() < 1e-9 && (g[1] - want[1]).abs() < 1e-9,
                "{g:?} not {want:?}"
            );
        }
        // The waves keep their slope: the steepest is 0.84 (W1, whose
        // plain difference is mostly its roughness) and 0.96 (W2) of the
        // plain difference's steepest.
        for (t, kept) in [(0, 0.83), (1, 0.95)] {
            let plain = (0..32_768).map(|i| (s[t][(i + 1) % 32_768] - s[t][i]).abs());
            let mean = d[t].iter().map(|v| v.abs());
            let (plain, mean) = (plain.fold(0.0, f32::max), mean.fold(0.0, f32::max));
            assert!(
                mean <= plain && mean > kept * plain,
                "table {t}: {mean} of {plain}"
            );
        }
    }

    #[test]
    fn the_colour_index_clamps_where_classic_wraps() {
        assert_eq!(colour_index(0.0, 0.0), 78.0);
        // Classic's `dl` here is 0: v = 0 wraps.
        assert_eq!(colour_index(100.0, 0.0), 127.0);
        let want = (-50.0 + zwave_f(40.0) - 100.0 - 5.0 + 256.0) / 2.0;
        assert!((colour_index(-50.0, 40.0) - want).abs() < 1e-12);
    }

    #[test]
    fn every_shot_lists_at_most_512_patches() {
        let timeline = Timeline::new();
        for (width, height) in [(320, 180), (180, 320), (3840, 2160), (2160, 3840)] {
            let frame = Framing::new(width, height);
            let mut most = 0;
            for k in 0..timeline.shots().len() {
                let state = crate::timeline::SinfldState {
                    picture: Some(k as f64),
                    sr: 0.0,
                };
                let cam = timeline.camera(&state, &frame);
                most = most.max(patches(&cam, &frame).len());
            }
            assert!(most <= 512, "{width}x{height}: {most} patches");
        }
    }

    #[test]
    fn extreme_aspects_keep_the_nearest_patches() {
        let cam = Camera {
            eye: [1234.0, -5678.0],
            psi: 0.3,
            shift: 0.0,
        };
        for (width, height) in [(10_000, 100), (100, 10_000), (4000, 300)] {
            let frame = Framing::new(width, height);
            let mut all = Vec::new();
            candidates_into(&cam, &frame, &mut all);
            let kept = patches(&cam, &frame);
            assert!(kept.len() <= MAX_PATCHES, "{width}x{height}");
            assert_eq!(kept.len(), all.len().min(MAX_PATCHES), "{width}x{height}");
            if all.len() > MAX_PATCHES {
                let far = kept.iter().map(|&o| distance2(o)).fold(0.0, f64::max);
                let dropped = all.len() - kept.len();
                let nearer_dropped = all
                    .iter()
                    .filter(|&&o| distance2(o) < far && !kept.contains(&o))
                    .count();
                assert_eq!(nearer_dropped, 0, "{width}x{height}: {dropped} dropped");
            }
        }
    }

    /// Whether the eye-relative point `d` lies in one of `list`'s patches.
    fn covered(list: &[[f32; 2]], d: [f64; 2]) -> bool {
        let size = f64::from(PATCH_QUADS) * CELL_BYTES;
        list.iter().any(|o| {
            let o = [f64::from(o[0]), f64::from(o[1])];
            (o[0]..o[0] + size).contains(&d[0]) && (o[1]..o[1] + size).contains(&d[1])
        })
    }

    #[test]
    fn patches_cover_the_wedge() {
        let timeline = Timeline::new();
        let state = timeline.at(1004.0, srr_core::Style::Smooth);
        assert_eq!(state.picture, Some(500.0));
        for (width, height) in [(320, 180), (180, 320)] {
            let frame = Framing::new(width, height);
            let cam = timeline.camera(&state, &frame);
            let list = patches(&cam, &frame);
            assert!(!list.is_empty() && list.len() <= 2048, "{}", list.len());
            let size = f64::from(PATCH_QUADS) * CELL_BYTES;
            // Origins are multiples of 1,536 in world X and Y.
            for o in &list {
                for i in 0..2 {
                    let world = f64::from(o[i]) + cam.eye[i];
                    let m = world / size;
                    assert!((m - m.round()).abs() < 1e-3, "{o:?}");
                }
            }
            let (w, _) = frame.fit_inside(320.0, 240.0);
            let (rt, fw) = (cam.right(), cam.forward());
            for j in [14.0, 64.0, 191.0] {
                let f = j * STEP_BYTES;
                for x_ref in [160.0 - w / 2.0, 160.0, 160.0 + w / 2.0] {
                    let l = f * (x_ref - PRINCIPAL_X) / FOCAL;
                    let d = [l * rt[0] + f * fw[0], l * rt[1] + f * fw[1]];
                    assert!(covered(&list, d), "{width}x{height} j {j} x {x_ref}");
                }
            }
        }
    }
}
