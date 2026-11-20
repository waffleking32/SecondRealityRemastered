//! The `endlogo-3d` experiment's scene (review round 4): ENDLOGO's two chamfered hex nuts as
//! real geometry, at the pose fitted to the painting. This is the CPU side: the fitted camera
//! and poses, the nut's dimensions, the engraved letters' outlines, the key light's sweep and
//! the tables [`crate::nuts_pass`] uploads; `nuts.wgsl` ray-marches the same scene.
//!
//! Coordinates. The camera is a pinhole at the origin looking down −Z, X right, Y up. A ray
//! through screen units `(x, y)` (the 320 × 240 reference screen of [`crate::pass::transform`],
//! `y` = 0.6·row) has the direction `((x − 160)/f, (120 − y)/f, −1)`: the painting's framing,
//! so 16:9 and 9:16 frame it by the same fit-inside rule as the picture. A nut's object frame
//! has its axis on +z, apothem 1 (the hex faces are the planes `q·(cos 60°i, sin 60°i, 0) = 1`,
//! `i` = 0..5) and height [`HEIGHT`]; a point there is `p = s·R·q + T` in the world.
//!
//! The fit (proposal `round3/proposals/endlogo-3d.md`, `fit2_8_0.0005.txt`): two identical
//! nuts fitted to the picture's silhouette, three corner edges and the bore's rim. Projected,
//! the two silhouettes cover the picture's non-black pixels at intersection-over-union 0.98
//! ([`silhouette`], tested). In depth the fit left the FUTURE nut 0.25 apothems clear of the
//! CREW nut; scaling it about the camera by [`FUTURE_SCALE`] leaves its projection unchanged
//! and sets it on the CREW nut's far rim, so the two touch (tested) and the contact shadows.

use std::f64::consts::PI;

/// The fitted focal length in screen units.
pub const FOCAL: f64 = 684.874_039_605_239_8;
/// The nut's height along its axis, in apothems.
pub const HEIGHT: f64 = 0.737_890_325_748_241_8;
/// The radius of the flat end face (where the 30° chamfer cone meets it), in apothems.
pub const TOP_RADIUS: f64 = 0.900_231_041_204_524;
/// The fitted bore rim: the countersink's outer radius on the end face.
pub const RIM_RADIUS: f64 = 0.597_615_231_822_667_4;
/// tan 60°: the chamfer cone's radial run per unit of height (a 30° chamfer).
pub const CHAMFER_SLOPE: f64 = 1.732_050_807_568_877_2;

/// The thread: a 60° internal thread of pitch [`PITCH`] (about M20 × 2.0 for a 30 mm nut),
/// root radius [`THREAD_MAJOR`], depth [`THREAD_DEPTH`] (ISO: 5/8 of the 0.866·P triangle),
/// under a 45° countersink from [`RIM_RADIUS`].
pub const PITCH: f64 = 0.12;
pub const THREAD_DEPTH: f64 = 0.541_265_877 * PITCH;
pub const THREAD_MAJOR: f64 = 0.58;
/// How deep the letters are cut into their faces.
pub const ENGRAVE_DEPTH: f64 = 0.035;

/// The FUTURE nut's scale about the camera: the fit's FUTURE nut, 0.25 apothems behind the CREW
/// nut, moved along the view rays (and so shrunk) until it rests on the CREW nut's rim. 0.8939
/// is where the two first touch; this is a hair inside, a real contact.
pub const FUTURE_SCALE: f64 = 0.8935;

/// A nut's pose: translation `(x, y, −d)` and the fit's angles `(ψ, τ, ρ)` in radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub x: f64,
    pub y: f64,
    pub d: f64,
    pub psi: f64,
    pub tau: f64,
    pub rho: f64,
}

/// The CREW nut (front left), as fitted.
pub const CREW_FIT: Fit = Fit {
    x: -0.413_278_052_285_661_7,
    y: -0.376_593_016_774_160_3,
    d: 6.909_448_152_485_261,
    psi: 1.166_293_573_418_320_9,
    tau: 0.144_983_822_395_487_5,
    rho: 0.011_013_718_138_568_56,
};

