//! Smooth's fitted surface (spec §4.4, ruling MS2): a forward map F(u, v)
//! from the lettering's surface to the screen, in reference pixels (x right,
//! y down in rows), fitted to the three position lists.
//!
//! The lists are a sampled inverse map (screen pixel → texel cell). A
//! uniform bicubic B-spline, knots 2 × 2 over u ∈ [−60, 238], v ∈ [0, 31],
//! is fitted by least squares to every list pixel's centre at its cell's
//! centre, with a second-difference penalty (λ = 0.1) along both directions
//! that makes the map continue linearly where there is no data.
//!
//! Not adapted from the port: the port draws the lists. The definition is
//! the spec's, and was measured with a Python model of it.

use crate::data::{Data, WIDTH};

/// The fit's domain: u ∈ [U_MIN, U_MAX], v ∈ [0, V_MAX].
pub const U_MIN: f64 = -60.0;
pub const U_MAX: f64 = 238.0;
pub const V_MAX: f64 = 31.0;
/// Knot spacing in u and v.
pub const KNOT: f64 = 2.0;
/// Control points along u and v: `⌈range/2⌉ + 3`.
pub const NU: usize = 152;
pub const NV: usize = 19;
/// The second-difference penalty's weight.
pub const LAMBDA: f64 = 0.1;
/// The normal matrix's half-bandwidth with index `i·19 + j`: 3·19 + 3.
const BAND: usize = 3 * NV + 3;

/// The drawn mesh: u ∈ [MESH_U_MIN, MESH_U_MAX], v ∈ [0, 31], step 0.5.
pub const MESH_U_MIN: f64 = -30.0;
pub const MESH_U_MAX: f64 = 237.0;
pub const MESH_STEP: f64 = 0.5;
pub const MESH_NU: usize = 535;
pub const MESH_NV: usize = 63;

/// The far end's letter fade: weight 1 at u ≤ 224, 0 at u ≥ 237.
pub const FAR_FADE_START: f64 = 224.0;

/// A mesh vertex: its position in reference pixels (x, and y in rows) and
/// its surface coordinate (u, v).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
}

/// The fitted B-spline: control points for x and for y, index `i·19 + j`.
#[derive(Clone, Debug)]
pub struct Surface {
    cx: Vec<f64>,
    cy: Vec<f64>,
}

/// The uniform cubic B-spline basis at t, and its derivative in t.
fn basis(t: f64) -> ([f64; 4], [f64; 4]) {
    let s = 1.0 - t;
    (
        [
            s * s * s / 6.0,
            (3.0 * t * t * t - 6.0 * t * t + 4.0) / 6.0,
            (-3.0 * t * t * t + 3.0 * t * t + 3.0 * t + 1.0) / 6.0,
            t * t * t / 6.0,
        ],
        [
            -s * s / 2.0,
            (3.0 * t * t - 4.0 * t) / 2.0,
            (-3.0 * t * t + 2.0 * t + 1.0) / 2.0,
            t * t / 2.0,
        ],
    )
}

/// The basis span along one axis: the first control index and t, with the
/// index clamped to the last span (so t may exceed 1 only at the top end).
fn span(a: f64, last: usize) -> (usize, f64) {
    let i = (a.floor().max(0.0) as usize).min(last);
    (i, a - i as f64)
}

/// The 16 (control index, weight) pairs of F at (u, v), and the weights'
/// derivatives in u and in v.
fn weights(u: f64, v: f64) -> [(usize, f64, f64, f64); 16] {
    let (i, tu) = span((u - U_MIN) / KNOT, NU - 4);
    let (j, tv) = span(v / KNOT, NV - 4);
    let (bu, du) = basis(tu);
    let (bv, dv) = basis(tv);
    std::array::from_fn(|n| {
        let (p, q) = (n / 4, n % 4);
        (
            (i + p) * NV + j + q,
            bu[p] * bv[q],
            du[p] * bv[q] / KNOT,
            bu[p] * dv[q] / KNOT,
        )
    })
}

/// A list pixel's sample: its centre (x + 0.5, y + 0.5) at its cell's
/// centre (c + (2 − k)/3 + 1/6, r + 0.5).
pub fn samples(data: &Data) -> Vec<([f64; 2], [f64; 2])> {
    let mut out = Vec::with_capacity(data.lists.iter().map(Vec::len).sum());
    for (k, list) in data.lists.iter().enumerate() {
        for p in list {
            let o = usize::from(p.offset);
            out.push((
                [(o % WIDTH) as f64 + 0.5, (o / WIDTH) as f64 + 0.5],
                cell_centre(k, p.col, p.row),
            ));
        }
    }
    out
}

