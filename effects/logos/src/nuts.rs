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

/// The hold (ticks): the key light sweeps from −[`SWEEP_DEG`] to +[`SWEEP_DEG`] in azimuth
/// over it, eased; before it, during the fade-in, it rests at −; after it, at +.
pub const SWEEP: (f64, f64) = (175.0, 542.0);
pub const SWEEP_DEG: f64 = 15.0;

/// The key light's azimuth offset in degrees at tick `t`.
pub fn sweep_deg(t: f64) -> f64 {
    let x = ((t - SWEEP.0) / (SWEEP.1 - SWEEP.0)).clamp(0.0, 1.0);
    SWEEP_DEG * (2.0 * x * x * (3.0 - 2.0 * x) - 1.0)
}

/// The key light's direction (toward the light) at the sweep's centre: from the right, a
/// little in front and a little below, so the faces read as in the painting: brightest the
/// CREW nut's front-right face (E W), then R E, T U and the lower chamfers; the C R face, F U
/// and the CREW nut's end face and upper chamfer (which it only grazes) in the blue fill. Review
/// round 5 (ruling R5-E1) lowered it from `[0.9, 0.18, 0.4]`, which lit the CREW end face almost
/// like the side faces where the painting has it dark navy (fitted with `nuts.wgsl`'s lights to
/// the painting's faces, `the_faces_take_the_paintings_tones`).
pub const KEY: [f64; 3] = [0.92, -0.2, 0.38];

/// The key light's unit direction at tick `t`: [`KEY`] turned about the world's vertical.
pub fn key_light(t: f64) -> [f64; 3] {
    let a = sweep_deg(t).to_radians();
    let (c, s) = (a.cos(), a.sin());
    let k = KEY;
    let v = [c * k[0] + s * k[2], k[1], -s * k[0] + c * k[2]];
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|x| x / l)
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

/// How far the lamps turn with the key light's sweep: a twentieth, ±0.75°, so each streak
/// glides a little over its face during the hold (`each_lamp_lights_its_own_face`) instead of
/// leaving it.
pub const LAMP_TURN: f64 = 0.05;

/// A lamp's lobe in the world at a tick: its axis (unit), the unit direction (perpendicular to
/// it) in which the streak runs, and the lobe's angular σ along and across it (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LampFrame {
    pub axis: [f64; 3],
    pub along: [f64; 3],
    pub sigma_along: f64,
    pub sigma_across: f64,
}

impl Lamp {
    /// The lamp's direction (unit, world) at tick `t`: the reflection, off its face's flat
    /// floor, of the view ray through its streak's centre, turned about the vertical by
    /// [`LAMP_TURN`] of the key light's sweep.
    pub fn direction(&self, t: f64) -> [f64; 3] {
        turn(floor_reflection(self.face, self.s, self.z), t)
    }

    /// The lamp's lobe at tick `t`: shaped so that the floor reflects it as the streak. The
    /// reflection's rate of turn along the streak's direction on the face and across it
    /// (finite differences) carry the streak's σ on the face to angles.
    pub fn frame(&self, t: f64) -> LampFrame {
        let r0 = floor_reflection(self.face, self.s, self.z);
        let (ca, sa) = (self.axis.to_radians().cos(), self.axis.to_radians().sin());
        let e = 1e-4;
        let rate = |ds: f64, dz: f64| {
            let a = floor_reflection(self.face, self.s + e * ds, self.z + e * dz);
            let b = floor_reflection(self.face, self.s - e * ds, self.z - e * dz);
            std::array::from_fn::<f64, 3, _>(|i| (a[i] - b[i]) / (2.0 * e))
        };
        let ta = rate(ca, sa);
        let tc = rate(-sa, ca);
        // The along direction, perpendicular to the axis; across, perpendicular to both.
        let along = normalize(sub(ta, scale(r0, dot(ta, r0))));
        let across = cross(r0, along);
        LampFrame {
            axis: turn(r0, t),
            along: turn(along, t),
            sigma_along: self.along * dot(ta, along).abs(),
            sigma_across: self.across * dot(tc, across).abs(),
        }
    }
}

/// The reflection, off lettered face `face`'s flat floor at `(s, z)`, of the view ray there.
fn floor_reflection(face: usize, s: f64, z: f64) -> [f64; 3] {
    let face = &FACES[face];
    let pose = poses()[face.nut];
    let p = pose.world(face_point(face.index, s, z, ENGRAVE_DEPTH));
    let a = PI / 3.0 * face.index as f64;
    let n = pose.world([a.cos(), a.sin(), 0.0]);
    let o = pose.world([0.0, 0.0, 0.0]);
    let n = normalize(sub(n, o));
    let d = normalize(p);
    sub(d, scale(n, 2.0 * dot(d, n)))
}