/// The FUTURE nut (behind, right), as fitted.
pub const FUTURE_FIT: Fit = Fit {
    x: 0.751_305_661_394_121_2,
    y: 0.231_748_200_898_663_66,
    d: 8.779_559_949_710_894,
    psi: 0.505_856_734_038_410_6,
    tau: -0.230_093_777_127_705_93,
    rho: -0.314_403_774_166_060_7,
};

type M3 = [[f64; 3]; 3];

fn mul(a: &M3, b: &M3) -> M3 {
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, v) in row.iter_mut().enumerate() {
            *v = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

/// A nut in the world: `p = scale·R·q + t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub r: M3,
    pub t: [f64; 3],
    pub scale: f64,
}

impl Pose {
    /// The fit's pose: `R = Rz(ρ)·Rx(τ)·B·Rz(ψ)`, `B` turning the object's z (the axis) to
    /// world Y and its y to −Z; `t = (x, y, −d)`; then scaled about the camera.
    pub fn new(fit: &Fit, scale: f64) -> Pose {
        let (cp, sp) = (fit.psi.cos(), fit.psi.sin());
        let (ct, st) = (fit.tau.cos(), fit.tau.sin());
        let (cr, sr) = (fit.rho.cos(), fit.rho.sin());
        let ro = [[cp, -sp, 0.0], [sp, cp, 0.0], [0.0, 0.0, 1.0]];
        let b = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
        let rx = [[1.0, 0.0, 0.0], [0.0, ct, -st], [0.0, st, ct]];
        let rz = [[cr, -sr, 0.0], [sr, cr, 0.0], [0.0, 0.0, 1.0]];
        Pose {
            r: mul(&rz, &mul(&rx, &mul(&b, &ro))),
            t: [scale * fit.x, scale * fit.y, -scale * fit.d],
            scale,
        }
    }

    /// An object point in the world.
    pub fn world(&self, q: [f64; 3]) -> [f64; 3] {
        let r = &self.r;
        std::array::from_fn(|i| {
            self.scale * (r[i][0] * q[0] + r[i][1] * q[1] + r[i][2] * q[2]) + self.t[i]
        })
    }

    /// A world point in the object frame.
    pub fn object(&self, p: [f64; 3]) -> [f64; 3] {
        let v = [p[0] - self.t[0], p[1] - self.t[1], p[2] - self.t[2]];
        let r = &self.r;
        std::array::from_fn(|i| (r[0][i] * v[0] + r[1][i] * v[1] + r[2][i] * v[2]) / self.scale)
    }
}

/// The two nuts: CREW, then FUTURE.
pub fn poses() -> [Pose; 2] {
    [
        Pose::new(&CREW_FIT, 1.0),
        Pose::new(&FUTURE_FIT, FUTURE_SCALE),
    ]
}

/// A world point to screen units `(x, y)` (y = 0.6·row of the 320×400 picture).
pub fn project(p: [f64; 3]) -> (f64, f64) {
    let d = -p[2];
    (160.0 + FOCAL * p[0] / d, 120.0 - FOCAL * p[1] / d)
}

/// The nut's solid (no bore, no letters) as a bound on the distance in apothems: the hex
/// prism, the end slab and the two chamfer cones.
pub fn solid_distance(q: [f64; 3]) -> f64 {
    let hex = (0..6)
        .map(|i| {
            let a = PI / 3.0 * f64::from(i);
            q[0] * a.cos() + q[1] * a.sin() - 1.0
        })
        .fold(f64::MIN, f64::max);
    let r = q[0].hypot(q[1]);
    let half = HEIGHT / 2.0;
    let cone = (r - TOP_RADIUS - (half - q[2].abs()) * CHAMFER_SLOPE) * 0.5;
    hex.max(q[2].abs() - half).max(cone)
}

