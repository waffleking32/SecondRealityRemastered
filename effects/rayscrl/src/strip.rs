//! The strip's texel parameterisation (spec §4.5): the window column and
//! strip row seen at a box-face point (a, b), fitted by least squares to the
//! lists' direct pixels, and the reflections' fog shift.
//!
//! Not adapted from the port: the port draws the lists. The definition is
//! the spec's, and was measured with a Python model of it.

use crate::data::{Data, WIDTH};
use crate::scene::{CAM_L, Path, StripHit, camera_ray, strip_path};

/// Map m's render scroll: WAT1..3 sample the fit at (a + s_m, b).
pub const MAP_SHIFT: [f64; 3] = [0.0, 0.5, 1.0];

/// The stored fit, `fit(&Data)` pasted at full precision: col⁺ ≈ red =
/// window column + 1.
pub const COL: [f64; 9] = [
    138.643408782873,
    35.27478481302386,
    -10.515568160873174,
    -0.553725361531477,
    0.22933511832312511,
    3.7829800684018724,
    0.7432051211911783,
    -0.7618904403748188,
    -0.23744744652014876,
];
/// … and row ≈ 33 − band.
pub const ROW: [f64; 9] = [
    16.66564458861452,
    -2.719807498177184,
    -0.3165238543731808,
    0.2587026912710255,
    0.08344745963744864,
    17.879156892748423,
    -2.557750472633792,
    -0.6253409905434154,
    0.41160711104821784,
];

/// The fit's basis at (a, b), A = a/100, B = b/32:
/// [1, A, A², A³, A⁴, B, AB, A²B, B²].
pub fn basis(a: f64, b: f64) -> [f64; 9] {
    let (a, b) = (a / 100.0, b / 32.0);
    let a2 = a * a;
    [1.0, a, a2, a2 * a, a2 * a2, b, a * b, a2 * b, b * b]
}

fn eval(c: &[f64; 9], a: f64, b: f64) -> f64 {
    basis(a, b).iter().zip(c).map(|(x, y)| x * y).sum()
}

/// The fitted red, window column + 1, continuous.
pub fn col_plus(a: f64, b: f64) -> f64 {
    eval(&COL, a, b)
}

/// The fitted row, 33 − band, continuous.
pub fn row(a: f64, b: f64) -> f64 {
    eval(&ROW, a, b)
}

/// The reflections' fog shift: the render's red is darkened by the longer
/// path's fog, `k = e^(−(total − d_cam)/250)` (1 for the direct view).
pub fn fog_k(hit: &StripHit) -> f64 {
    (-(hit.total - hit.d_cam) / crate::scene::FOG_DISTANCE).exp()
}

/// A listed pixel's (map, band, col) and its strip path.
pub type Traced = (usize, u8, u8, Option<StripHit>);

/// Every listed pixel's strip path, in list order.
pub fn traced(data: &Data) -> Vec<Traced> {
    let mut out = Vec::new();
    for (m, list) in data.lists.iter().enumerate() {
        for p in list {
            let (x, y) = (usize::from(p.offset) % WIDTH, usize::from(p.offset) / WIDTH);
            let hit = strip_path(CAM_L, camera_ray(x as f64, y as f64));
            out.push((m, p.band, p.col, hit));
        }
    }
    out
}

/// Least squares over the direct listed pixels: sample (a + s_m, b),
/// targets red = col + 1 and row = 33 − band; the normal equations solved
/// by Gaussian elimination with partial pivoting.
pub fn fit(data: &Data) -> ([f64; 9], [f64; 9]) {
    let mut m = [[0.0f64; 11]; 9];
    for (map, band, col, hit) in traced(data) {
        let Some(h) = hit.filter(|h| h.path == Path::Direct) else {
            continue;
        };
        let f = basis(h.a + MAP_SHIFT[map], h.b);
        let targets = [f64::from(col) + 1.0, 33.0 - f64::from(band)];
        for i in 0..9 {
            for j in 0..9 {
                m[i][j] += f[i] * f[j];
            }
            m[i][9] += f[i] * targets[0];
            m[i][10] += f[i] * targets[1];
        }
    }
    let x = solve(m);
    (
        std::array::from_fn(|i| x[i][0]),
        std::array::from_fn(|i| x[i][1]),
    )
}