/// `v` turned about the vertical by [`LAMP_TURN`] of the key light's sweep at tick `t`.
fn turn(v: [f64; 3], t: f64) -> [f64; 3] {
    let a = (LAMP_TURN * sweep_deg(t)).to_radians();
    let (c, s) = (a.cos(), a.sin());
    [c * v[0] + s * v[2], v[1], -s * v[0] + c * v[2]]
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

    #[test]
    fn the_shader_has_room_for_the_lamps() {
        let src = include_str!("nuts.wgsl");
        let n = LAMPS.len();
        assert!(src.contains(&format!("const N_LAMPS: i32 = {n};")));
        assert!(src.contains(&format!("lamps: array<vec4<f32>, {}>,", 3 * n)));
    }

    fn angle(a: [f64; 3], b: [f64; 3]) -> f64 {
        (a[0] * b[0] + a[1] * b[1] + a[2] * b[2])
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees()
    }

    /// Each lamp lights only its own face: over the sweep, every other lettered face's floor
    /// reflects directions at least four of the lobe's widest σ away from its axis (its core
    /// under e⁻⁸ of the peak there, its glow under a fifth of its own), and its own face's
    /// floor keeps reflecting the lamp's axis somewhere (the streak glides across the face, it
    /// does not leave it). The drift over the hold, measured: 0.10–0.42 apothems.
    #[test]
    fn each_lamp_lights_its_own_face() {
        let lim = (PI / 6.0).tan();
        let grid = |face: usize| -> Vec<(f64, f64, [f64; 3])> {
            let mut v = Vec::new();
            for j in 0..=48 {
                let z = -HEIGHT / 2.0 + HEIGHT * f64::from(j) / 48.0;
                for i in 0..=48 {
                    let s = -lim + 2.0 * lim * f64::from(i) / 48.0;
                    v.push((s, z, floor_reflection(face, s, z)));
                }
            }
            v
        };
        let grids: Vec<_> = (0..FACES.len()).map(grid).collect();
        for (k, lamp) in LAMPS.iter().enumerate() {
            let mut glow = Vec::new();
            let f = lamp.frame((SWEEP.0 + SWEEP.1) / 2.0);
            let widest = f.sigma_along.max(f.sigma_across).to_degrees();
            for t in [0.0, (SWEEP.0 + SWEEP.1) / 2.0, 700.0] {
                let d = lamp.direction(t);
                for (f, g) in grids.iter().enumerate() {
                    let (nearest, s, z) = g
                        .iter()
                        .map(|&(s, z, r)| (angle(r, d), s, z))
                        .fold((f64::MAX, 0.0, 0.0), |a, b| if b.0 < a.0 { b } else { a });
                    if f == lamp.face {
                        assert!(nearest < 0.2, "lamp {k} off its face at {t}: {nearest:.2}°");
                        glow.push((s, z));
                    } else {
                        assert!(
                            nearest > 4.0 * widest,
                            "lamp {k} reaches face {f}: {nearest:.2}° (σ {widest:.2}°)"
                        );
                    }
                }
            }
            let drift = (glow[2].0 - glow[0].0).hypot(glow[2].1 - glow[0].1);
            eprintln!(
                "lamp {k}: on its face at ({:+.2},{:+.2}), σ {:.2}° × {:.2}°, drifting {drift:.2} over the hold",
                glow[1].0,
                glow[1].1,
                f.sigma_along.to_degrees(),
                f.sigma_across.to_degrees()
            );
            assert!(drift < 0.5, "lamp {k}: {drift}");
        }
    }

    /// A lamp's frame carries its streak to the floor: stepping σ along the streak's direction
    /// on the face turns the floor's reflection by σ_along along the lobe's `along` axis, and
    /// stepping σ across turns it by σ_across across it.
    #[test]
    fn a_lamps_lobe_is_its_streak() {
        for lamp in &LAMPS {
            let f = lamp.frame((SWEEP.0 + SWEEP.1) / 2.0);
            let (ca, sa) = (lamp.axis.to_radians().cos(), lamp.axis.to_radians().sin());
            let a = floor_reflection(
                lamp.face,
                lamp.s + lamp.along * ca,
                lamp.z + lamp.along * sa,
            );
            let c = floor_reflection(
                lamp.face,
                lamp.s - lamp.across * sa,
                lamp.z + lamp.across * ca,
            );
            let across = cross(f.axis, f.along);
            assert!((dot(a, f.along).abs() / f.sigma_along - 1.0).abs() < 0.02);
            assert!((dot(c, across).abs() / f.sigma_across - 1.0).abs() < 0.05);
            assert!(dot(a, across).abs() < 0.2 * f.sigma_along);
        }
    }
}