/// Points on the solid's outline edges (both end circles and the six chamfer arcs on each
/// end, plus the corners): the nut is convex, so their projected hull is its silhouette.
fn outline_points() -> Vec<[f64; 3]> {
    let half = HEIGHT / 2.0;
    let mut pts = Vec::new();
    for s in [1.0, -1.0] {
        for i in 0..96 {
            let a = 2.0 * PI * f64::from(i) / 96.0;
            pts.push([TOP_RADIUS * a.cos(), TOP_RADIUS * a.sin(), s * half]);
        }
        for f in 0..6 {
            let fa = PI / 3.0 * f64::from(f);
            let (nx, ny) = (fa.cos(), fa.sin());
            let umax = (PI / 6.0).tan();
            for j in 0..=40 {
                let u = -umax + 2.0 * umax * f64::from(j) / 40.0;
                let r = 1.0f64.hypot(u);
                let z = half - (r - TOP_RADIUS).max(0.0) / CHAMFER_SLOPE;
                pts.push([nx - u * ny, ny + u * nx, s * z]);
            }
        }
    }
    pts
}

fn hull(mut p: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let cross = |o: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut lower: Vec<(f64, f64)> = Vec::new();
    for &q in &p {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], q) <= 0.0 {
            lower.pop();
        }
        lower.push(q);
    }
    let mut upper: Vec<(f64, f64)> = Vec::new();
    for &q in p.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], q) <= 0.0 {
            upper.pop();
        }
        upper.push(q);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn inside_convex(poly: &[(f64, f64)], x: f64, y: f64) -> bool {
    let n = poly.len();
    (0..n).all(|i| {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.0
    })
}

/// The two nuts' projected silhouettes on the 320×400 picture's pixel grid (pixel centres;
/// row-major), true where either nut covers the pixel.
pub fn silhouette(width: usize, height: usize) -> Vec<bool> {
    let pts = outline_points();
    let hulls: Vec<Vec<(f64, f64)>> = poses()
        .iter()
        .map(|pose| hull(pts.iter().map(|&q| project(pose.world(q))).collect()))
        .collect();
    let mut out = vec![false; width * height];
    for (row, line) in out.chunks_mut(width).enumerate() {
        let y = (row as f64 + 0.5) * 0.6;
        for (col, v) in line.iter_mut().enumerate() {
            let x = col as f64 + 0.5;
            *v = hulls.iter().any(|h| inside_convex(h, x, y));
        }
    }
    out
}

// ---- The letters ----

/// One convex piece of a glyph, in glyph units (cap height 1, baseline −0.5, centred): the
/// intersection of up to four half-planes `a·x + b·y + c ≤ 0` (`(a, b)` unit) and, if `ring`
/// is set, the ring `|‖p − (cx, cy)‖ − r| ≤ w` given as `(cx, cy, r, w)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    pub ring: Option<[f64; 4]>,
    pub planes: Vec<[f64; 3]>,
}

impl Piece {
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Piece {
        Piece {
            ring: None,
            planes: vec![
                [-1.0, 0.0, x0],
                [1.0, 0.0, -x1],
                [0.0, -1.0, y0],
                [0.0, 1.0, -y1],
            ],
        }
    }

    /// A convex polygon, counter-clockwise.
    fn poly(v: &[(f64, f64)]) -> Piece {
        let n = v.len();
        let planes = (0..n)
            .map(|i| {
                let (a, b) = (v[i], v[(i + 1) % n]);
                let (ex, ey) = (b.0 - a.0, b.1 - a.1);
                let l = ex.hypot(ey);
                // Outward normal of a CCW edge: (ey, −ex).
                let (nx, ny) = (ey / l, -ex / l);
                [nx, ny, -(nx * a.0 + ny * a.1)]
            })
            .collect();
        Piece { ring: None, planes }
    }

    fn ring(cx: f64, cy: f64, outer: f64, inner: f64, planes: Vec<[f64; 3]>) -> Piece {
        Piece {
            ring: Some([cx, cy, (outer + inner) / 2.0, (outer - inner) / 2.0]),
            planes,
        }
    }

    /// The piece's distance bound (negative inside).
    pub fn distance(&self, x: f64, y: f64) -> f64 {
        let ring = self.ring.map_or(f64::MIN, |[cx, cy, r, w]| {
            ((x - cx).hypot(y - cy) - r).abs() - w
        });
        self.planes
            .iter()
            .fold(ring, |d, p| d.max(p[0] * x + p[1] * y + p[2]))
    }

