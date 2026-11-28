//! Smooth ENDLOGO's scene (review round 4's `endlogo-3d` experiment, smooth's ENDLOGO since
//! ruling R7-E1): the two chamfered hex nuts as real geometry, at the pose fitted to the painting. This is the CPU side: the fitted camera
//! and poses, the nut's dimensions, the engraved letters' outlines, the key light, the moving
//! camera (review round 6, [`Camera::at`]), the letters' lamps, the metal's grain texture
//! (review round 6, [`grain_texels`]) and the tables [`crate::nuts_pass`] uploads; `nuts.wgsl`
//! ray-marches the same scene.
//!
//! Coordinates. The fitted camera is a pinhole at the origin looking down −Z, X right, Y up
//! (the world's frame; the moving camera passes through it at [`FIT_TICK`]). A ray
//! through screen units `(x, y)` (the 320 × 240 reference screen of [`crate::pass::transform`],
//! `y` = 0.6·row) has the direction `((x − 160)/f, (120 − y)/f, −1)`: the painting's framing,
//! so 16:9 and 9:16 frame it by the same fit-inside rule as the picture. A nut's object frame
//! has its axis on +z, apothem 1 (the hex faces are the planes `q·(cos 60°i, sin 60°i, 0) = 1`,
//! `i` = 0..5) and height [`HEIGHT`]; a point there is `p = s·R·q + T` in the world.
//!
//! The fit (proposal `round3/proposals/endlogo-3d.md`, `fit2_8_0.0005.txt`; refitted in review
//! round 5, `round5/endlogo-3d/fit_round5.txt`): two identical nuts fitted to the picture's
//! silhouette, three corner edges, the bore's rim and (round 5) the chamfer arc painted on the
//! CREW nut's E W face, which set the end face's radius [`TOP_RADIUS`]. Projected, the two
//! silhouettes cover the picture's non-black pixels at intersection-over-union 0.981
//! ([`silhouette`], tested). In depth the fit left the FUTURE nut 0.28 apothems clear of the
//! CREW nut; scaling it about the camera by [`FUTURE_SCALE`] leaves its projection unchanged
//! and sets it on the CREW nut's far rim, so the two touch (tested) and the contact shadows.

use std::f64::consts::PI;

/// The fitted focal length in screen units.
pub const FOCAL: f64 = 683.676_404_519_140_5;
/// The nut's height along its axis, in apothems.
pub const HEIGHT: f64 = 0.718_056_326_414_603_4;
/// The radius of the flat end face (where the 30° chamfer cone meets it), in apothems. Review
/// round 5: fitted to the chamfer arcs painted on the E W face (they dip 0.02 apothems below
/// the end face at the face's middle, 0.09 near its corners; `the_chamfer_is_the_paintings`),
/// where round 4 had 0.900 from the silhouette alone (0.058 and 0.13: the owner's "the fillet
/// on the original is much smaller").
pub const TOP_RADIUS: f64 = 0.953_365_507_125_728_1;
/// The fitted bore rim: the countersink's outer radius on the end face.
pub const RIM_RADIUS: f64 = 0.601_146_819_145_832_7;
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

/// The FUTURE nut's scale about the camera: the fit's FUTURE nut, 0.28 apothems behind the CREW
/// nut, moved along the view rays (and so shrunk) until it rests on the CREW nut's rim. 0.8930
/// is where the two first touch; this is a hair inside, a real contact.
pub const FUTURE_SCALE: f64 = 0.8928;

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
    x: -0.411_704_567_451_702_25,
    y: -0.368_169_787_804_474_46,
    d: 6.914_863_795_725_447,
    psi: 1.160_560_824_685_667_8,
    tau: 0.144_260_735_239_786_03,
    rho: 0.023_780_613_847_771_89,
};

/// The FUTURE nut (behind, right), as fitted.
pub const FUTURE_FIT: Fit = Fit {
    x: 0.760_276_254_613_838_6,
    y: 0.233_168_541_085_430_06,
    d: 8.887_333_699_499_486,
    psi: 0.513_410_524_688_419_7,
    tau: -0.228_081_546_996_247_83,
    rho: -0.314_242_364_198_734_2,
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

    /// The piece mirrored left to right (`x ↦ −x`).
    fn mirrored(&self) -> Piece {
        Piece {
            ring: self.ring.map(|[cx, cy, r, w]| [-cx, cy, r, w]),
            planes: self.planes.iter().map(|&[a, b, c]| [-a, b, c]).collect(),
        }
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

/// The pieces of `ch`: its [`outline`] and the [`bridges`] over its joints.
pub fn glyph(ch: char) -> Vec<Piece> {
    let mut v = outline(ch);
    v.extend(bridges(ch));
    v
}

/// The hand-authored outline of `ch`, a geometric sans (the painting's letters, drawn clean):
/// a union of convex pieces, centred, cap height 1.
pub fn outline(ch: char) -> Vec<Piece> {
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
            let RBowl {
                bottom: bowl_bot,
                r: rr,
                cx,
                cy,
            } = r_bowl();
            vec![
                Piece::rect(x0, bot, x0 + w, top),
                Piece::rect(x0, top - w, cx, top),
                Piece::rect(x0, bowl_bot, cx, bowl_bot + w),
                Piece::ring(cx, cy, rr, rr - w, vec![[-1.0, 0.0, cx]]),
                Piece::poly(&r_leg()),
            ]
        }
        'W' => {
            // Four strokes cut level at the cap line and the baseline; the middle apex at 0.3.
            let (left, inner) = w_strokes();
            let (left, inner) = (Piece::poly(&left), Piece::poly(&inner));
            vec![left.mirrored(), inner.mirrored(), left, inner]
        }
        _ => panic!("no glyph for {ch:?}"),
    }
}

/// The R's bowl: a half ring right of `x = cx` about `(cx, cy)`, outer radius `r` (the stroke
/// [`STROKE`] wide), from the cap line down to `bottom`.
struct RBowl {
    bottom: f64,
    r: f64,
    cx: f64,
    cy: f64,
}

fn r_bowl() -> RBowl {
    let (top, half) = (0.5, advance('R') / 2.0);
    let bottom = -0.06;
    let r = (top - bottom) / 2.0;
    RBowl {
        bottom,
        r,
        cx: half - 0.04 - r,
        cy: top - r,
    }
}

/// A quad's corners.
type Quad = [(f64, f64); 4];

/// The R's leg, counter-clockwise: from the baseline's right end up to the middle of the bowl's
/// foot.
fn r_leg() -> Quad {
    let (bot, half) = (-0.5, advance('R') / 2.0);
    let b = r_bowl();
    let leg = 0.25;
    let y = b.bottom + STROKE / 2.0;
    [
        (half - leg, bot),
        (half, bot),
        (b.cx - 0.06 + leg, y),
        (b.cx - 0.06, y),
    ]
}

/// The W's left half: its outer stroke and its inner stroke (to the middle apex at 0.3), each a
/// counter-clockwise quad; the right half is their mirror image.
fn w_strokes() -> (Quad, Quad) {
    let (top, bot, half) = (0.5, -0.5, advance('W') / 2.0);
    let sw = 0.22;
    let xb = 0.29;
    let apex = 0.3;
    (
        [
            (-half, top),
            (-xb - sw / 2.0, bot),
            (-xb + sw / 2.0, bot),
            (-half + sw, top),
        ],
        [
            (-xb - sw / 2.0, bot),
            (-xb + sw / 2.0, bot),
            (sw / 2.0, apex),
            (-sw / 2.0, apex),
        ],
    )
}

/// How far a bridge reaches past a joint into the piece it bridges to, in cap heights: past half
/// a stroke, so where the bridge ends that piece is as deep as its stroke's middle.
const BRIDGE: f64 = 0.12;

