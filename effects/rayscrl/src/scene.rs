//! The scene model (spec §4.1, §4.4, §4.5's box): the 1993 POV-Ray scene of
//! `WATER/KK.POV` (camera, two mirror spheres, rippled water, sky plane, one
//! light, fog) and the strip's box of `WATER/R1.POV`, in f64 and POV-Ray's
//! display units (0..1, no gamma).
//!
//! Not adapted from the port: the port draws the precomputed picture and
//! lists. The definition is the spec's, measured against `BKG.CLX` and
//! `WAT1-3.DAT` by the tests here and in [`crate::strip`].

use std::sync::LazyLock;

/// A point or direction in POV-Ray's left-handed world: x right, y up,
/// z forward.
pub type V3 = [f64; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

pub fn normalize(a: V3) -> V3 {
    scale(a, 1.0 / length(a))
}

/// `d` mirrored about the unit normal `n`.
pub fn reflect(d: V3, n: V3) -> V3 {
    sub(d, scale(n, 2.0 * dot(d, n)))
}

/// POV's `Rx(θ)`: (x, y cosθ − z sinθ, y sinθ + z cosθ), θ in degrees.
pub fn rot_x(v: V3, deg: f64) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0], v[1] * c - v[2] * s, v[1] * s + v[2] * c]
}

/// POV's `Ry(θ)`: (x cosθ + z sinθ, y, −x sinθ + z cosθ), θ in degrees.
pub fn rot_y(v: V3, deg: f64) -> V3 {
    let (s, c) = deg.to_radians().sin_cos();
    [v[0] * c + v[2] * s, v[1], -v[0] * s + v[2] * c]
}

// ---------------------------------------------------------------- camera

/// `KK.POV`/`R1.POV`: `location <10 50 -50>`, `look_at <0 0 0>`.
pub const CAM_L: V3 = [10.0, 50.0, -50.0];
/// POV's default `right` length (4:3).
pub const CAM_RIGHT_LEN: f64 = 1.33;

/// D = normalize(look_at − L), direction length 1.
pub static CAM_D: LazyLock<V3> = LazyLock::new(|| normalize(scale(CAM_L, -1.0)));
/// R = 1.33 · normalize(sky × D), sky (0, 1, 0).
pub static CAM_R: LazyLock<V3> =
    LazyLock::new(|| scale(normalize(cross([0.0, 1.0, 0.0], *CAM_D)), CAM_RIGHT_LEN));
/// U = normalize(D × R), up length 1.
pub static CAM_U: LazyLock<V3> = LazyLock::new(|| normalize(cross(*CAM_D, *CAM_R)));

/// The camera ray through reference pixel (px, py) of the 320×200 screen,
/// fractional positions allowed and outside the frame too (spec §4.1):
/// `x0 = (px + 0.5)/320 − 0.5`, `y0 = 0.5 − (py + 0.5)/200`.
pub fn camera_ray(px: f64, py: f64) -> V3 {
    let x0 = (px + 0.5) / 320.0 - 0.5;
    let y0 = 0.5 - (py + 0.5) / 200.0;
    normalize(add(add(*CAM_D, scale(*CAM_R, x0)), scale(*CAM_U, y0)))
}

// ---------------------------------------------------------------- the box

/// The face's extent in box-local units: a ∈ [−256, 256], b ∈ [−32, 32].
pub const BOX_A_MAX: f64 = 256.0;
pub const BOX_B_MAX: f64 = 32.0;

/// `R1.POV`'s transform chain for a face point (a, b), scroll 0:
/// translate x by −54, scale (0.30, 0.25), rotate x −20°, y −90°, x 50°.
pub fn box_point(a: f64, b: f64) -> V3 {
    let v = [0.30 * (a - 54.0), 0.25 * b, 0.0];
    rot_x(rot_y(rot_x(v, -20.0), -90.0), 50.0)
}