    /// The piece mapped by `p ↦ c + k·p` (isotropic, so distances scale by `k`).
    fn placed(&self, c: (f64, f64), k: f64) -> Piece {
        Piece {
            ring: self
                .ring
                .map(|[cx, cy, r, w]| [c.0 + k * cx, c.1 + k * cy, k * r, k * w]),
            planes: self
                .planes
                .iter()
                .map(|&[a, b, d]| [a, b, k * d - a * c.0 - b * c.1])
                .collect(),
        }
    }
}

/// The stroke width in cap heights: bold, as the painting's letters.
pub const STROKE: f64 = 0.2;

/// A glyph's width in cap heights.
pub fn advance(ch: char) -> f64 {
    match ch {
        'C' => 1.0,
        'R' => 0.9,
        'E' => 0.76,
        'W' => 1.24,
        'F' => 0.7,
        'U' => 0.9,
        'T' => 0.94,
        _ => panic!("no glyph for {ch:?}"),
    }
}

/// The hand-authored outline of `ch`, a geometric sans (the painting's letters, drawn clean):
/// a union of convex pieces, centred, cap height 1.
pub fn glyph(ch: char) -> Vec<Piece> {
    let w = STROKE;
    let half = advance(ch) / 2.0;
    let (top, bot) = (0.5, -0.5);
    match ch {
        'E' | 'F' => {
            let x0 = -half;
            let mut v = vec![
                Piece::rect(x0, bot, x0 + w, top),
                Piece::rect(x0, top - w, half, top),
            ];
            if ch == 'E' {
                v.push(Piece::rect(x0, -w / 2.0, half - 0.07, w / 2.0));
                v.push(Piece::rect(x0, bot, half, bot + w));
            } else {
                v.push(Piece::rect(
                    x0,
                    -0.04 - w / 2.0,
                    half - 0.08,
                    -0.04 + w / 2.0,
                ));
            }
            v
        }
        'T' => vec![
            Piece::rect(-half, top - w, half, top),
            Piece::rect(-w / 2.0, bot, w / 2.0, top - w / 2.0),
        ],
        'U' => {
            let cy = bot + half;
            vec![
                Piece::rect(-half, cy, -half + w, top),
                Piece::rect(half - w, cy, half, top),
                Piece::ring(0.0, cy, half, half - w, vec![[0.0, 1.0, -cy]]),
            ]
        }
        'C' => {
            // An open ring, its mouth the wedge |angle| < 42° on the right.
            let a = 42f64.to_radians();
            let (sa, ca) = (a.sin(), a.cos());
            vec![
                Piece::ring(0.0, 0.0, half, half - w, vec![[sa, -ca, 0.0]]),
                Piece::ring(0.0, 0.0, half, half - w, vec![[sa, ca, 0.0]]),
            ]
        }
        'R' => {
            // Stem; the bowl from the cap line down to y = bowl_bot, a half ring on its right;
            // the leg from the bowl's foot to the baseline's right end.
            let x0 = -half;
            let bowl_bot = -0.06;
            let rr = (top - bowl_bot) / 2.0;
            let cy = top - rr;
            let cx = half - 0.04 - rr;
            let leg = 0.25;
            vec![
                Piece::rect(x0, bot, x0 + w, top),
                Piece::rect(x0, top - w, cx, top),
                Piece::rect(x0, bowl_bot, cx, bowl_bot + w),
                Piece::ring(cx, cy, rr, rr - w, vec![[-1.0, 0.0, cx]]),
                Piece::poly(&[
                    (half - leg, bot),
                    (half, bot),
                    (cx - 0.06 + leg, bowl_bot + w / 2.0),
                    (cx - 0.06, bowl_bot + w / 2.0),
                ]),
            ]
        }
        'W' => {
            // Four strokes cut level at the cap line and the baseline; the middle apex at 0.3.
            let sw = 0.22;
            let xb = 0.29;
            let apex = 0.3;
            let left = Piece::poly(&[
                (-half, top),
                (-xb - sw / 2.0, bot),
                (-xb + sw / 2.0, bot),
                (-half + sw, top),
            ]);
            let inner = Piece::poly(&[
                (-xb - sw / 2.0, bot),
                (-xb + sw / 2.0, bot),
                (sw / 2.0, apex),
                (-sw / 2.0, apex),
            ]);
            let mirror = |p: &Piece| Piece {
                ring: None,
                planes: p.planes.iter().map(|&[a, b, c]| [-a, b, c]).collect(),
            };
            vec![mirror(&left), mirror(&inner), left, inner]
        }
        _ => panic!("no glyph for {ch:?}"),
    }
}