/// Convex pieces inside `ch`'s [`outline`] that straddle its joints (review round 4). Where
/// two pieces only touch (the U's stems on its bowl, the R's bars on its bowl) the union's
/// distance bound `min(d₁, d₂)` is 0 all along the joint, and where two strokes cross at a
/// sharp notch (the W's) it is far under the depth along each stroke's edge inside the other:
/// the floor's fillet cut grooves there and the soft shadow saw occluders. A bridge covering
/// the joint, its own edges on the outline or deep inside, keeps the bound near the depth and
/// changes no outline (the tests `the_letters_distance_is_tight_inside` and
/// `the_bridges_keep_the_outlines`).
pub fn bridges(ch: char) -> Vec<Piece> {
    let w = STROKE;
    let half = advance(ch) / 2.0;
    let e = BRIDGE;
    match ch {
        'U' => {
            // The bowl's band within each stem's width, up into the stem.
            let cy = -0.5 + half;
            let band = |side: [f64; 3]| {
                Piece::ring(0.0, cy, half, half - w, vec![[0.0, 1.0, -(cy + e)], side])
            };
            vec![band([1.0, 0.0, half - w]), band([-1.0, 0.0, half - w])]
        }
        'R' => {
            // The bowl's band from inside each bar on, cut level with that bar's inner edge.
            let b = r_bowl();
            let across = |level: [f64; 3]| {
                Piece::ring(b.cx, b.cy, b.r, b.r - w, vec![[-1.0, 0.0, b.cx - e], level])
            };
            // The leg's strip from below its top up to the bowl's hole: inside the bowl's foot
            // (the bar, the band).
            let l = r_leg();
            let (y0, y1) = (l[2].1 - e, b.bottom + w);
            let leg = Piece::poly(&[
                (x_at(l[0], l[3], y0), y0),
                (x_at(l[1], l[2], y0), y0),
                (x_at(l[1], l[2], y1), y1),
                (x_at(l[0], l[3], y1), y1),
            ]);
            vec![
                across([0.0, -1.0, 0.5 - w]),
                across([0.0, 1.0, -(b.bottom + w)]),
                leg,
            ]
        }
        'W' => {
            // Below the notch where the outer and inner strokes cross, their union is the quad
            // between the outer stroke's outer edge and the inner stroke's other edge; above
            // where the two inner strokes cross, the quad up to the apex.
            let (l, i) = w_strokes();
            // The notch: the outer stroke's right edge (l[2] to l[3]) meets the inner stroke's
            // left edge (i[0] to i[3]).
            let (p, d) = (l[2], (l[3].0 - l[2].0, l[3].1 - l[2].1));
            let (q, f) = (i[0], (i[3].0 - i[0].0, i[3].1 - i[0].1));
            let t = ((q.0 - p.0) * f.1 - (q.1 - p.1) * f.0) / (d.0 * f.1 - d.1 * f.0);
            let notch = p.1 + t * d.1;
            let foot = Piece::poly(&[
                (x_at(l[0], l[1], notch), notch),
                l[1],
                i[1],
                (x_at(i[1], i[2], notch), notch),
            ]);
            // The inner strokes cross on the axis.
            let cross = i[1].1 + (i[2].1 - i[1].1) * (0.0 - i[1].0) / (i[2].0 - i[1].0);
            let xl = x_at(i[0], i[3], cross);
            let apex = Piece::poly(&[(xl, cross), (-xl, cross), (-i[3].0, i[3].1), i[3]]);
            vec![foot.mirrored(), foot, apex]
        }
        _ => Vec::new(),
    }
}