/// The centre of list k's cell at font column `col`, row `row` (spec §4.2):
/// the cell is u ∈ [c + (2 − k)/3, c + (3 − k)/3), v ∈ [r, r + 1).
pub fn cell_centre(k: usize, col: u8, row: u8) -> [f64; 2] {
    [
        f64::from(col) + (2 - k as i32) as f64 / 3.0 + 1.0 / 6.0,
        f64::from(row) + 0.5,
    ]
}

/// The far end's letter weight, `clamp((237 − u)/13, 0, 1)`.
pub fn far_weight(u: f64) -> f64 {
    ((MESH_U_MAX - u) / (MESH_U_MAX - FAR_FADE_START)).clamp(0.0, 1.0)
}

impl Surface {
    /// Fits the surface to the lists: the normal equations of the samples
    /// plus λ times the squared second differences along i and along j,
    /// solved by a banded Cholesky factorisation shared by x and y.
    pub fn fit(data: &Data) -> Surface {
        let n = NU * NV;
        // Lower band: a[r][d] = A[r][r − d].
        let mut a = vec![[0.0f64; BAND + 1]; n];
        let mut bx = vec![0.0; n];
        let mut by = vec![0.0; n];
        let add = |a: &mut Vec<[f64; BAND + 1]>, r: usize, c: usize, w: f64| {
            if r >= c {
                a[r][r - c] += w;
            }
        };
        for ([x, y], [u, v]) in samples(data) {
            let w = weights(u, v);
            for &(r, wr, _, _) in &w {
                bx[r] += wr * x;
                by[r] += wr * y;
                for &(c, wc, _, _) in &w {
                    add(&mut a, r, c, wr * wc);
                }
            }
        }
        let idx = |i: usize, j: usize| i * NV + j;
        let penalty = |a: &mut Vec<[f64; BAND + 1]>, t: [usize; 3]| {
            let w = [1.0, -2.0, 1.0];
            for p in 0..3 {
                for q in 0..3 {
                    add(a, t[p], t[q], LAMBDA * w[p] * w[q]);
                }
            }
        };
        for i in 0..NU {
            for j in 0..NV {
                if i + 2 < NU {
                    penalty(&mut a, [idx(i, j), idx(i + 1, j), idx(i + 2, j)]);
                }
                if j + 2 < NV {
                    penalty(&mut a, [idx(i, j), idx(i, j + 1), idx(i, j + 2)]);
                }
            }
        }

        // Banded Cholesky, A = L·Lᵀ, in place.
        for r in 0..n {
            let lo = r.saturating_sub(BAND);
            for c in lo..=r {
                let mut s = a[r][r - c];
                for k in lo.max(c.saturating_sub(BAND))..c {
                    s -= a[r][r - k] * a[c][c - k];
                }
                a[r][r - c] = if c == r {
                    assert!(s > 0.0, "the normal matrix is not positive definite");
                    s.sqrt()
                } else {
                    s / a[c][0]
                };
            }
        }
        let solve = |mut b: Vec<f64>| {
            for r in 0..n {
                let lo = r.saturating_sub(BAND);
                let s: f64 = (lo..r).map(|k| a[r][r - k] * b[k]).sum();
                b[r] = (b[r] - s) / a[r][0];
            }
            for r in (0..n).rev() {
                let hi = (r + BAND).min(n - 1);
                let s: f64 = (r + 1..=hi).map(|k| a[k][k - r] * b[k]).sum();
                b[r] = (b[r] - s) / a[r][0];
            }
            b
        };
        Surface {
            cx: solve(bx),
            cy: solve(by),
        }
    }

    /// F(u, v): reference pixels, x and y in rows.
    pub fn map(&self, u: f64, v: f64) -> (f64, f64) {
        weights(u, v)
            .iter()
            .fold((0.0, 0.0), |(x, y), &(c, w, _, _)| {
                (x + w * self.cx[c], y + w * self.cy[c])
            })
    }

    /// F's Jacobian at (u, v): `[[∂x/∂u, ∂x/∂v], [∂y/∂u, ∂y/∂v]]`.
    pub fn jacobian(&self, u: f64, v: f64) -> [[f64; 2]; 2] {
        let mut m = [[0.0; 2]; 2];
        for &(c, _, wu, wv) in &weights(u, v) {
            m[0][0] += wu * self.cx[c];
            m[0][1] += wv * self.cx[c];
            m[1][0] += wu * self.cy[c];
            m[1][1] += wv * self.cy[c];
        }
        m
    }