/// A letter on a face: the glyph, its centre in face coordinates `(s, z)` and its cap height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Letter {
    pub ch: char,
    pub s: f64,
    pub z: f64,
    pub cap: f64,
}

/// A lettered face: the nut (0 CREW, 1 FUTURE), the face index `i` (normal at 60°·i) and its
/// letters. On face `i`, `s` runs along `(−sin 60°i, cos 60°i, 0)` and `z` along the axis, so
/// the letters stand upright with the nut's +z end up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub nut: usize,
    pub index: usize,
    pub letters: [Letter; 2],
}

/// The cap height of every letter (the painting's: 0.42–0.50, mean 0.47).
pub const CAP: f64 = 0.47;

const fn letter(ch: char, s: f64, z: f64) -> Letter {
    Letter { ch, s, z, cap: CAP }
}

/// The five lettered faces, the centres measured on the painting unprojected through the fit
/// (each letter's bounding box on its face, rounded to 0.01).
pub const FACES: [Face; 5] = [
    Face {
        nut: 0,
        index: 3,
        letters: [letter('C', -0.27, 0.01), letter('R', 0.28, 0.0)],
    },
    Face {
        nut: 0,
        index: 4,
        letters: [letter('E', -0.28, 0.0), letter('W', 0.25, 0.0)],
    },
    Face {
        nut: 1,
        index: 3,
        letters: [letter('F', -0.28, 0.01), letter('U', 0.13, 0.01)],
    },
    Face {
        nut: 1,
        index: 4,
        letters: [letter('T', -0.30, -0.04), letter('U', 0.24, -0.04)],
    },
    Face {
        nut: 1,
        index: 5,
        letters: [letter('R', -0.19, -0.03), letter('E', 0.21, -0.04)],
    },
];

/// A face's letters' pieces in face coordinates `(s, z)`.
pub fn face_pieces(face: &Face) -> Vec<Piece> {
    face.letters
        .iter()
        .flat_map(|l| {
            glyph(l.ch)
                .into_iter()
                .map(move |p| p.placed((l.s, l.z), l.cap))
        })
        .collect()
}

/// The distance bound to a face's letters at `(s, z)` (negative inside a letter).
pub fn letters_distance(pieces: &[Piece], s: f64, z: f64) -> f64 {
    pieces
        .iter()
        .map(|p| p.distance(s, z))
        .fold(f64::MAX, f64::min)
}

/// A point on face `index` of a nut at face coordinates `(s, z)`, `depth` below the face.
pub fn face_point(index: usize, s: f64, z: f64, depth: f64) -> [f64; 3] {
    let a = PI / 3.0 * index as f64;
    let (nx, ny) = (a.cos(), a.sin());
    let k = 1.0 - depth;
    [k * nx - s * ny, k * ny + s * nx, z]
}

// ---- The light ----

/// The hold (ticks): the key light sweeps from −[`SWEEP_DEG`] to +[`SWEEP_DEG`] in azimuth
/// over it, eased; before it, during the fade-in, it rests at −; after it, at +.
pub const SWEEP: (f64, f64) = (175.0, 542.0);
pub const SWEEP_DEG: f64 = 15.0;

/// The key light's azimuth offset in degrees at tick `t`.
pub fn sweep_deg(t: f64) -> f64 {
    let x = ((t - SWEEP.0) / (SWEEP.1 - SWEEP.0)).clamp(0.0, 1.0);
    SWEEP_DEG * (2.0 * x * x * (3.0 - 2.0 * x) - 1.0)
}