/// The x where the line through `a` and `b` reaches height `y`.
fn x_at(a: (f64, f64), b: (f64, f64), y: f64) -> f64 {
    a.0 + (b.0 - a.0) * (y - a.1) / (b.1 - a.1)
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
/// (each letter's bounding box on its face, rounded to 0.01; in round 5 each centre's picture
/// point carried over from the round-4 fit to the refitted one).
pub const FACES: [Face; 5] = [
    Face {
        nut: 0,
        index: 3,
        letters: [letter('C', -0.27, 0.01), letter('R', 0.28, -0.01)],
    },
    Face {
        nut: 0,
        index: 4,
        letters: [letter('E', -0.28, -0.02), letter('W', 0.25, -0.02)],
    },
    Face {
        nut: 1,
        index: 3,
        letters: [letter('F', -0.31, 0.02), letter('U', 0.10, 0.02)],
    },
    Face {
        nut: 1,
        index: 4,
        letters: [letter('T', -0.31, -0.03), letter('U', 0.24, -0.03)],
    },
    Face {
        nut: 1,
        index: 5,
        letters: [letter('R', -0.16, -0.02), letter('E', 0.25, -0.02)],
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

/// The key light's direction (toward the light), fixed in the world: from the right, a
/// little in front and a little below, so the faces read as in the painting: brightest the
/// CREW nut's front-right face (E W), then R E, T U and the lower chamfers; the C R face, F U
/// and the CREW nut's end face and upper chamfer (which it only grazes) in the blue fill. Review
/// round 5 (ruling R5-E1) lowered it from `[0.9, 0.18, 0.4]`, which lit the CREW end face almost
/// like the side faces where the painting has it dark navy (fitted with `nuts.wgsl`'s lights to
/// the painting's faces, `the_faces_take_the_paintings_tones`).
pub const KEY: [f64; 3] = [0.92, -0.2, 0.38];

/// The key light's unit direction. Review round 6 (ruling R6-E1): the light stays where it is
/// and the camera moves; until then it swept ±15° about the vertical over the hold, through
/// [`KEY`] at its middle.
pub fn key_light() -> [f64; 3] {
    normalize(KEY)
}

// ---- The camera (review round 6, ruling R6-E1) ----

/// The tick at which the moving camera passes through the fitted pose: the middle of the hold.
pub const FIT_TICK: f64 = 358.0;

/// The camera's path (ruling R6-E1): an orbit about [`pivot`], slow and eased through the whole
/// part, fastest at the fit. Its azimuth is [`ORBIT_DEG`]·`s(t)`, `s(t) = sin(ω (t − FIT_TICK))`
/// with ω = π / (2 [`PATH_QUARTER`]) (about −0.95 at tick 0, +0.76 at 607); its elevation
/// [`RISE_DEG`]·`sin(ω_e (t − FIT_TICK))` on a slower rhythm, so the path is a gentle curve. The
/// camera swings right (and a little down) to the fit and on to the left, so the FUTURE nut
/// slides from beside the CREW nut toward behind it.
pub const PATH_QUARTER: f64 = 450.0;
pub const ORBIT_DEG: f64 = -7.0;
pub const RISE_DEG: f64 = 1.2;
pub const RISE_QUARTER: f64 = 700.0;
/// The push-in and the aim follow the orbit: the eye's distance to the pivot is times
/// `1 + PUSH_AZ·az + PUSH_EL·el` and the camera turns about its own vertical by
/// `AIM_AZ·az + AIM_EL·el` (radians), solved so that the two nuts' outline keeps its left and
/// right extremes to first order. The framing rule crops the picture to its painted width in a
/// frame narrower than 294 : 240 (9:16, 1:1), where the fitted nuts touch both sides; the orbit
/// alone would push one nut out on one side of the fit. So as the FUTURE nut slides in behind
/// the CREW nut the camera moves in (11 % nearer over the part), and the outline shrinks a little
/// on both sides of the fit (`the_nuts_stay_in_frame`).
pub const PUSH_AZ: f64 = 0.553_83;
pub const PUSH_EL: f64 = 0.002_599;
pub const AIM_AZ: f64 = -0.009_262;
pub const AIM_EL: f64 = 0.004_932;

/// The point the camera orbits: between the two nuts' centres.
pub fn pivot() -> [f64; 3] {
    let [crew, future] = poses();
    std::array::from_fn(|i| (crew.t[i] + future.t[i]) / 2.0)
}

/// The path's parameter at tick `t`.
pub fn path(t: f64) -> f64 {
    (PI / (2.0 * PATH_QUARTER) * (t - FIT_TICK)).sin()
}

fn rot_y(a: f64) -> M3 {
    let (c, s) = (a.cos(), a.sin());
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn rot_x(a: f64) -> M3 {
    let (c, s) = (a.cos(), a.sin());
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn apply(m: &M3, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// A pinhole camera: its eye in the world and its axes (the columns of `r`: right, up and
/// backward, so it looks down its −z), with the fitted focal length [`FOCAL`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub eye: [f64; 3],
    pub r: M3,
}

impl Camera {
    /// The pose fitted to the painting: the world's own frame.
    pub fn fitted() -> Camera {
        Camera {
            eye: [0.0; 3],
            r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    /// The camera at tick `t` (a pure function of the tick): orbited about [`pivot`] by the
    /// path's azimuth and elevation, pushed toward it, and turned by the aim.
    pub fn at(t: f64) -> Camera {
        let az = (ORBIT_DEG * path(t)).to_radians();
        let el = (RISE_DEG * (PI / (2.0 * RISE_QUARTER) * (t - FIT_TICK)).sin()).to_radians();
        Camera::orbit(
            az,
            el,
            1.0 + PUSH_AZ * az + PUSH_EL * el,
            AIM_AZ * az + AIM_EL * el,
        )
    }

    /// The fitted camera orbited about [`pivot`] by azimuth `az` (about the vertical) and
    /// elevation `el` (radians), its distance to the pivot times `k`, then turned about its own
    /// vertical by `aim`.
    pub fn orbit(az: f64, el: f64, k: f64, aim: f64) -> Camera {
        let q = mul(&rot_y(az), &rot_x(el));
        let c = pivot();
        let back = apply(&q, c.map(|v| -v));
        Camera {
            eye: std::array::from_fn(|i| c[i] + k * back[i]),
            r: mul(&q, &rot_y(aim)),
        }
    }

    /// A world point in the camera's frame.
    pub fn view(&self, p: [f64; 3]) -> [f64; 3] {
        let v = sub(p, self.eye);
        let r = &self.r;
        std::array::from_fn(|i| r[0][i] * v[0] + r[1][i] * v[1] + r[2][i] * v[2])
    }

    /// A world point to screen units, as [`project`] does for the fitted camera.
    pub fn project(&self, p: [f64; 3]) -> (f64, f64) {
        project(self.view(p))
    }

    /// A camera-frame direction in the world.
    pub fn world_dir(&self, v: [f64; 3]) -> [f64; 3] {
        apply(&self.r, v)
    }
}

/// The two nuts' projected extent through `cam` in screen units: (left, right, top, bottom).
pub fn extent(cam: &Camera) -> (f64, f64, f64, f64) {
    let pts = outline_points();
    let mut e = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for pose in poses() {
        for &q in &pts {
            let (x, y) = cam.project(pose.world(q));
            e = (e.0.min(x), e.1.max(x), e.2.min(y), e.3.max(y));
        }
    }
    e
}

// ---- The letters' highlights (review round 5) ----

/// A lamp in the studio that the letters' polished floors reflect: the owner's "nice highlights
/// in the text". The painting's letters are dark metal with crisp near-white streaks (up to
/// (235, 255, 227)), each a fraction of a stroke wide, drawn along its stroke and fading into
/// a softer glow: on the E's top bar and low on the W's right stroke, at the left end of the
/// T's bar and the top of the U's right stem, down the R's leg; fainter sheens along the C, down
/// the T's stem and on F U. A flat floor's reflection turns by only about ±5° across a face and
/// the faces' reflections lie far apart, so a lamp a degree wide lights one place on one face:
/// each lamp is placed where its face's floor reflects it at the painted streak's centre, and
/// shaped (a long, narrow lobe) so that the floor reflects it as the painted streak, at the
/// sweep's centre ([`Lamp::frame`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    /// The lettered face, an index into [`FACES`].
    pub face: usize,
    /// The streak's centre in the face's coordinates `(s, z)`.
    pub s: f64,
    pub z: f64,
    /// The streak's direction on the face, degrees from `+s` toward `+z`.
    pub axis: f64,
    /// The streak's core on the face (apothems): its Gaussian's σ along the axis and across.
    pub along: f64,
    pub across: f64,
    /// The core's peak radiance (linear, times [`LAMP_COLOUR`]; about 1 shows the painting's
    /// brightest streak, near white).
    pub peak: f64,
}

const fn lamp(face: usize, s: f64, z: f64, axis: f64, along: f64, across: f64, peak: f64) -> Lamp {
    Lamp {
        face,
        s,
        z,
        axis,
        along,
        across,
        peak,
    }
}

/// The lamps (review round 5, ruling R5-E1): each painted streak measured letter by letter on
/// the face grid of `tests/nuts_3d.rs` (`the_highlights_are_the_paintings_streaks`: the bright
/// samples' centre, principal axis, σ along and across, peak), then each lamp's centre, size
/// and peak set so that the render's streak measures the same (centre within 0.03 apothems,
/// peak within 12 %, the bright area within its window as painted). Where a streak sits at the
/// end of its stroke (the T's bar, the U's stem) the lamp sits a little inside, on our outline.
/// The sheens (on the C, F U, down the T's stem) stay under the streaks' threshold, luma 120.
pub const LAMPS: [Lamp; 8] = [
    // C R: down the R's leg; a broad faint sheen on the C's upper right.
    lamp(0, 0.406, -0.29, 56.0, 0.07, 0.052, 0.61),
    lamp(0, -0.1, 0.116, 58.0, 0.15, 0.06, 0.24),
    // E W: the E's top bar; low on the W's right stroke.
    lamp(1, -0.182, 0.118, 1.0, 0.106, 0.032, 1.21),
    lamp(1, 0.423, -0.144, 66.0, 0.049, 0.032, 1.06),
    // F U: a faint sheen low on the U.
    lamp(2, 0.15, -0.12, 0.0, 0.1, 0.06, 0.25),
    // T U: the left end of the T's bar; the top of the U's right stem; down the T's stem.
    lamp(3, -0.49, 0.185, 9.0, 0.087, 0.024, 1.15),
    lamp(3, 0.44, 0.18, 71.0, 0.081, 0.051, 0.61),
    lamp(3, -0.333, 0.124, 84.0, 0.06, 0.015, 0.1),
];

/// The lamps' colour: the painted streaks' near-white mint, (235, 255, 227) in linear light.
pub const LAMP_COLOUR: [f64; 3] = [0.83, 1.0, 0.77];

/// How far each lamp stands off its streak, in apothems, along the ray its floor reflects there
/// (review round 6, ruling R6-E1). The lamps are fixed in the world while the camera moves, so
/// each streak glides over its floor as the view turns: a lamp at infinity would let it glide as
/// far as the eye moves (half a face and more over the camera's path, off its letters); one this
/// close to the face holds the glide to a fraction of a stroke's length
/// (`each_streak_stays_on_its_letter`).
pub const LAMP_DISTANCE: f64 = 0.2;

/// A lamp's lobe in the world: the lamp's position, the axis (unit: the direction from the
/// fitted camera to the streak's centre), the unit direction (perpendicular to it) in which the
/// streak runs, and the lobe's angular σ along and across it (radians, as the eye sees them). A
/// floor point sees the lobe at its [`mirror_offset`], measured along `along` and
/// `axis × along`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampFrame {
    pub position: [f64; 3],
    pub axis: [f64; 3],
    pub along: [f64; 3],
    pub sigma_along: f64,
    pub sigma_across: f64,
}

impl Lamp {
    /// The lamp in the world: [`LAMP_DISTANCE`] out from its streak's centre along the ray the
    /// floor there reflects for the fitted camera.
    pub fn position(&self) -> [f64; 3] {
        self.position_at(LAMP_DISTANCE)
    }

    fn position_at(&self, distance: f64) -> [f64; 3] {
        let (p, r) = floor_reflection([0.0; 3], self.face, self.s, self.z);
        std::array::from_fn(|i| p[i] + distance * r[i])
    }

    /// The lamp's lobe: shaped so that, from the fitted camera, the floor reflects it as the
    /// streak. The offset's rate of change along the streak's direction on the face and across
    /// it (finite differences) carries the streak's σ on the face to angles.
    pub fn frame(&self) -> LampFrame {
        self.frame_at(LAMP_DISTANCE)
    }

    fn frame_at(&self, distance: f64) -> LampFrame {
        let position = self.position_at(distance);
        let r0 = normalize(floor_point(self.face, self.s, self.z).0);
        let (ca, sa) = (self.axis.to_radians().cos(), self.axis.to_radians().sin());
        let e = 1e-4;
        let rate = |ds: f64, dz: f64| {
            let at = |k: f64| {
                lamp_offset(
                    position,
                    [0.0; 3],
                    self.face,
                    self.s + k * ds,
                    self.z + k * dz,
                )
                .expect("the lamp is in front of its own floor")
            };
            let (a, b) = (at(e), at(-e));
            std::array::from_fn::<f64, 3, _>(|i| (a[i] - b[i]) / (2.0 * e))
        };
        let ta = rate(ca, sa);
        let tc = rate(-sa, ca);
        // The along direction, perpendicular to the axis; across, perpendicular to both.
        let along = normalize(sub(ta, scale(r0, dot(ta, r0))));
        let across = cross(r0, along);
        LampFrame {
            position,
            axis: r0,
            along,
            sigma_along: self.along * dot(ta, along).abs(),
            sigma_across: self.across * dot(tc, across).abs(),
        }
    }

    /// The lobe's offset `(along, across)` in radians at face point `(s, z)` of lettered face
    /// `face`'s floor seen from `eye` (0 at the streak's centre for the fitted camera); `None`
    /// where that floor cannot reflect the lamp.
    pub fn offset(
        &self,
        f: &LampFrame,
        eye: [f64; 3],
        face: usize,
        s: f64,
        z: f64,
    ) -> Option<(f64, f64)> {
        let v = lamp_offset(f.position, eye, face, s, z)?;
        Some((dot(v, f.along), dot(v, cross(f.axis, f.along))))
    }
}

/// A point of lettered face `face`'s flat floor at `(s, z)` in the world, and the reflection
/// there of the ray from `eye`.
fn floor_reflection(eye: [f64; 3], face: usize, s: f64, z: f64) -> ([f64; 3], [f64; 3]) {
    let (p, n) = floor_point(face, s, z);
    let d = normalize(sub(p, eye));
    (p, sub(d, scale(n, 2.0 * dot(d, n))))
}

/// A point of lettered face `face`'s flat floor at `(s, z)` in the world, and the floor's
/// normal.
fn floor_point(face: usize, s: f64, z: f64) -> ([f64; 3], [f64; 3]) {
    let face = &FACES[face];
    let pose = poses()[face.nut];
    let p = pose.world(face_point(face.index, s, z, ENGRAVE_DEPTH));
    let a = PI / 3.0 * face.index as f64;
    let n = pose.world([a.cos(), a.sin(), 0.0]);
    let o = pose.world([0.0, 0.0, 0.0]);
    (p, normalize(sub(n, o)))
}

/// The lamp at `lamp` as a floor point `p` with normal `n` mirrors it, seen from `eye`: the
/// direction to `p` less the direction to the lamp's mirror image in the floor's plane. Zero
/// where the floor reflects the lamp into the eye; as the eye moves, the place where it is
/// zero moves as a mirror's reflection does. `None` where the lamp is behind the floor's plane
/// (the floor cannot reflect it). (`nuts.wgsl`'s `lamps`.)
pub fn mirror_offset(lamp: [f64; 3], eye: [f64; 3], p: [f64; 3], n: [f64; 3]) -> Option<[f64; 3]> {
    let h = dot(sub(lamp, p), n);
    if h <= 0.0 {
        return None;
    }
    let image = sub(lamp, scale(n, 2.0 * h));
    Some(sub(normalize(sub(p, eye)), normalize(sub(image, eye))))
}

/// [`mirror_offset`] at face point `(s, z)` of lettered face `face`'s floor.
fn lamp_offset(lamp: [f64; 3], eye: [f64; 3], face: usize, s: f64, z: f64) -> Option<[f64; 3]> {
    let (p, n) = floor_point(face, s, z);
    mirror_offset(lamp, eye, p, n)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f64; 3], k: f64) -> [f64; 3] {
    a.map(|v| v * k)
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize(v: [f64; 3]) -> [f64; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|x| x / l)
}

// ---- The metal's grain (review round 6, ruling R6-E1, task "texture") ----

/// The grain texture's side in texels. It holds a value noise with a lattice cell every two
/// texels, so it tiles every [`GRAIN_CELLS`] cells; `nuts.wgsl` samples it (`grain_at`) for
/// each octave of the metal's micro-relief, one filtered fetch where the same noise computed
/// in the shader took eight hashes (that put the frame over its 8 ms at 4K).
pub const GRAIN_SIZE: usize = 64;
/// The texture's period in lattice cells.
pub const GRAIN_CELLS: usize = GRAIN_SIZE / 2;
/// A texel stores the noise's gradient (per cell) over this, in its snorm channels.
pub const GRAIN_GRAD: f64 = 3.0;

/// The lattice's value at cell corner `(i, j, k)`, periodic in [`GRAIN_CELLS`]: in [0, 1].
fn lattice(i: i64, j: i64, k: i64) -> f64 {
    let n = GRAIN_CELLS as i64;
    let w = |v: i64| v.rem_euclid(n) as u32;
    let mut h = w(i).wrapping_mul(0x8da6_b343)
        ^ w(j).wrapping_mul(0xd816_3841)
        ^ w(k).wrapping_mul(0xcb1a_b31f);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    f64::from(h) / f64::from(u32::MAX)
}

/// The grain's value noise at `p` (in cells; periodic in [`GRAIN_CELLS`]): its value in [0, 1]
/// and its gradient per cell (smoothstep-interpolated lattice values, as `nuts.wgsl`'s
/// `noise3`).
pub fn grain_noise(p: [f64; 3]) -> (f64, [f64; 3]) {
    let i = p.map(|v| v.floor());
    let f: [f64; 3] = std::array::from_fn(|k| p[k] - i[k]);
    let w = f.map(|x| x * x * (3.0 - 2.0 * x));
    let dw = f.map(|x| 6.0 * x * (1.0 - x));
    let (x, y, z) = (i[0] as i64, i[1] as i64, i[2] as i64);
    let c = |a: i64, b: i64, d: i64| lattice(x + a, y + b, z + d);
    let (a, b, cc, d) = (c(0, 0, 0), c(1, 0, 0), c(0, 1, 0), c(1, 1, 0));
    let (e, g, h, k) = (c(0, 0, 1), c(1, 0, 1), c(0, 1, 1), c(1, 1, 1));
    let k1 = b - a;
    let k2 = cc - a;
    let k3 = e - a;
    let k4 = a - b - cc + d;
    let k5 = a - cc - e + h;
    let k6 = a - b - e + g;
    let k7 = -a + b + cc - d + e - g - h + k;
    let v = a
        + k1 * w[0]
        + k2 * w[1]
        + k3 * w[2]
        + k4 * w[0] * w[1]
        + k5 * w[1] * w[2]
        + k6 * w[2] * w[0]
        + k7 * w[0] * w[1] * w[2];
    let grad = [
        dw[0] * (k1 + k4 * w[1] + k6 * w[2] + k7 * w[1] * w[2]),
        dw[1] * (k2 + k5 * w[2] + k4 * w[0] + k7 * w[2] * w[0]),
        dw[2] * (k3 + k6 * w[0] + k5 * w[1] + k7 * w[0] * w[1]),
    ];
    (v, grad)
}

/// The grain texture's texels, [`GRAIN_SIZE`]³ `Rgba8Snorm` (x fastest): at each texel's
/// centre the noise as `2v − 1` and its gradient over [`GRAIN_GRAD`]. Made once.
pub fn grain_texels() -> &'static [u8] {
    static TEXELS: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
    TEXELS.get_or_init(|| {
        let n = GRAIN_SIZE;
        let snorm = |v: f64| ((v.clamp(-1.0, 1.0) * 127.0).round() as i8) as u8;
        let mut out = Vec::with_capacity(n * n * n * 4);
        for z in 0..n {
            for y in 0..n {
                for x in 0..n {
                    let at = |t: usize| (t as f64 + 0.5) * GRAIN_CELLS as f64 / n as f64;
                    let (v, g) = grain_noise([at(x), at(y), at(z)]);
                    out.extend_from_slice(&[
                        snorm(2.0 * v - 1.0),
                        snorm(g[0] / GRAIN_GRAD),
                        snorm(g[1] / GRAIN_GRAD),
                        snorm(g[2] / GRAIN_GRAD),
                    ]);
                }
            }
        }
        out
    })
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

    /// `nuts.wgsl`'s fillet of the letters' rims and floors (`R_LETTER`), checked against the
    /// shader source.
    const R_LETTER: f64 = 0.006;

    #[test]
    fn r_letter_is_the_shaders() {
        assert!(include_str!("nuts.wgsl").contains("const R_LETTER: f32 = 0.006;"));
    }

    /// Review round 6 (ruling R6-E1): the grain texture repeats seamlessly (its noise is
    /// periodic in [`GRAIN_CELLS`]), is the noise at its texels, and its noise's mean square
    /// gradient along a surface (two components, as trilinear filtering gives it between the
    /// texels) is the shader's `NOISE_SLOPE2`, which turns the grain's faded slopes into the
    /// highlight's roughness, so a face keeps its tone at every size.
    #[test]
    fn the_grain_texture_is_the_shaders_noise() {
        let n = GRAIN_CELLS as f64;
        for p in [[0.3, 1.7, 2.2], [5.5, 0.1, 31.9], [12.25, 7.75, 3.5]] {
            let (a, ga) = grain_noise(p);
            let (b, gb) = grain_noise([p[0] + n, p[1] - n, p[2] + 2.0 * n]);
            assert!((a - b).abs() < 1e-12 && (0..3).all(|k| (ga[k] - gb[k]).abs() < 1e-12));
        }
        let t = grain_texels();
        assert_eq!(t.len(), GRAIN_SIZE.pow(3) * 4);
        let texel = |x: usize, y: usize, z: usize| {
            let at = 4
                * (x % GRAIN_SIZE + GRAIN_SIZE * (y % GRAIN_SIZE + GRAIN_SIZE * (z % GRAIN_SIZE)));
            [0, 1, 2, 3].map(|k| f64::from(t[at + k] as i8) / 127.0)
        };
        let (v, g) = grain_noise([2.25, 3.75, 0.25]);
        let c = texel(4, 7, 0);
        assert!((c[0] - (2.0 * v - 1.0)).abs() < 0.01, "{c:?} {v}");
        assert!((c[1] * GRAIN_GRAD - g[0]).abs() < 0.03, "{c:?} {g:?}");
        // Trilinear between texels, at points spread over the tile.
        let mut sum = 0.0;
        let mut mean = 0.0;
        let count = 20_000;
        let mut seed = 0x1234_5678u32;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            f64::from(seed) / f64::from(u32::MAX) * GRAIN_SIZE as f64
        };
        for _ in 0..count {
            let p = [rnd(), rnd(), rnd()].map(|v| v - 0.5);
            let i = p.map(|v| v.floor());
            let f: [f64; 3] = std::array::from_fn(|k| p[k] - i[k]);
            let i = i.map(|v| v.rem_euclid(GRAIN_SIZE as f64) as usize);
            let mut s = [0.0; 4];
            for corner in 0..8 {
                let (a, b, cc) = (corner & 1, (corner >> 1) & 1, corner >> 2);
                let w = [a, b, cc]
                    .iter()
                    .enumerate()
                    .map(|(k, &o)| if o == 1 { f[k] } else { 1.0 - f[k] })
                    .product::<f64>();
                let c = texel(i[0] + a, i[1] + b, i[2] + cc);
                for k in 0..4 {
                    s[k] += w * c[k];
                }
            }
            mean += 0.5 + 0.5 * s[0];
            let g = [s[1], s[2], s[3]].map(|v| v * GRAIN_GRAD);
            sum += (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]) * 2.0 / 3.0;
        }
        let slope2 = sum / f64::from(count);
        let mean = mean / f64::from(count);
        eprintln!("grain: mean {mean:.4}, mean square slope along a surface {slope2:.4}");
        assert!((mean - 0.5).abs() < 0.01, "{mean}");
        let want = shader_const("NOISE_SLOPE2");
        assert!(
            (slope2 / want - 1.0).abs() < 0.05,
            "{slope2} against {want}"
        );
    }

    /// A fillet constant `const NAME: f32 = v;` from `nuts.wgsl`.
    fn shader_const(name: &str) -> f64 {
        let src = include_str!("nuts.wgsl");
        let at = src.find(&format!("const {name}: f32 = ")).expect(name);
        let rest = &src[at..];
        let v = &rest[rest.find("= ").unwrap() + 2..rest.find(';').unwrap()];
        v.parse().expect(name)
    }

    /// The painting's luma at screen units `(x, y)` (its 8-bit display value).
    fn painted_luma(pic: &crate::picture::Picture, x: f64, y: f64) -> f64 {
        let col = (x.floor().max(0.0) as usize).min(pic.width - 1);
        let row = ((y / 0.6).floor().max(0.0) as usize).min(pic.height - 1);
        let [r, g, b] = pic.palette[usize::from(pic.pixels[row * pic.width + col])]
            .map(|v| f64::from(crate::fade::widen(v)));
        0.299 * r + 0.587 * g + 0.114 * b
    }

    /// A point on face `index` at `u` along it from its middle, `z` up the axis, on the face's
    /// plane.
    fn on_face(index: usize, u: f64, z: f64) -> [f64; 3] {
        face_point(index, u, z, 0.0)
    }

    /// The chamfer arc painted on the CREW nut's E W face (review round 5: "the fillet on the
    /// original is much smaller"): up each line of the face from z = 0.25 (above the letters)
    /// the light face gives way to the dark chamfer where the luma first stays under 3/4 of the
    /// face's for three steps. Its dip below the end face, painting against the model's
    /// `(√(1 + u²) − TOP_RADIUS) / tan 60°`: measured 0.019–0.027 in the face's middle, 0.06–0.09
    /// toward its corners, rms 0.010 from the model; round 4's radius (0.900) was 0.058 in the
    /// middle and 0.036 rms off.
    #[test]
    fn the_chamfer_is_the_paintings() {
        let pic = crate::picture::endlogo().unwrap();
        let crew = poses()[0];
        let half = HEIGHT / 2.0;
        let dip = |top: f64, u: f64| (1f64.hypot(u) - top).max(0.0) / CHAMFER_SLOPE;
        let (mut sq, mut sq_old, mut n) = (0.0, 0.0, 0.0);
        for k in -8..=10 {
            let u = 0.05 * f64::from(k);
            let zs: Vec<f64> = (0..=280)
                .map(|i| 0.25 + 0.14 * f64::from(i) / 280.0)
                .collect();
            let v: Vec<f64> = zs
                .iter()
                .map(|&z| {
                    let (x, y) = project(crew.world(on_face(4, u, z)));
                    painted_luma(&pic, x, y)
                })
                .collect();
            let mut base = v[..30].to_vec();
            base.sort_by(f64::total_cmp);
            let threshold = 0.75 * base[15];
            let i = (30..v.len() - 3)
                .find(|&i| v[i..i + 3].iter().all(|&l| l < threshold))
                .expect("an edge");
            let painted = half - zs[i];
            eprintln!(
                "u {u:+.2}: painted dip {painted:.3}, model {:.3} (round 4: {:.3})",
                dip(TOP_RADIUS, u),
                dip(0.900_231, u)
            );
            sq += (painted - dip(TOP_RADIUS, u)).powi(2);
            sq_old += (painted - dip(0.900_231, u)).powi(2);
            n += 1.0;
            if u.abs() < 0.11 {
                assert!(
                    (painted - dip(TOP_RADIUS, u)).abs() < 0.015,
                    "u {u}: painted {painted}"
                );
            }
        }
        let (rms, rms_old) = ((sq / n).sqrt(), (sq_old / n).sqrt());
        eprintln!("rms {rms:.4} (round 4: {rms_old:.4})");
        assert!(rms < 0.012, "{rms}");
        assert!(
            rms_old > 0.025,
            "the measure tells the two apart: {rms_old}"
        );
    }

    /// The fillets against the painting, whose edges are sharp to its pixel: across the CREW
    /// nut's C R | E W corner the luma steps from 10 % to 90 % within 0.010–0.021 apothems (one
    /// or two pixels; one is 0.0101 apothems there). Each of `nuts.wgsl`'s blends rounds a band
    /// `k / sin(φ/2)` wide for planes φ apart: the hex's corners (60°), side face to chamfer
    /// (60°), chamfer to end face (30°), countersink to end face (45°), the letters' walls (90°).
    /// Each band is at most one painted pixel, and at least 0.004 apothems (3.6 pixels at 4K on
    /// the CREW nut, so a fillet is drawn, not aliased). Round 4's were 0.040, 0.024, 0.046, 0.021
    /// and 0.008.
    #[test]
    fn the_fillets_are_the_paintings() {
        let pic = crate::picture::endlogo().unwrap();
        let crew = poses()[0];
        let pixel = CREW_FIT.d / FOCAL;
        let lim = (PI / 6.0).tan();
        for z in [-0.1, 0.0] {
            let at = |s: f64| {
                let q = if s < 0.0 {
                    on_face(3, lim + s, z)
                } else {
                    on_face(4, -lim + s, z)
                };
                let (x, y) = project(crew.world(q));
                painted_luma(&pic, x, y)
            };
            let ss: Vec<f64> = (0..=200).map(|i| -0.1 + 0.001 * f64::from(i)).collect();
            let v: Vec<f64> = ss.iter().map(|&s| at(s)).collect();
            let a = v[..30].iter().sum::<f64>() / 30.0;
            let b = v[v.len() - 30..].iter().sum::<f64>() / 30.0;
            let (lo, hi) = (a + 0.1 * (b - a), a + 0.9 * (b - a));
            let i10 = v.iter().rposition(|&l| l <= lo).unwrap();
            let i90 = i10 + v[i10..].iter().position(|&l| l >= hi).unwrap();
            let width = ss[i90] - ss[i10];
            eprintln!("painted corner at z {z}: {a:.0} → {b:.0} over {width:.3} apothems");
            assert!(width <= 2.0 * pixel + 1e-9, "z {z}: {width}");
        }
        let deg = |d: f64| (d.to_radians() / 2.0).sin();
        for (name, k, angle) in [
            ("corner", "R_CORNER", 60.0),
            ("face to chamfer", "R_CHAMFER", 60.0),
            ("chamfer to end face", "R_CHAMFER", 30.0),
            ("bore rim", "R_BORE", 45.0),
            ("letters", "R_LETTER", 90.0),
        ] {
            let band = shader_const(k) / deg(angle);
            eprintln!(
                "{name}: {band:.4} apothems ({:.2} painted pixels)",
                band / pixel
            );
            assert!((0.004..=pixel).contains(&band), "{name}: {band}");
        }
    }

    fn smax(a: f64, b: f64, k: f64) -> f64 {
        let h = (k - (a - b).abs()).max(0.0) / k;
        a.max(b) + h * h * k * 0.25
    }

    fn smin(a: f64, b: f64, k: f64) -> f64 {
        let h = (k - (a - b).abs()).max(0.0) / k;
        a.min(b) - h * h * k * 0.25
    }

    /// How deep the engraved surface lies below the face at `(s, z)`: `nut_map`'s carve
    /// (`smax(face, smin(−g, face + depth))`, both with `R_LETTER`) solved along the face's
    /// normal, the face itself flat.
    fn engraved_depth(pieces: &[Piece], s: f64, z: f64) -> f64 {
        let g = letters_distance(pieces, s, z);
        let d = |t: f64| smax(-t, smin(-g, ENGRAVE_DEPTH - t, R_LETTER), R_LETTER);
        let (mut lo, mut hi) = (-0.01, 2.0 * ENGRAVE_DEPTH);
        for _ in 0..60 {
            let m = (lo + hi) / 2.0;
            if d(m) > 0.0 {
                lo = m;
            } else {
                hi = m;
            }
        }
        lo
    }

    /// Review round 4: the U's stems abutted its bowl, so the letters' distance was 0 along the
    /// joint and the floor's fillet cut a groove across each stem. A line across the joint, at
    /// the middle of each stem, lies on a flat floor: within a thousandth of the fillet.
    #[test]
    fn the_floor_is_flat_across_the_u_joints() {
        let face = &FACES[2];
        let pieces = face_pieces(face);
        let u = face.letters[1];
        assert_eq!(u.ch, 'U');
        let half = advance('U') / 2.0;
        let cy = -0.5 + half;
        for side in [-1.0, 1.0] {
            let s = u.s + u.cap * side * (half - STROKE / 2.0);
            for k in -20..=20 {
                let z = u.z + u.cap * (cy + 0.15 * f64::from(k) / 20.0);
                let t = engraved_depth(&pieces, s, z);
                assert!(
                    (t - ENGRAVE_DEPTH).abs() < 1e-3 * R_LETTER,
                    "side {side}, z {z:.4}: floor at {t:.5}, not {ENGRAVE_DEPTH}"
                );
            }
        }
    }

    /// The letters' distance bound against the true depth inside each letter (the distance to
    /// its outline on a 120 × 120 raster of its cell): at least half of it wherever the depth
    /// is past two fillets. A bound far under the depth inside a letter, as along the joints
    /// where two pieces only touched (the U's stems and bowl, the R's bars and bowl) or met at a
    /// sharp notch (the W's strokes), is a groove under the floor's fillet and a false
    /// occluder for the soft shadow. Measured (the raster's step blurs the depth a little):
    /// C 1.02, E 0.73, F 0.61, T 0.74, and with their bridges R 0.54, U 0.79, W 0.73; without
    /// the bridges R 0.01, U 0.01, W 0.24.
    #[test]
    fn the_letters_distance_is_tight_inside() {
        for face in &FACES {
            let pieces = face_pieces(face);
            for l in &face.letters {
                let n = 120usize;
                let span = 0.84 * l.cap;
                let at = |k: usize| {
                    let (i, j) = (k % n, k / n);
                    (
                        l.s + span * ((i as f64 + 0.5) / n as f64 - 0.5),
                        l.z + span * ((j as f64 + 0.5) / n as f64 - 0.5),
                    )
                };
                let inside: Vec<bool> = (0..n * n)
                    .map(|k| {
                        let (s, z) = at(k);
                        letters_distance(&pieces, s, z) < 0.0
                    })
                    .collect();
                let rim: Vec<(f64, f64)> = (0..n * n)
                    .filter(|&k| {
                        let (i, j) = (k % n, k / n);
                        inside[k]
                            && (i == 0
                                || j == 0
                                || i == n - 1
                                || j == n - 1
                                || !inside[k - 1]
                                || !inside[k + 1]
                                || !inside[k - n]
                                || !inside[k + n])
                    })
                    .map(at)
                    .collect();
                let mut worst = f64::MAX;
                for k in (0..n * n).filter(|&k| inside[k]) {
                    let (s, z) = at(k);
                    let depth = rim
                        .iter()
                        .map(|&(a, b)| (a - s).hypot(b - z))
                        .fold(f64::MAX, f64::min);
                    if depth > 2.0 * R_LETTER {
                        worst = worst.min(-letters_distance(&pieces, s, z) / depth);
                    }
                }
                eprintln!(
                    "{} on nut {}: bound/depth at least {worst:.3}",
                    l.ch, face.nut
                );
                assert!(worst >= 0.5, "{} on nut {}: {worst:.3}", l.ch, face.nut);
            }
        }
    }

    /// The bridges over the joints change no letter's outline: every point of a bridge is in
    /// the outline's pieces.
    #[test]
    fn the_bridges_keep_the_outlines() {
        for ch in "CREWFUT".chars() {
            let outline = outline(ch);
            for b in bridges(ch) {
                let mut inside = 0;
                for i in 0..300 {
                    for j in 0..300 {
                        let x = -0.7 + 1.4 * f64::from(i) / 299.0;
                        let y = -0.6 + 1.2 * f64::from(j) / 299.0;
                        if b.distance(x, y) < 0.0 {
                            inside += 1;
                            let d = letters_distance(&outline, x, y);
                            assert!(d < 1e-9, "{ch}: a bridge outside at {x} {y} ({d})");
                        }
                    }
                }
                assert!(inside > 50, "{ch}: a bridge of {inside} samples");
            }
        }
    }

    /// The camera passes through the fitted pose at the middle of the hold, exactly.
    #[test]
    fn the_camera_passes_through_the_fit() {
        let c = Camera::at(FIT_TICK);
        let fit = Camera::fitted();
        for i in 0..3 {
            assert!(c.eye[i].abs() < 1e-12, "{:?}", c.eye);
            for j in 0..3 {
                assert!((c.r[i][j] - fit.r[i][j]).abs() < 1e-12, "{:?}", c.r);
            }
        }
        let q = [0.3, -0.4, 0.2];
        let p = poses()[0].world(q);
        let (a, b) = (c.project(p), project(p));
        assert!((a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    }

    /// The camera's eye and axes as one vector, for differencing.
    fn camera_state(t: f64) -> [f64; 12] {
        let c = Camera::at(t);
        std::array::from_fn(|i| {
            if i < 3 {
                c.eye[i]
            } else {
                c.r[(i - 3) / 3][(i - 3) % 3]
            }
        })
    }

    /// A slow, smooth, continuous move through the whole part: the position and its velocity
    /// change by small steps tick to tick (no jump, no kink), the camera never stops between
    /// the white (tick 47) and the black (606), and it is fastest in the hold.
    #[test]
    fn the_camera_moves_smoothly() {
        let h = 0.05;
        let vel = |t: f64| -> [f64; 12] {
            let (a, b) = (camera_state(t + h), camera_state(t - h));
            std::array::from_fn(|i| (a[i] - b[i]) / (2.0 * h))
        };
        let norm = |v: &[f64]| v[..3].iter().map(|x| x * x).sum::<f64>().sqrt();
        let (mut fastest, mut slowest) = (0.0f64, f64::MAX);
        let mut last_p = camera_state(-20.0);
        let mut last_v = vel(-20.0);
        let mut k = -20.0;
        while k <= 640.0 {
            let p = camera_state(k);
            let v = vel(k);
            for i in 0..12 {
                assert!((p[i] - last_p[i]).abs() < 2e-3, "a jump at tick {k}");
                assert!((v[i] - last_v[i]).abs() < 2e-5, "a kink at tick {k}");
            }
            if (47.0..=606.0).contains(&k) {
                fastest = fastest.max(norm(&v));
                slowest = slowest.min(norm(&v));
            }
            (last_p, last_v) = (p, v);
            k += 0.5;
        }
        eprintln!("the eye moves {slowest:.5} to {fastest:.5} apothems a tick");
        assert!(slowest > 0.25 * fastest, "{slowest} against {fastest}");
        assert!(fastest < 4e-3, "{fastest}");
        // A pure function of the tick.
        assert_eq!(Camera::at(123.25), Camera::at(123.25));
    }

    /// The output's extent in screen units `(left, right, top, bottom)` at aspect `w : h`, by
    /// the picture's framing rule.
    fn frame_extent(w: u32, h: u32) -> (f64, f64, f64, f64) {
        let (w, h) = (w * 120, h * 120);
        let v = crate::pass::transform(
            crate::timeline::Kind::End,
            &srr_core::Framing {
                width: w,
                height: h,
            },
            srr_core::Style::Smooth,
        );
        let (x0, y0) = (f64::from(v[2]), f64::from(v[3]));
        (
            x0,
            x0 + f64::from(v[0]) * f64::from(w),
            y0,
            y0 + f64::from(v[1]) * f64::from(h),
        )
    }

    /// Both nuts stay inside the frame along the whole path, in every shape: by at least a
    /// fiftieth of the frame's width or height on each side, or, on a side where the fitted
    /// pose itself comes closer (the framing rule crops the picture to its painted width,
    /// 12–306, in a frame narrower than 294 : 240, and the fitted FUTURE nut reaches 307.9),
    /// never closer than the fitted pose does there. Tested on the projected outline (the hull
    /// of the end circles, the chamfer arcs and the corners) every half tick.
    #[test]
    fn the_nuts_stay_in_frame() {
        let fit = extent(&Camera::fitted());
        let margins = |e: (f64, f64, f64, f64), f: (f64, f64, f64, f64)| {
            [e.0 - f.0, f.1 - e.1, e.2 - f.2, f.3 - e.3]
        };
        for (w, h) in [(16, 9), (9, 16), (4, 3), (1, 1), (21, 9)] {
            let f = frame_extent(w, h);
            let need: Vec<f64> = margins(fit, f)
                .iter()
                .enumerate()
                .map(|(i, &m)| {
                    let span = if i < 2 { f.1 - f.0 } else { f.3 - f.2 };
                    m.min(span / 50.0)
                })
                .collect();
            let mut worst = [f64::MAX; 4];
            for k in 0..=1214 {
                let m = margins(extent(&Camera::at(f64::from(k) / 2.0)), f);
                for i in 0..4 {
                    worst[i] = worst[i].min(m[i]);
                }
            }
            eprintln!(
                "{w}:{h}: margins (left, right, top, bottom) at the fit {:.2?}, worst {:.2?}",
                margins(fit, f),
                worst
            );
            for i in 0..4 {
                assert!(worst[i] >= need[i] - 1e-6, "{w}:{h} side {i}: {}", worst[i]);
            }
        }
    }

    /// The parallax is plain: over the part the FUTURE nut's centre slides against the CREW
    /// nut's by a few percent of the 16:9 frame's width (427 screen units), and both nuts turn.
    #[test]
    fn the_nuts_slide_against_each_other() {
        let sep = |t: f64| {
            let c = Camera::at(t);
            let [a, b] = poses().map(|p| c.project(p.world([0.0; 3])));
            (b.0 - a.0, b.1 - a.1)
        };
        let (a, b) = (sep(47.0), sep(606.0));
        let slide = (b.0 - a.0).hypot(b.1 - a.1);
        let width = {
            let f = frame_extent(16, 9);
            f.1 - f.0
        };
        eprintln!(
            "FUTURE against CREW: {slide:.1} units, {:.1} % of the 16:9 width",
            100.0 * slide / width
        );
        assert!((0.015..0.05).contains(&(slide / width)), "{slide}");
    }

    #[test]
    fn the_shader_has_room_for_the_lamps() {
        let src = include_str!("nuts.wgsl");
        let n = LAMPS.len();
        assert!(src.contains(&format!("const N_LAMPS: i32 = {n};")));
        assert!(src.contains(&format!("lamps: array<vec4<f32>, {}>,", 4 * n)));
    }

    /// Where the floor of lamp `lamp`'s face reflects it most, seen from `eye`: the face point
    /// `(s, z)` of the least lobe offset (in σ) within 0.4 × 0.3 apothems of the painted
    /// streak, and that offset.
    fn streak_centre(lamp: &Lamp, f: &LampFrame, eye: [f64; 3]) -> (f64, f64, f64) {
        let k = |s: f64, z: f64| {
            let (x, y) = lamp.offset(f, eye, lamp.face, s, z).expect("in front");
            (x / f.sigma_along).powi(2) + (y / f.sigma_across).powi(2)
        };
        let (mut best, mut bs, mut bz) = (f64::MAX, 0.0, 0.0);
        for j in 0..=120 {
            for i in 0..=160 {
                let s = lamp.s - 0.4 + 0.8 * f64::from(i) / 160.0;
                let z = lamp.z - 0.3 + 0.6 * f64::from(j) / 120.0;
                let v = k(s, z);
                if v < best {
                    (best, bs, bz) = (v, s, z);
                }
            }
        }
        (bs, bz, best.sqrt())
    }

    /// The ticks the lamps' tests follow the camera through.
    const PATH_TICKS: [f64; 7] = [0.0, 100.0, 200.0, FIT_TICK, 450.0, 542.0, 607.0];

    /// The share of lamp `lamp`'s lobe, as its face's floor sees it from `eye`, that falls on
    /// the letters (inside them by more than their fillets): the streak's weight on a 141 × 101
    /// grid of the face about the painted streak.
    fn on_letters(lamp: &Lamp, f: &LampFrame, eye: [f64; 3]) -> f64 {
        let pieces = face_pieces(&FACES[lamp.face]);
        let mut on = 0.0;
        for j in 0..=100 {
            for i in 0..=140 {
                let s = lamp.s - 0.5 + f64::from(i) / 140.0;
                let z = lamp.z - 0.35 + 0.7 * f64::from(j) / 100.0;
                if letters_distance(&pieces, s, z) < -0.012 {
                    let (x, y) = lamp.offset(f, eye, lamp.face, s, z).expect("in front");
                    on +=
                        (-0.5 * ((x / f.sigma_along).powi(2) + (y / f.sigma_across).powi(2))).exp();
                }
            }
        }
        on
    }

    /// Review round 6: the lamps stay in the world and the streaks glide over their letters as
    /// the camera moves. Along the path each streak's centre glides (by at least 0.03 apothems
    /// and at most 0.15) and stays on its letter: the lobe's weight on the letters stays at
    /// least 40 % of what it is at the fit, where the streak is the painted one. Measured: the
    /// glides 0.050–0.095 apothems, the weight kept 0.58 (the W's stroke, which the camera's
    /// sideways move crosses) to 1.00. A lamp at infinity would glide 0.8–1.0 apothems and
    /// leave every letter; one an apothem off its face, 0.22–0.41, keeping 0–73 %.
    #[test]
    fn each_streak_stays_on_its_letter() {
        for (k, lamp) in LAMPS.iter().enumerate() {
            let f = lamp.frame();
            let centres: Vec<(f64, f64, f64)> = PATH_TICKS
                .iter()
                .map(|&t| streak_centre(lamp, &f, Camera::at(t).eye))
                .collect();
            let at_fit = centres[3];
            assert!(
                (at_fit.0 - lamp.s).abs() < 0.006 && (at_fit.1 - lamp.z).abs() < 0.006,
                "lamp {k} at the fit: {at_fit:?}"
            );
            let first = centres[0];
            let last = centres[centres.len() - 1];
            let drift = (last.0 - first.0).hypot(last.1 - first.1);
            let fit = on_letters(lamp, &f, [0.0; 3]);
            let kept = PATH_TICKS
                .iter()
                .map(|&t| on_letters(lamp, &f, Camera::at(t).eye) / fit)
                .fold(f64::MAX, f64::min);
            eprintln!(
                "lamp {k}: from ({:+.3},{:+.3}) to ({:+.3},{:+.3}), {drift:.3} apothems; on its letter at least {kept:.2} of the fit's",
                first.0, first.1, last.0, last.1
            );
            assert!((0.03..0.15).contains(&drift), "lamp {k}: {drift}");
            assert!(kept >= 0.4, "lamp {k} leaves its letter: {kept}");
            for c in &centres {
                assert!(c.2 < 0.5, "lamp {k}: the floor never reflects it ({})", c.2);
            }
        }
    }

    /// Each lamp lights only its own face: along the camera's path, every other lettered
    /// face's letters see the lamp at least four σ off the lobe's centre (in σ along and across:
    /// its core under e⁻⁸ of the peak there, its glow under a fifth of its own).
    #[test]
    fn each_lamp_lights_its_own_face() {
        let lim = (PI / 6.0).tan();
        for (k, lamp) in LAMPS.iter().enumerate() {
            let f = lamp.frame();
            let mut nearest = (f64::MAX, 0, 0.0);
            for &t in &PATH_TICKS {
                let eye = Camera::at(t).eye;
                for face in (0..FACES.len()).filter(|&i| i != lamp.face) {
                    let pieces = face_pieces(&FACES[face]);
                    for j in 0..=60 {
                        let z = -HEIGHT / 2.0 + HEIGHT * f64::from(j) / 60.0;
                        for i in 0..=80 {
                            let s = -lim + 2.0 * lim * f64::from(i) / 80.0;
                            if letters_distance(&pieces, s, z) > 0.0 {
                                continue;
                            }
                            let Some((x, y)) = lamp.offset(&f, eye, face, s, z) else {
                                continue;
                            };
                            let d = (x / f.sigma_along).hypot(y / f.sigma_across);
                            if d < nearest.0 {
                                nearest = (d, face, t);
                            }
                        }
                    }
                }
            }
            if nearest.0 < f64::MAX {
                eprintln!(
                    "lamp {k}: the nearest other letters (face {} at tick {}) {:.1} σ off",
                    nearest.1, nearest.2, nearest.0
                );
            } else {
                eprintln!("lamp {k}: no other letters' floor faces it");
            }
            assert!(nearest.0 > 4.0, "lamp {k}: {nearest:?}");
        }
    }

    /// A lamp's frame carries its streak to the floor: from the fitted camera, stepping σ
    /// along the streak's direction on the face moves the lobe's offset by σ_along along
    /// `along`, and stepping σ across moves it by σ_across across it.
    #[test]
    fn a_lamps_lobe_is_its_streak() {
        for lamp in &LAMPS {
            let f = lamp.frame();
            let (ca, sa) = (lamp.axis.to_radians().cos(), lamp.axis.to_radians().sin());
            let fit = [0.0; 3];
            let a = lamp
                .offset(
                    &f,
                    fit,
                    lamp.face,
                    lamp.s + lamp.along * ca,
                    lamp.z + lamp.along * sa,
                )
                .unwrap();
            let c = lamp
                .offset(
                    &f,
                    fit,
                    lamp.face,
                    lamp.s - lamp.across * sa,
                    lamp.z + lamp.across * ca,
                )
                .unwrap();
            let o = lamp.offset(&f, fit, lamp.face, lamp.s, lamp.z).unwrap();
            assert!(o.0.abs() < 1e-12 && o.1.abs() < 1e-12);
            assert!((a.0.abs() / f.sigma_along - 1.0).abs() < 0.05, "{a:?}");
            assert!((c.1.abs() / f.sigma_across - 1.0).abs() < 0.05, "{c:?}");
            assert!(a.1.abs() < 0.2 * f.sigma_along);
        }
    }
}