/// P(a, b) = O + a·eₐ + b·e_b.
pub static BOX_O: LazyLock<V3> = LazyLock::new(|| box_point(0.0, 0.0));
pub static BOX_EA: LazyLock<V3> = LazyLock::new(|| sub(box_point(1.0, 0.0), *BOX_O));
pub static BOX_EB: LazyLock<V3> = LazyLock::new(|| sub(box_point(0.0, 1.0), *BOX_O));
/// The face's unit normal, eₐ × e_b normalised.
pub static BOX_N: LazyLock<V3> = LazyLock::new(|| normalize(cross(*BOX_EA, *BOX_EB)));

/// The face's point at (a, b).
pub fn box_at(a: f64, b: f64) -> V3 {
    add(*BOX_O, add(scale(*BOX_EA, a), scale(*BOX_EB, b)))
}

/// The ray's hit on the (two-sided) face: (t, a, b), t > 10⁻⁶, |a| ≤ 256,
/// |b| ≤ 32.
pub fn box_hit(o: V3, d: V3) -> Option<(f64, f64, f64)> {
    let n = *BOX_N;
    let dn = dot(d, n);
    if dn.abs() < 1e-12 {
        return None;
    }
    let t = dot(sub(*BOX_O, o), n) / dn;
    if t <= HIT_EPS {
        return None;
    }
    let p = sub(add(o, scale(d, t)), *BOX_O);
    let (ea, eb) = (*BOX_EA, *BOX_EB);
    let (aa, bb, ab) = (dot(ea, ea), dot(eb, eb), dot(ea, eb));
    let (pa, pb) = (dot(p, ea), dot(p, eb));
    let det = aa * bb - ab * ab;
    let a = (pa * bb - pb * ab) / det;
    let b = (pb * aa - pa * ab) / det;
    (a.abs() <= BOX_A_MAX && b.abs() <= BOX_B_MAX).then_some((t, a, b))
}

// ---------------------------------------------------------------- objects

/// A hit counts for t > 10⁻⁶ (spec §4.4).
pub const HIT_EPS: f64 = 1e-6;
/// The normal offset of shading's reflection and shadow rays.
pub const NORMAL_OFFSET: f64 = 1e-3;
/// At most 5 reflections.
pub const MAX_REFLECTIONS: usize = 5;
/// `fog { … 250.0 }`: a segment of length t is scaled by e^(−t/250).
pub const FOG_DISTANCE: f64 = 250.0;

/// The two spheres: `s0` near, `s1` far (centre, radius).
pub const SPHERES: [(V3, f64); 2] = [([33.0, 10.0, -33.0], 20.0), ([22.0, 10.0, 22.0], 20.0)];
/// `light_source { <-10 60 30> color White }`.
pub const LIGHT: V3 = [-10.0, 60.0, 30.0];
/// The water: plane y = 1, bounded to |x| ≤ 10000, |z| ≤ 500 (`KK.POV`'s
/// `Cube scale <10000 1 500>`).
pub const WATER_Y: f64 = 1.0;
pub const WATER_X_MAX: f64 = 10_000.0;
pub const WATER_Z_MAX: f64 = 500.0;
/// The sky: plane y = 140, two-sided.
pub const SKY_Y: f64 = 140.0;
/// `ripples 0.4 frequency 0.04`.
pub const RIPPLE_AMOUNT: f64 = 0.4;
pub const RIPPLE_FREQUENCY: f64 = 0.04;
/// `phong_size 80`.
pub const PHONG_SIZE: i32 = 80;

/// `COLORS.INC` `MidnightBlue`.
pub const MIDNIGHT_BLUE: V3 = [0.184314, 0.184314, 0.309804];

/// A finish (spec §4.4's table).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub pigment: V3,
    pub ambient: f64,
    pub diffuse: f64,
    pub phong: f64,
    pub reflection: f64,
}

pub const SPHERE_MATERIAL: Material = Material {
    pigment: [0.0, 0.0, 0.5],
    ambient: 0.0,
    diffuse: 0.3,
    phong: 1.0,
    reflection: 1.0,
};
pub const WATER_MATERIAL: Material = Material {
    pigment: MIDNIGHT_BLUE,
    ambient: 0.0,
    diffuse: 0.6,
    phong: 1.0,
    reflection: 0.6,
};
pub const SKY_MATERIAL: Material = Material {
    pigment: [0.0, 0.0, 1.0],
    ambient: 0.2,
    diffuse: 0.8,
    phong: 0.0,
    reflection: 0.0,
};