/// Solves the 9×9 system with two right-hand sides (columns 9 and 10).
fn solve(mut m: [[f64; 11]; 9]) -> [[f64; 2]; 9] {
    const N: usize = 9;
    for i in 0..N {
        let p = (i..N)
            .max_by(|&r, &s| m[r][i].abs().total_cmp(&m[s][i].abs()))
            .unwrap();
        m.swap(i, p);
        let pivot = m[i];
        for r in m.iter_mut().skip(i + 1) {
            let f = r[i] / pivot[i];
            for (x, p) in r.iter_mut().zip(pivot).skip(i) {
                *x -= f * p;
            }
        }
    }
    let mut x = [[0.0; 2]; N];
    for i in (0..N).rev() {
        for k in 0..2 {
            let s: f64 = (i + 1..N).map(|j| m[i][j] * x[j][k]).sum();
            x[i][k] = (m[i][N + k] - s) / m[i][i];
        }
    }
    x
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::OnceLock;

    pub(crate) fn data() -> &'static Data {
        static DATA: OnceLock<Data> = OnceLock::new();
        DATA.get_or_init(|| Data::new().unwrap())
    }

    pub(crate) fn traced_lists() -> &'static [Traced] {
        static T: OnceLock<Vec<Traced>> = OnceLock::new();
        T.get_or_init(|| traced(data()))
    }

    #[test]
    fn the_model_traces_the_lists() {
        let mut counts = [0usize; 5];
        for (_, _, _, hit) in traced_lists() {
            let k = match hit.map(|h| h.path) {
                Some(Path::Direct) => 0,
                Some(Path::S0) => 1,
                Some(Path::S1) => 2,
                Some(Path::Two) => 3,
                None => 4,
            };
            counts[k] += 1;
        }
        eprintln!("paths (direct, s0, s1, two, none): {counts:?}");
        for (got, want) in counts.iter().zip([17_334, 3_060, 303, 69, 92]) {
            assert!(got.abs_diff(want) <= 10, "{counts:?}");
        }

        // Spec §4.5's example pixels: (x, y), path, a, b, total, d_cam.
        let examples = [
            ((100, 50), Path::Direct, -108.326, 2.947, 24.795, 24.795),
            ((40, 100), Path::Direct, -120.954, -25.471, 21.696, 21.696),
            ((250, 160), Path::S0, -62.515, -4.280, 53.694, 37.328),
            ((280, 161), Path::S0, -98.713, 25.697, 55.482, 28.570),
        ];
        for ((x, y), path, a, b, total, d_cam) in examples {
            let h = strip_path(CAM_L, camera_ray(f64::from(x), f64::from(y))).unwrap();
            eprintln!("({x}, {y}): {h:?}");
            assert_eq!(h.path, path, "({x}, {y})");
            for (got, want) in [(h.a, a), (h.b, b), (h.total, total), (h.d_cam, d_cam)] {
                assert!((got - want).abs() <= 1e-3, "({x}, {y}): {h:?}");
            }
        }
    }

    #[test]
    fn the_fit_is_stored_and_exact() {
        let (cc, cr) = fit(data());
        eprintln!("COL = {cc:?}\nROW = {cr:?}");
        for i in 0..9 {
            assert!(
                (cc[i] - COL[i]).abs() <= 1e-9,
                "COL[{i}]: {} vs {}",
                cc[i],
                COL[i]
            );
            assert!(
                (cr[i] - ROW[i]).abs() <= 1e-9,
                "ROW[{i}]: {} vs {}",
                cr[i],
                ROW[i]
            );
        }

        let (mut n, mut red_exact, mut row_exact) = (0, 0, 0);
        for &(m, band, col, hit) in traced_lists() {
            let Some(h) = hit.filter(|h| h.path == Path::Direct) else {
                continue;
            };
            n += 1;
            let a = h.a + MAP_SHIFT[m];
            let dc = col_plus(a, h.b).round() - (f64::from(col) + 1.0);
            let dr = row(a, h.b).round() - (33.0 - f64::from(band));
            assert!(dc.abs() <= 1.0 && dr.abs() <= 1.0, "{h:?}: {dc} {dr}");
            red_exact += usize::from(dc == 0.0);
            row_exact += usize::from(dr == 0.0);
        }
        eprintln!("direct {n}: reds exact {red_exact}, rows exact {row_exact}");
        assert!(red_exact >= 17_320, "{red_exact}");
        assert!(row_exact >= 17_150, "{row_exact}");

        assert!((col_plus(-100.0, 0.0) - 93.6).abs() <= 0.05);
        assert!((col_plus(0.0, 0.0) - 138.6).abs() <= 0.05);
        assert!((row(0.0, 0.0) - 16.67).abs() <= 0.05);
    }

    #[test]
    fn the_reflections_carry_the_fog_shift() {
        let (mut s0, mut s0_exact, mut s1, mut s1_in) = (0, 0, 0, 0);
        let mut s1_hist = std::collections::BTreeMap::new();
        for &(m, _, col, hit) in traced_lists() {
            let Some(h) = hit else { continue };
            let red = f64::from(col) + 1.0;
            let got = (fog_k(&h) * col_plus(h.a + MAP_SHIFT[m], h.b)).round();
            let d = (got - red) as i64;
            match h.path {
                Path::S0 => {
                    s0 += 1;
                    assert!(d.abs() <= 1, "{h:?}: {d}");
                    s0_exact += usize::from(d == 0);
                }
                Path::S1 => {
                    s1 += 1;
                    *s1_hist.entry(d).or_insert(0) += 1;
                    s1_in += usize::from((-2..=0).contains(&d));
                }
                _ => {}
            }
        }
        eprintln!("s0 {s0}: exact {s0_exact}; s1 {s1}: within −2..=0 {s1_in}, {s1_hist:?}");
        assert!(s0_exact >= 3_000, "{s0_exact}");
        assert!(s1_in >= 295, "{s1_in}");
    }
}
