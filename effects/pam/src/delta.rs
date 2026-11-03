//! The frame deltas (spec §4.3, ruling PM4): D_k = lin(PAL[F_k]) −
//! lin(PAL[B]) per pixel, linear light, signed. Smooth adds D over the
//! PAM-grade canvas; D_0 is the spark only.
//!
//! Measured on the port's frames (`SecondRealityRust/crates/sr-assets/src/anim.rs`).

use srr_gpu::srgb;

use crate::anim;
use crate::grade::background;

/// One delta: 320 × 200 linear RGB, alpha 0, row-major.
pub type Delta = Vec<[f32; 4]>;

/// `PAL.PAL` in linear light: v/63, sRGB-decoded.
pub fn linear_palette() -> [[f32; 3]; 256] {
    anim::palette().map(|rgb| rgb.map(|v| srgb::decode(f32::from(v) / 63.0)))
}

/// The 40 deltas D_0..D_39, each [`PIXELS`](anim::PIXELS) long.
pub fn deltas() -> Vec<Delta> {
    let lin = linear_palette();
    let b = background();
    anim::drawn()
        .iter()
        .map(|f| {
            f.iter()
                .zip(b.iter())
                .map(|(&p, &q)| {
                    let (p, q) = (lin[usize::from(p)], lin[usize::from(q)]);
                    [p[0] - q[0], p[1] - q[1], p[2] - q[2], 0.0]
                })
                .collect()
        })
        .collect()
}

/// [`deltas`], computed once (for the CPU tests and the sampler's checks).
pub fn cached() -> &'static [Delta] {
    static D: std::sync::OnceLock<Vec<Delta>> = std::sync::OnceLock::new();
    D.get_or_init(deltas)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::{PIXELS, WIDTH};
    use crate::grade::is_spark;

    #[test]
    fn there_are_forty_deltas_of_a_page_each() {
        let d = cached();
        assert_eq!(d.len(), 40);
        assert!(d.iter().all(|k| k.len() == PIXELS));
        assert!(d.iter().flatten().all(|t| t[3] == 0.0));
    }

    /// Spec §4.3: D_0 is the spark: nonzero at exactly its 20 pixels.
    #[test]
    fn delta_0_is_the_spark_only() {
        for (i, t) in cached()[0].iter().enumerate() {
            let nonzero = t[..3].iter().any(|&c| c != 0.0);
            assert_eq!(nonzero, is_spark(i % WIDTH, i / WIDTH), "pixel {i}");
        }
    }

    /// B + D_k is frame k, in linear light.
    #[test]
    fn background_plus_delta_is_the_frame() {
        let lin = linear_palette();
        let b = background();
        let d = cached();
        for (k, f) in anim::drawn().iter().enumerate() {
            for i in (0..PIXELS).step_by(97) {
                for j in 0..3 {
                    let got = lin[usize::from(b[i])][j] + d[k][i][j];
                    assert!((got - lin[usize::from(f[i])][j]).abs() < 1e-6);
                }
            }
        }
    }
}