/// The nearer root of the ray's hit on a sphere, if beyond 10⁻⁶.
pub fn sphere_hit(o: V3, d: V3, c: V3, r: f64) -> Option<f64> {
    let oc = sub(o, c);
    let b = dot(oc, d);
    let disc = b * b - (dot(oc, oc) - r * r);
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    (t > HIT_EPS).then_some(t)
}

/// The ray's hit on the bounded water, from above.
pub fn water_hit(o: V3, d: V3) -> Option<f64> {
    if d[1] >= 0.0 {
        return None;
    }
    let t = (WATER_Y - o[1]) / d[1];
    if t <= HIT_EPS {
        return None;
    }
    let p = add(o, scale(d, t));
    (p[0].abs() <= WATER_X_MAX && p[2].abs() <= WATER_Z_MAX).then_some(t)
}

/// The ray's hit on the (two-sided) sky plane.
pub fn sky_hit(o: V3, d: V3) -> Option<f64> {
    if d[1] == 0.0 {
        return None;
    }
    let t = (SKY_Y - o[1]) / d[1];
    (t > HIT_EPS).then_some(t)
}

/// The rippled water normal at p (spec §4.4): one wave source at the origin,
/// phase φ in wavelengths.
pub fn ripple_normal(p: V3, phase: f64) -> V3 {
    let l = length(p);
    let l = if l == 0.0 { 1.0 } else { l };
    let k = RIPPLE_AMOUNT * (std::f64::consts::TAU * (RIPPLE_FREQUENCY * l - phase)).sin() / l;
    normalize(add([0.0, 1.0, 0.0], scale(p, k)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Surface {
    Sphere(usize),
    Water,
    Sky,
}

fn nearest(o: V3, d: V3) -> Option<(f64, Surface)> {
    let mut best: Option<(f64, Surface)> = None;
    let mut take = |t: Option<f64>, s: Surface| {
        if let Some(t) = t
            && best.is_none_or(|(bt, _)| t < bt)
        {
            best = Some((t, s));
        }
    };
    for (i, &(c, r)) in SPHERES.iter().enumerate() {
        take(sphere_hit(o, d, c, r), Surface::Sphere(i));
    }
    take(water_hit(o, d), Surface::Water);
    take(sky_hit(o, d), Surface::Sky);
    best
}

/// Whether a sphere blocks the way from p to the light.
fn in_shadow(p: V3) -> bool {
    let to = sub(LIGHT, p);
    let dist = length(to);
    let d = scale(to, 1.0 / dist);
    SPHERES
        .iter()
        .any(|&(c, r)| sphere_hit(p, d, c, r).is_some_and(|t| t < dist))
}

/// The colour seen along the ray (o, d), with the water's ripples at phase
/// φ: spec §4.4 exactly. Each level is `min(1, (local + reflection ·
/// C_next) · e^(−t/250))`; at most 5 reflections; a miss is black.
pub fn shade(o: V3, d: V3, phase: f64) -> [f64; 3] {
    shade_level(o, d, phase, 0)
}

fn shade_level(o: V3, d: V3, phase: f64, depth: usize) -> [f64; 3] {
    let Some((t, surface)) = nearest(o, d) else {
        return [0.0; 3];
    };
    let p = add(o, scale(d, t));
    let (n, m) = match surface {
        Surface::Sphere(i) => (normalize(sub(p, SPHERES[i].0)), SPHERE_MATERIAL),
        Surface::Water => (ripple_normal(p, phase), WATER_MATERIAL),
        Surface::Sky => ([0.0, -d[1].signum(), 0.0], SKY_MATERIAL),
    };
    let l = normalize(sub(LIGHT, p));
    let nl = match surface {
        // The light is below the sky.
        Surface::Sky => dot(n, l).abs(),
        _ => dot(n, l),
    };
    let mut c = scale(m.pigment, m.ambient);
    let off = add(p, scale(n, NORMAL_OFFSET));
    let r = reflect(d, n);
    if nl > 0.0 && !in_shadow(off) {
        c = add(c, scale(m.pigment, m.diffuse * nl));
        let rl = dot(r, l);
        if m.phong > 0.0 && rl > 0.0 {
            let s = m.phong * rl.powi(PHONG_SIZE);
            c = add(c, [s; 3]);
        }
    }
    if m.reflection > 0.0 && depth < MAX_REFLECTIONS {
        let next = shade_level(off, normalize(r), phase, depth + 1);
        c = add(c, scale(next, m.reflection));
    }
    let fog = (-t / FOG_DISTANCE).exp();
    c.map(|v| (v * fog).min(1.0))
}

// ---------------------------------------------------------------- the maps' paths

/// The spheres a strip ray reflected in, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Direct,
    S0,
    S1,
    /// Two or more reflections.
    Two,
}

/// Where a strip ray meets the box face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StripHit {
    pub path: Path,
    pub a: f64,
    pub b: f64,
    /// The whole path's length, camera to face.
    pub total: f64,
    /// |P(a, b) − o|: the direct distance from the ray's origin.
    pub d_cam: f64,
}

/// The maps' tracing (`R1.POV`, spec §4.4–4.5): the ray meets the box or
/// reflects in the spheres; a water hit or a miss ends it, as does a sixth
/// sphere. No normal offset: a reflected ray starts at the hit point.
pub fn strip_path(o: V3, d: V3) -> Option<StripHit> {
    let (origin, mut o, mut d) = (o, o, d);
    let mut total = 0.0;
    let mut spheres = 0usize;
    let mut first = 0usize;
    loop {
        let face = box_hit(o, d);
        let mut best: Option<(f64, Option<usize>)> = face.map(|(t, _, _)| (t, None));
        for (i, &(c, r)) in SPHERES.iter().enumerate() {
            if let Some(t) = sphere_hit(o, d, c, r)
                && best.is_none_or(|(bt, _)| t < bt)
            {
                best = Some((t, Some(i)));
            }
        }
        if let Some(t) = water_hit(o, d)
            && best.is_none_or(|(bt, _)| t < bt)
        {
            return None;
        }
        let (t, hit) = best?;
        total += t;
        match hit {
            None => {
                let (_, a, b) = face?;
                let path = match (spheres, first) {
                    (0, _) => Path::Direct,
                    (1, 0) => Path::S0,
                    (1, _) => Path::S1,
                    _ => Path::Two,
                };
                return Some(StripHit {
                    path,
                    a,
                    b,
                    total,
                    d_cam: length(sub(box_at(a, b), origin)),
                });
            }
            Some(i) => {
                if spheres == MAX_REFLECTIONS {
                    return None;
                }
                if spheres == 0 {
                    first = i;
                }
                spheres += 1;
                let p = add(o, scale(d, t));
                let n = normalize(sub(p, SPHERES[i].0));
                d = reflect(d, n);
                o = p;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3, eps: f64) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= eps)
    }

    #[test]
    fn the_camera_and_box_are_povs() {
        let e = 1e-6;
        assert!(
            close(*CAM_D, [-0.140028, -0.700140, 0.700140], e),
            "{:?}",
            *CAM_D
        );
        assert!(close(*CAM_R, [1.304172, 0.0, 0.260834], e), "{:?}", *CAM_R);
        assert!(
            close(*CAM_U, [-0.137309, 0.714006, 0.686544], e),
            "{:?}",
            *CAM_U
        );
        assert!(
            close(*BOX_O, [0.0, 12.409920, -10.413159], e),
            "{:?}",
            *BOX_O
        );
        assert!(
            close(*BOX_EA, [0.0, -0.229813, 0.192836], e),
            "{:?}",
            *BOX_EA
        );
        assert!(
            close(*BOX_EB, [0.085505, 0.151006, 0.179962], e),
            "{:?}",
            *BOX_EB
        );
        assert!((length(*BOX_EA) - 0.30).abs() < 1e-12);
        assert!((length(*BOX_EB) - 0.25).abs() < 1e-12);
        assert!(dot(*BOX_EA, *BOX_EB).abs() < 1e-12, "eₐ ⟂ e_b");
        assert!(close(camera_ray(159.5, 99.5), *CAM_D, 1e-12));

        // The face is two-sided and bounded.
        let p = box_at(10.0, -5.0);
        for side in [1.0, -1.0] {
            let o = add(p, scale(*BOX_N, 3.0 * side));
            let (t, a, b) = box_hit(o, scale(*BOX_N, -side)).unwrap();
            assert!((t - 3.0).abs() < 1e-9 && (a - 10.0).abs() < 1e-9 && (b + 5.0).abs() < 1e-9);
        }
        let o = add(box_at(257.0, 0.0), *BOX_N);
        assert_eq!(box_hit(o, scale(*BOX_N, -1.0)), None);
    }

    #[test]
    fn the_ripples_and_the_sky_are_the_specs() {
        // Flat at the rings' zero crossings, tilted between.
        let n = ripple_normal([25.0, 0.0, 0.0], 0.0);
        assert!(close(n, [0.0, 1.0, 0.0], 1e-12), "{n:?}");
        let n = ripple_normal([6.25, 0.0, 0.0], 0.0);
        assert!(close(n, normalize([0.4, 1.0, 0.0]), 1e-12), "{n:?}");
        // A quarter wavelength of phase moves the crest outward.
        let n = ripple_normal([12.5, 0.0, 0.0], 0.25);
        assert!(close(n, normalize([0.4, 1.0, 0.0]), 1e-12), "{n:?}");
        // Straight up from the camera: the sky, through the fog.
        let c = shade(CAM_L, [0.0, 1.0, 0.0], 0.0);
        assert!(c[0] == 0.0 && c[1] == 0.0 && c[2] > 0.0, "{c:?}");
        // Water beyond z = 500 is not there.
        assert_eq!(
            water_hit([0.0, 50.0, 400.0], normalize([0.0, -1.0, 10.0])),
            None
        );
    }

    #[test]
    fn the_model_paints_the_picture() {
        use crate::classic;
        use crate::data::{HEIGHT, WIDTH};
        use crate::grid::Quantiser;
        let data = crate::strip::tests::data();
        // Frame 500's colours: the hold palette, as the port dumps them.
        let hold = classic::palette(data, 500);
        let to8 = |v: u8| (f64::from(v) * 255.0 / 63.0).round();
        let quantiser = Quantiser::new(data);
        let (mut sum, mut close16, mut same) = (0.0, 0usize, 0usize);
        let (mut dist, mut border, mut border_n) = (0.0, 0.0, 0usize);
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let c = shade(CAM_L, camera_ray(x as f64, y as f64), 0.0);
                let bg = data.bg[y * WIDTH + x];
                let want = hold[usize::from(bg)].map(to8);
                let got = c.map(|v| (255.0 * v).trunc());
                let d: f64 = (0..3).map(|k| (got[k] - want[k]).abs()).sum();
                sum += d;
                close16 += usize::from(d / 3.0 < 16.0);

                let q = quantiser.nearest(c.map(|v| v * 63.0));
                same += usize::from(q == bg);
                let (pq, pb) = (data.pal[usize::from(q)], data.pal[usize::from(bg)]);
                let e = (0..3)
                    .map(|k| (f64::from(pq[k]) - f64::from(pb[k])).powi(2))
                    .sum::<f64>()
                    .sqrt();
                dist += e;
                if x == 0 || y == 0 || x == WIDTH - 1 || y == HEIGHT - 1 {
                    border += e;
                    border_n += 1;
                }
            }
        }
        let n = (WIDTH * HEIGHT) as f64;
        let mean = sum / (3.0 * n);
        let (dist, border) = (dist / n, border / border_n as f64);
        eprintln!(
            "model vs frame 500: mean {mean:.3}/255 a channel, {close16} pixels below 16; \
             quantised: {same} equal ({:.1} %), mean distance {dist:.3} (border {border:.3})",
            100.0 * same as f64 / n
        );
        assert!(mean <= 4.5, "{mean}");
        assert!(close16 >= 60_700, "{close16}");
        assert!(same >= 31_000, "{same}");
        assert!(dist <= 2.0, "{dist}");
    }
}