    /// The (u, v) that F maps to (x, y), by 20 Newton steps from `start`
    /// with the analytic Jacobian. Stops early where the Jacobian is
    /// singular.
    pub fn invert(&self, x: f64, y: f64, start: (f64, f64)) -> (f64, f64) {
        let (mut u, mut v) = start;
        for _ in 0..20 {
            let (fx, fy) = self.map(u, v);
            let [[a, b], [c, d]] = self.jacobian(u, v);
            let det = a * d - b * c;
            if det.abs() < 1e-9 {
                break;
            }
            let (dx, dy) = (x - fx, y - fy);
            u += (d * dx - b * dy) / det;
            v += (a * dy - c * dx) / det;
        }
        (u, v)
    }

    /// The drawn mesh: u ∈ [−30, 237], v ∈ [0, 31] at a step of 0.5, 535 × 63
    /// vertices (vertex `iu·63 + iv`) and 66,216 triangles.
    pub fn mesh(&self) -> (Vec<Vertex>, Vec<u32>) {
        let mut vertices = Vec::with_capacity(MESH_NU * MESH_NV);
        for iu in 0..MESH_NU {
            let u = MESH_U_MIN + iu as f64 * MESH_STEP;
            for iv in 0..MESH_NV {
                let v = iv as f64 * MESH_STEP;
                let (x, y) = self.map(u, v);
                vertices.push(Vertex {
                    pos: [x as f32, y as f32],
                    uv: [u as f32, v as f32],
                });
            }
        }
        let mut indices = Vec::with_capacity((MESH_NU - 1) * (MESH_NV - 1) * 6);
        let at = |iu: usize, iv: usize| (iu * MESH_NV + iv) as u32;
        for iu in 0..MESH_NU - 1 {
            for iv in 0..MESH_NV - 1 {
                let (a, b, c, d) = (
                    at(iu, iv),
                    at(iu + 1, iv),
                    at(iu, iv + 1),
                    at(iu + 1, iv + 1),
                );
                indices.extend_from_slice(&[a, b, c, c, b, d]);
            }
        }
        (vertices, indices)
    }

