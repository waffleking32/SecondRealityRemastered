//! Float helpers for the replay's 1.14 matrices: the conversion to float,
//! Gram–Schmidt over the rows, quaternions and the slerp (U2E spec §4.3,
//! §4.4), and the vector products. Matrices are row-major `[f64; 9]`.

use crate::replay::Mat;

/// The fixed-point unit, [`math::UNIT`](crate::fixed::math::UNIT), in float.
pub const UNIT: f64 = crate::fixed::math::UNIT as f64;

/// `m.m / 16384`.
pub fn mat3(m: &Mat) -> [f64; 9] {
    m.m.map(|v| v as f64 / UNIT)
}

/// Re-orthonormalise `m` by Gram–Schmidt over its rows, in order.
pub fn gram_schmidt(m: [f64; 9]) -> [f64; 9] {
    let mut rows = [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]];
    for i in 0..3 {
        for k in 0..i {
            let (d, basis) = (dot(rows[i], rows[k]), rows[k]);
            for (v, b) in rows[i].iter_mut().zip(basis) {
                *v -= d * b;
            }
        }
        let n = dot(rows[i], rows[i]).sqrt();
        for v in &mut rows[i] {
            *v /= n;
        }
    }
    let [a, b, c] = rows;
    [a[0], a[1], a[2], b[0], b[1], b[2], c[0], c[1], c[2]]
}

/// The dot product.
pub fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `a − b`.
pub fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// The cross product.
pub fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The determinant of `m`.
pub fn det(m: &[f64; 9]) -> f64 {
    m[0] * (m[4] * m[8] - m[5] * m[7]) - m[1] * (m[3] * m[8] - m[5] * m[6])
        + m[2] * (m[3] * m[7] - m[4] * m[6])
}

/// The unit quaternion `[w, x, y, z]` of the proper rotation `m`.
pub fn to_quat(m: &[f64; 9]) -> [f64; 4] {
    let trace = m[0] + m[4] + m[8];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            0.25 * s,
            (m[7] - m[5]) / s,
            (m[2] - m[6]) / s,
            (m[3] - m[1]) / s,
        ]
    } else if m[0] > m[4] && m[0] > m[8] {
        let s = (1.0 + m[0] - m[4] - m[8]).sqrt() * 2.0;
        [
            (m[7] - m[5]) / s,
            0.25 * s,
            (m[1] + m[3]) / s,
            (m[2] + m[6]) / s,
        ]
    } else if m[4] > m[8] {
        let s = (1.0 + m[4] - m[0] - m[8]).sqrt() * 2.0;
        [
            (m[2] - m[6]) / s,
            (m[1] + m[3]) / s,
            0.25 * s,
            (m[5] + m[7]) / s,
        ]
    } else {
        let s = (1.0 + m[8] - m[0] - m[4]).sqrt() * 2.0;
        [
            (m[3] - m[1]) / s,
            (m[2] + m[6]) / s,
            (m[5] + m[7]) / s,
            0.25 * s,
        ]
    };
    let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| v / n)
}

/// The rotation matrix of the unit quaternion `q`.
pub fn from_quat(q: [f64; 4]) -> [f64; 9] {
    let [w, x, y, z] = q;
    [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y - w * z),
        2.0 * (x * z + w * y),
        2.0 * (x * y + w * z),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z - w * x),
        2.0 * (x * z - w * y),
        2.0 * (y * z + w * x),
        1.0 - 2.0 * (x * x + y * y),
    ]
}

/// The shortest-arc spherical interpolation from `a` (u = 0) to `b` (u = 1).
pub fn slerp(a: [f64; 4], b: [f64; 4], u: f64) -> [f64; 4] {
    let mut d: f64 = (0..4).map(|i| a[i] * b[i]).sum();
    let b = if d < 0.0 {
        d = -d;
        b.map(|v| -v)
    } else {
        b
    };
    let (wa, wb) = if d > 0.999_999 {
        (1.0 - u, u)
    } else {
        let theta = d.acos();
        let s = theta.sin();
        (((1.0 - u) * theta).sin() / s, (u * theta).sin() / s)
    };
    let q: [f64; 4] = std::array::from_fn(|i| wa * a[i] + wb * b[i]);
    let n = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| v / n)
}

/// The angle in radians of the rotation `a · bᵀ` between two rotations.
pub fn angle_between(a: &[f64; 9], b: &[f64; 9]) -> f64 {
    // trace(a · bᵀ) is the entrywise dot product.
    let trace: f64 = (0..9).map(|i| a[i] * b[i]).sum();
    ((trace - 1.0) / 2.0).clamp(-1.0, 1.0).acos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quaternions_round_trip_and_slerp_halves_the_angle() {
        let (c, s) = (0.3f64.cos(), 0.3f64.sin());
        let about_z = [c, -s, 0.0, s, c, 0.0, 0.0, 0.0, 1.0];
        let back = from_quat(to_quat(&about_z));
        assert!(angle_between(&about_z, &back) < 1e-7);
        let id = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        let half = from_quat(slerp(to_quat(&id), to_quat(&about_z), 0.5));
        assert!((angle_between(&id, &half) - 0.15).abs() < 1e-7);
        for m in [
            [-1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, -1.0],
            [-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -1.0],
        ] {
            assert!(angle_between(&m, &from_quat(to_quat(&m))) < 1e-7);
        }
    }

    #[test]
    fn gram_schmidt_orthonormalises_the_rows() {
        let m = gram_schmidt([2.0, 0.1, 0.0, 0.0, 1.0, 0.2, 0.1, 0.0, 3.0]);
        for i in 0..3 {
            for k in 0..3 {
                let d: f64 = (0..3).map(|j| m[i * 3 + j] * m[k * 3 + j]).sum();
                assert!((d - if i == k { 1.0 } else { 0.0 }).abs() < 1e-12);
            }
        }
        assert!((det(&m) - 1.0).abs() < 1e-12);
    }
}
