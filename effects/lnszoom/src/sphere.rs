//! Smooth's glass ball (spec §4.3, ruling LZ2): the CPU reference of the
//! shader's sphere. Reference units, y down, z toward the viewer; the ball of
//! radius [`RADIUS`] rests on the picture plane, its centre `RADIUS` in front
//! of it.

/// The ball's radius in reference units.
pub const RADIUS: f64 = 60.0;
/// The glass's refractive index, fitted to `CALC.C`'s centre gain.
pub const IOR: f64 = 1.235;
/// The unit normal at the original's highlight spot: right and up.
pub const SPOT: [f64; 3] = [0.68, -0.43, 0.59];
/// `LENS.EX0`'s tint triples, in 6-bit display units.
const T1: [f64; 3] = [0.0, 5.0, 15.0];
const T2: [f64; 3] = [0.0, 7.0, 26.0];
const T3: [f64; 3] = [0.0, 9.0, 37.0];

/// `refract` as GLSL and WGSL define it, in the 2-D plane through the ray
/// and the ball's axis: `i` the unit incident direction, `n` the unit normal
/// facing against it, `eta` the ratio of indices. `None` on total internal
/// reflection.
fn refract(i: [f64; 2], n: [f64; 2], eta: f64) -> Option<[f64; 2]> {
    let d = i[0] * n[0] + i[1] * n[1];
    let k = 1.0 - eta * eta * (1.0 - d * d);
    (k >= 0.0).then(|| std::array::from_fn(|c| eta * i[c] - (eta * d + k.sqrt()) * n[c]))
}

/// The picture-plane radius (signed, along the ray's own radial direction)
/// that the view ray at distance `rho` from the ball's centre samples, after
/// it refracts in, crosses the ball and refracts out. `None` for
/// `rho ≥ RADIUS`.
pub fn refract_radius(rho: f64) -> Option<f64> {
    if !(0.0..RADIUS).contains(&rho) {
        return None;
    }
    // (radial, z), the ball's centre at the origin.
    let h = (RADIUS * RADIUS - rho * rho).sqrt();
    let entry = [rho, h];
    let normal = [rho / RADIUS, h / RADIUS];
    let inside = refract([0.0, -1.0], normal, 1.0 / IOR)?;
    let t = -2.0 * (entry[0] * inside[0] + entry[1] * inside[1]);
    let exit = [entry[0] + t * inside[0], entry[1] + t * inside[1]];
    let inward = [-exit[0] / RADIUS, -exit[1] / RADIUS];
    let out = refract(inside, inward, IOR)?;
    let s = (-RADIUS - exit[1]) / out[1];
    Some(exit[0] + s * out[0])
}

/// `smoothstep` as WGSL defines it.
fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The spot's unit normal.
pub fn spot_normal() -> [f64; 3] {
    let l = SPOT.iter().map(|v| v * v).sum::<f64>().sqrt();
    SPOT.map(|v| v / l)
}

/// The tint at distance `rho` with surface normal `n`, in 6-bit display
/// units: `t1 + (t2 − t1)·rim + (t3 − t1)·spot`, `rim` the band
/// `smoothstep(0.65, 0.98, ρ/R)` and `spot = max(0, N·H)^60`.
pub fn tint(rho: f64, n: [f64; 3]) -> [f64; 3] {
    let rim = smoothstep(0.65, 0.98, rho / RADIUS);
    let h = spot_normal();
    let spot = (n[0] * h[0] + n[1] * h[1] + n[2] * h[2]).max(0.0).powi(60);
    std::array::from_fn(|c| T1[c] + (T2[c] - T1[c]) * rim + (T3[c] - T1[c]) * spot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::data;
    use crate::lens::smooth_centre;

    #[test]
    fn the_sphere_is_fitted_to_the_original() {
        let gain = refract_radius(0.5).unwrap() / 0.5;
        let calc = 250.0 / (59.0f64.powi(2) + 50.0f64.powi(2)).powf(0.69);
        assert!((gain - 0.619).abs() <= 0.002, "gain {gain}");
        assert!((gain - calc).abs() <= 0.002, "gain {gain} against {calc}");
        let (peak, at) = (0..600)
            .map(|i| f64::from(i) / 10.0)
            .map(|rho| (refract_radius(rho).unwrap(), rho))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        assert!((peak - 24.7).abs() <= 0.2, "peak {peak}");
        assert!((at - 50.3).abs() <= 0.5, "at {at}");
        assert_eq!(refract_radius(60.0), None);
        assert_eq!(refract_radius(0.0), Some(0.0));
    }

    #[test]
    fn the_tint_is_the_originals_at_the_centre_and_spot() {
        let centre = tint(0.0, [0.0, 0.0, 1.0]);
        for (c, want) in centre.iter().zip([0.0, 5.0, 15.0]) {
            assert!((c - want).abs() <= 0.5, "{centre:?}");
        }
        let spot = tint(0.77 * RADIUS, spot_normal());
        assert!(spot[2] > 30.0, "{spot:?}");
    }

    #[test]
    fn smooth_lens_centre_tracks_the_path() {
        for (f, p) in data().path1.iter().enumerate() {
            let c = smooth_centre(f as f64);
            let want = [f64::from(p[0]) + 1.5, f64::from(p[1]) + 1.5];
            assert!((c[0] - want[0]).abs() <= 1.0, "frame {f}: {c:?} {want:?}");
            assert!((c[1] - want[1]).abs() <= 1.0, "frame {f}: {c:?} {want:?}");
        }
    }
}