    /// The grid samples (u, v) over the fit domain, u ∈ [−60, 238) and
    /// v ∈ [0, 31] at a step of 0.5 (596 × 63), where F's Jacobian is
    /// negative: where the surface folds over itself.
    pub fn folds(&self) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let nu = ((U_MAX - U_MIN) / MESH_STEP) as usize;
        for iu in 0..nu {
            let u = U_MIN + iu as f64 * MESH_STEP;
            for iv in 0..MESH_NV {
                let v = iv as f64 * MESH_STEP;
                let [[a, b], [c, d]] = self.jacobian(u, v);
                if a * d - b * c < 0.0 {
                    out.push((u, v));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use srr_core::Framing;
    use std::sync::OnceLock;

    fn fitted() -> &'static (Data, Surface) {
        static FIT: OnceLock<(Data, Surface)> = OnceLock::new();
        FIT.get_or_init(|| {
            let data = Data::new().unwrap();
            let t = std::time::Instant::now();
            let surface = Surface::fit(&data);
            eprintln!("Surface::fit took {:?}", t.elapsed());
            (data, surface)
        })
    }

    #[test]
    fn the_fit_matches_the_lists() {
        let (data, s) = fitted();
        let samples = samples(data);
        assert_eq!(samples.len(), 15_592);
        let r2: f64 = samples
            .iter()
            .map(|&([x, y], [u, v])| {
                let (fx, fy) = s.map(u, v);
                (fx - x).powi(2) + (fy - y).powi(2)
            })
            .sum();
        let rms = (r2 / samples.len() as f64).sqrt();

        let (mut hit, mut near) = (0usize, 0usize);
        for ([x, y], [cu, cv]) in &samples {
            let (u, v) = s.invert(*x, *y, (*cu, *cv));
            let lo = cu - 1.0 / 6.0;
            let row = cv - 0.5;
            if (lo..lo + 1.0 / 3.0).contains(&u) && (row..row + 1.0).contains(&v) {
                hit += 1;
            }
            if (u - cu).abs() <= 0.5 && (v - cv).abs() <= 1.0 {
                near += 1;
            }
        }
        let n = samples.len() as f64;
        let (hit, near) = (hit as f64 / n * 100.0, near as f64 / n * 100.0);
        eprintln!(
            "fit: forward RMS {rms:.4} px, own cell {hit:.3} %, within ½ col / 1 row {near:.3} %"
        );
        assert!(rms <= 1.43, "forward RMS {rms}");
        assert!(hit >= 85.9, "own cell {hit} %");
        assert!(near >= 98.4, "within half a column and a row {near} %");
    }

    /// A view's rectangle in reference pixels (x, y in rows): the
    /// `fit_inside(320, 240)` extent centred on (160, row 100).
    fn view(width: u32, height: u32) -> ([f64; 2], [f64; 2]) {
        let (w, h) = Framing { width, height }.fit_inside(320.0, 240.0);
        let rows = h / 1.2;
        (
            [160.0 - w / 2.0, 160.0 + w / 2.0],
            [100.0 - rows / 2.0, 100.0 + rows / 2.0],
        )
    }

    #[test]
    fn the_near_end_is_off_every_shape() {
        let (_, s) = fitted();
        let wide = view(3840, 2160);
        let tall = view(2160, 3840);
        // Smooth's 9:16 and 3:4 stand the frame on the bottom (ruling MS-P1).
        let grounded = |width: u32, height: u32| {
            let (x, y) = view(width, height);
            (x, [200.0 - (y[1] - y[0]), 200.0])
        };
        assert!((wide.0[0] + 53.33).abs() < 0.01 && (wide.1[1] - 200.0).abs() < 1e-9);
        assert!((tall.1[0] + 137.04).abs() < 0.01 && (tall.0[1] - 320.0).abs() < 1e-9);
        let (x0, y0) = s.map(MESH_U_MIN, 0.0);
        let (x1, y1) = s.map(MESH_U_MIN, V_MAX);
        eprintln!("F(-30, 0) = ({x0:.2}, {y0:.2}), F(-30, 31) = ({x1:.2}, {y1:.2})");
        assert!((x0 + 112.5).abs() < 1.0 && (y0 - 310.0).abs() < 1.0);
        assert!((x1 + 131.8).abs() < 1.0 && (y1 - 345.1).abs() < 1.0);
        for iv in 0..MESH_NV {
            let v = iv as f64 * MESH_STEP;
            let (x, y) = s.map(MESH_U_MIN, v);
            for (name, ([xa, xb], [ya, yb])) in [
                ("16:9", wide),
                ("9:16", tall),
                ("9:16 smooth", grounded(2160, 3840)),
                ("3:4 smooth", grounded(1536, 2048)),
            ] {
                let inside = (xa..=xb).contains(&x) && (ya..=yb).contains(&y);
                assert!(
                    !inside,
                    "F(-30, {v}) = ({x}, {y}) is inside the {name} view"
                );
            }
        }
    }

    #[test]
    fn the_mesh_has_its_size() {
        let (_, s) = fitted();
        let (vertices, indices) = s.mesh();
        assert_eq!(vertices.len(), 535 * 63);
        assert_eq!(indices.len(), 66_216 * 3);
        assert_eq!(vertices[0].uv, [-30.0, 0.0]);
        assert_eq!(vertices[vertices.len() - 1].uv, [237.0, 31.0]);
        let (x, y) = s.map(10.0, 5.0);
        let at = vertices[80 * 63 + 10].pos;
        assert!((f64::from(at[0]) - x).abs() < 1e-3 && (f64::from(at[1]) - y).abs() < 1e-3);
        assert!(indices.iter().all(|&i| (i as usize) < vertices.len()));
    }

    #[test]
    fn the_folds_are_where_measured() {
        let (_, s) = fitted();
        let folds = s.folds();
        let near = folds.iter().filter(|f| f.0 < MESH_U_MIN).count();
        let far = folds
            .iter()
            .filter(|f| (119.0..=237.0).contains(&f.0))
            .count();
        eprintln!(
            "folds: {} grid samples, {near} at u < -30, {far} at u in [119, 237]",
            folds.len()
        );
        let total = folds.len() as f64;
        assert!((total - 3937.0).abs() <= 0.03 * 3937.0, "{total} folds");
        assert!(
            folds.iter().all(|f| !(MESH_U_MIN..110.0).contains(&f.0)),
            "a fold in the drawn near part"
        );
    }

    #[test]
    fn the_far_end_fades() {
        assert_eq!(far_weight(224.0), 1.0);
        assert_eq!(far_weight(200.0), 1.0);
        assert_eq!(far_weight(237.0), 0.0);
        assert_eq!(far_weight(240.0), 0.0);
        assert!((far_weight(230.5) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn the_jacobian_is_the_maps_derivative() {
        let (_, s) = fitted();
        for (u, v) in [
            (-45.0, 3.3),
            (0.0, 0.0),
            (57.7, 12.1),
            (150.2, 30.9),
            (237.9, 31.0),
        ] {
            let j = s.jacobian(u, v);
            let e = 1e-5;
            let (x0, y0) = s.map(u - e, v);
            let (x1, y1) = s.map(u + e, v);
            assert!((j[0][0] - (x1 - x0) / (2.0 * e)).abs() < 1e-5);
            assert!((j[1][0] - (y1 - y0) / (2.0 * e)).abs() < 1e-5);
            let (x0, y0) = s.map(u, v - e);
            let (x1, y1) = s.map(u, v + e);
            assert!((j[0][1] - (x1 - x0) / (2.0 * e)).abs() < 1e-5);
            assert!((j[1][1] - (y1 - y0) / (2.0 * e)).abs() < 1e-5);
        }
    }
}