/// The key light's direction (toward the light) at the sweep's centre: from the right and a
/// little in front, low, so the faces read as in the painting: brightest the CREW
/// nut's front-right face (E W) and the FUTURE nut's R E face, then T U; the C R face, the CREW
/// top, F U and the undersides grazed or in the blue fill only.
pub const KEY: [f64; 3] = [0.9, 0.18, 0.4];

/// The key light's unit direction at tick `t`: [`KEY`] turned about the world's vertical.
pub fn key_light(t: f64) -> [f64; 3] {
    let a = sweep_deg(t).to_radians();
    let (c, s) = (a.cos(), a.sin());
    let k = KEY;
    let v = [c * k[0] + s * k[2], k[1], -s * k[0] + c * k[2]];
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|x| x / l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pose_round_trips() {
        for pose in poses() {
            for q in [[0.3, -0.2, 0.1], [1.0, 0.0, -0.36], [-0.7, 0.5, 0.2]] {
                let back = pose.object(pose.world(q));
                for i in 0..3 {
                    assert!((back[i] - q[i]).abs() < 1e-12, "{q:?} → {back:?}");
                }
            }
        }
    }

    /// Scaling about the camera keeps a projection.
    #[test]
    fn the_future_scale_keeps_its_projection() {
        let fit = Pose::new(&FUTURE_FIT, 1.0);
        let scaled = Pose::new(&FUTURE_FIT, FUTURE_SCALE);
        for q in outline_points() {
            let (a, b) = (project(fit.world(q)), project(scaled.world(q)));
            assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
        }
    }

    /// The FUTURE nut rests on the CREW nut: some of it is inside the CREW nut's solid, by no
    /// more than a hair (0.005 apothems), and without the scale they were apart.
    #[test]
    fn the_nuts_touch() {
        let [crew, future] = poses();
        let unscaled = Pose::new(&FUTURE_FIT, 1.0);
        let n = 48;
        let (mut deepest, mut apart) = (f64::MAX, f64::MAX);
        for i in 0..=n {
            for j in 0..=n {
                for k in 0..=n {
                    let q = [
                        -1.2 + 2.4 * f64::from(i) / f64::from(n),
                        -1.2 + 2.4 * f64::from(j) / f64::from(n),
                        -HEIGHT / 2.0 + HEIGHT * f64::from(k) / f64::from(n),
                    ];
                    if solid_distance(q) > 0.0 {
                        continue;
                    }
                    deepest = deepest.min(solid_distance(crew.object(future.world(q))));
                    apart = apart.min(solid_distance(crew.object(unscaled.world(q))));
                }
            }
        }
        eprintln!("FUTURE into CREW {deepest:.5}; unscaled gap {apart:.4}");
        assert!(apart > 0.2, "the fit's nuts were apart: {apart}");
        assert!((-0.005..0.0).contains(&deepest), "contact depth {deepest}");
    }

    /// The fitted pose: the two silhouettes against the painting's non-black pixels.
    #[test]
    fn the_silhouettes_fit_the_painting() {
        let pic = crate::picture::endlogo().unwrap();
        let sil = silhouette(pic.width, pic.height);
        let (mut inter, mut union) = (0usize, 0usize);
        for (&i, &s) in pic.pixels.iter().zip(&sil) {
            let painted = pic.palette[usize::from(i)] != [0, 0, 0];
            inter += usize::from(painted && s);
            union += usize::from(painted || s);
        }
        let iou = inter as f64 / union as f64;
        eprintln!("silhouette IoU {iou:.4} ({inter} / {union})");
        assert!(iou >= 0.95, "IoU {iou}");
    }

    /// The painting's letter pixels: the dark purple-grey fill and its mint highlights (the
    /// proposal's `classify.py`), on the 8-bit widening of the 6-bit palette.
    fn painted_letter(pic: &crate::picture::Picture, x: usize, y: usize) -> bool {
        let e = pic.palette[usize::from(pic.pixels[y * pic.width + x])];
        let [r, g, b] = e.map(|v| i32::from(crate::fade::widen(v)));
        if [r, g, b] == [0, 0, 0] {
            return false;
        }
        let mint = g - r >= 12 && g >= b - 2 && r >= 120;
        let fill = r < 100 && b - r <= 26;
        mint || fill
    }

    /// Each lettered face, unprojected from the painting through the fit: the clean outlines
    /// against the painted letters (intersection over union on a 240×160 grid of the face).
    /// Measured: C R 0.70, E W 0.50, F U 0.50, T U 0.64, R E 0.49, all 0.56. The bounds are a
    /// placement check, not a likeness score: the colour classifier misses much of the brightly
    /// streaked fill on the lit faces (E W, R E), and the painted strokes are lumpy at 40–60
    /// source pixels a letter, where the outlines are clean geometric ones.
    #[test]
    fn the_letters_sit_where_the_painting_has_them() {
        let pic = crate::picture::endlogo().unwrap();
        let ps = poses();
        let lim = (PI / 6.0).tan();
        let mut all = (0, 0);
        for face in &FACES {
            let pieces = face_pieces(face);
            let (mut inter, mut union) = (0usize, 0usize);
            for j in 0..160 {
                let z = -HEIGHT / 2.0 + HEIGHT * (f64::from(j) + 0.5) / 160.0;
                for i in 0..240 {
                    let s = -lim + 2.0 * lim * (f64::from(i) + 0.5) / 240.0;
                    let (x, y) = project(ps[face.nut].world(face_point(face.index, s, z, 0.0)));
                    let (col, row) = (x.floor(), (y / 0.6).floor());
                    if !(0.0..320.0).contains(&col) || !(0.0..400.0).contains(&row) {
                        continue;
                    }
                    let painted = painted_letter(&pic, col as usize, row as usize);
                    let ours = letters_distance(&pieces, s, z) < 0.0;
                    inter += usize::from(painted && ours);
                    union += usize::from(painted || ours);
                }
            }
            let iou = inter as f64 / union as f64;
            let name: String = face.letters.iter().map(|l| l.ch).collect();
            eprintln!("{name}: IoU {iou:.3}");
            assert!(iou >= 0.45, "{name}: {iou}");
            all = (all.0 + inter, all.1 + union);
        }
        let iou = all.0 as f64 / all.1 as f64;
        eprintln!("all letters: IoU {iou:.3}");
        assert!(iou >= 0.5, "{iou}");
    }

    #[test]
    fn glyphs_are_inside_their_cells() {
        for ch in "CREWFUT".chars() {
            let half = advance(ch) / 2.0;
            let mut inside = 0;
            for i in 0..200 {
                for j in 0..200 {
                    let x = -0.8 + 1.6 * f64::from(i) / 199.0;
                    let y = -0.8 + 1.6 * f64::from(j) / 199.0;
                    let d = glyph(ch)
                        .iter()
                        .map(|p| p.distance(x, y))
                        .fold(f64::MAX, f64::min);
                    if d < 0.0 {
                        inside += 1;
                        assert!(
                            x.abs() <= half + 1e-9 && y.abs() <= 0.5 + 1e-9,
                            "{ch} {x} {y}"
                        );
                    }
                }
            }
            assert!(inside > 2000, "{ch}: {inside}");
        }
    }

    #[test]
    fn the_sweep_rests_then_eases_across() {
        assert_eq!(sweep_deg(0.0), -SWEEP_DEG);
        assert_eq!(sweep_deg(SWEEP.0), -SWEEP_DEG);
        assert!(sweep_deg((SWEEP.0 + SWEEP.1) / 2.0).abs() < 1e-12);
        assert_eq!(sweep_deg(SWEEP.1), SWEEP_DEG);
        assert_eq!(sweep_deg(700.0), SWEEP_DEG);
        let mut last = -SWEEP_DEG;
        for k in 0..=600 {
            let a = sweep_deg(f64::from(k));
            assert!(a >= last && a - last < 0.2, "tick {k}");
            last = a;
        }
        let l = key_light(300.0);
        assert!(((l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt() - 1.0).abs() < 1e-12);
    }
}
