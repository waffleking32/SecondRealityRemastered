//! The motion-compensated in-betweens (spec §4.5): each pair of neighbouring
//! deltas cross-blended, each scaled about the screen centre by the pair's
//! pinned factor, so the explosion grows between its drawn frames instead of
//! cross-fading. The pass draws them with [`scales_at`]; the tests check the
//! pinned scales against a CPU model of the same blend (bilinear there; the
//! pass draws de-ringed Catmull-Rom).
//!
//! [`SCALES`] were fitted by `effects/pam/tools/fit_scales.py` on the port's
//! frames (`SecondRealityRust/crates/sr-assets/src/anim.rs`), linear light.

/// The explosion's centre in continuous frame coordinates (pixel i covers
/// [i, i + 1)): pixel index (159.5, 99.5), the output's centre (spec §4.1).
/// The scales are about it; the pass gives it to `pam.wgsl` as `PAM_CENTRE`.
pub const CENTRE: (f32, f32) = (160.0, 100.0);

/// S_k = (sx, sy), pair k → k + 1: the 0.01 grid point minimising the mean
/// absolute error of D_k warped by S against D_{k+1} over D_{k+1}'s nonzero
/// box, every pixel, bilinear (`fit_scales.py`, 2026-11-02). The grids are
/// the tests' `grid_upper`; no pair needed widening.
pub const SCALES: [(f32, f32); 39] = [
    (1.96, 1.72), // 0 -> 1
    (1.44, 1.34), // 1 -> 2
    (1.20, 1.20), // 2 -> 3
    (1.14, 1.13), // 3 -> 4
    (1.03, 1.03), // 4 -> 5
    (1.00, 1.00), // 5 -> 6
    (1.00, 1.00), // 6 -> 7
    (1.01, 1.01), // 7 -> 8
    (1.02, 1.00), // 8 -> 9
    (1.02, 1.00), // 9 -> 10
    (1.04, 1.00), // 10 -> 11
    (1.15, 1.02), // 11 -> 12
    (1.14, 1.02), // 12 -> 13
    (1.13, 1.03), // 13 -> 14
    (1.12, 1.04), // 14 -> 15
    (1.11, 1.05), // 15 -> 16
    (1.11, 1.05), // 16 -> 17
    (1.10, 1.06), // 17 -> 18
    (1.10, 1.05), // 18 -> 19
    (1.10, 1.06), // 19 -> 20
    (1.09, 1.07), // 20 -> 21
    (1.09, 1.08), // 21 -> 22
    (1.09, 1.08), // 22 -> 23
    (1.10, 1.07), // 23 -> 24
    (1.10, 1.08), // 24 -> 25
    (1.10, 1.08), // 25 -> 26
    (1.10, 1.08), // 26 -> 27
    (1.12, 1.07), // 27 -> 28
    (1.11, 1.08), // 28 -> 29
    (1.11, 1.09), // 29 -> 30
    (1.10, 1.10), // 30 -> 31
    (1.13, 1.11), // 31 -> 32
    (1.15, 1.11), // 32 -> 33
    (1.14, 1.12), // 33 -> 34
    (1.15, 1.12), // 34 -> 35
    (1.17, 1.13), // 35 -> 36
    (1.13, 1.14), // 36 -> 37
    (1.15, 1.16), // 37 -> 38
    (1.29, 1.19), // 38 -> 39
];

/// The blend at frame position k + `alpha` (k a drawn frame, `alpha` in
/// [0, 1]): (the frame blended with k, scale of layer k, scale of that frame,
/// its weight). Layer k is sampled at c + (p − c)/S_k^α and frame k + 1 at
/// c + (p − c)/S_k^(α − 1), weighted α. Past the last pair, frame 39 alone
/// keeps growing at S_38's rate, so the cloud does not stop dead before the
/// closing white.
pub fn scales_at(k: usize, alpha: f32) -> (usize, [f32; 2], [f32; 2], f32) {
    let pow = |s: (f32, f32), e: f32| [s.0.powf(e), s.1.powf(e)];
    match SCALES.get(k) {
        Some(&s) => (k + 1, pow(s, alpha), pow(s, alpha - 1.0), alpha),
        None => (k, pow(SCALES[k - 1], alpha), [1.0, 1.0], 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::{self, HEIGHT, WIDTH};
    use crate::grade::background;
    use srr_gpu::srgb;

    /// The fit's grid upper bounds (sx, sy) for pair `k` (the lower bound is 1):
    /// [1, 3] × [1, 3] for pairs 0–2, where the core grows fastest, else
    /// [1, 2] × [1, 1.6].
    fn grid_upper(k: usize) -> (f32, f32) {
        if k < 3 { (3.0, 3.0) } else { (2.0, 1.6) }
    }

    /// `d` (320 × 200, row-major) at continuous (x, y), bilinear with texel i at
    /// i + 0.5, clamp-to-edge in both axes.
    fn sample_bilinear(d: &[[f32; 4]], x: f32, y: f32) -> [f32; 4] {
        let (sx, sy) = (x - 0.5, y - 0.5);
        let (x0, y0) = (sx.floor(), sy.floor());
        let (fx, fy) = (sx - x0, sy - y0);
        let clampx = |i: f32| (i.max(0.0) as usize).min(WIDTH - 1);
        let clampy = |i: f32| (i.max(0.0) as usize).min(HEIGHT - 1);
        let (xa, xb) = (clampx(x0), clampx(x0 + 1.0));
        let (ya, yb) = (clampy(y0), clampy(y0 + 1.0));
        let (a, b) = (d[ya * WIDTH + xa], d[ya * WIDTH + xb]);
        let (c, e) = (d[yb * WIDTH + xa], d[yb * WIDTH + xb]);
        std::array::from_fn(|j| {
            let top = a[j] + (b[j] - a[j]) * fx;
            let bottom = c[j] + (e[j] - c[j]) * fx;
            top + (bottom - top) * fy
        })
    }

    /// `d` scaled about [`CENTRE`] by `s` (componentwise): `d(c + (p − c) / s)`.
    fn sample_scaled(d: &[[f32; 4]], s: (f32, f32), x: f32, y: f32) -> [f32; 4] {
        let (cx, cy) = CENTRE;
        sample_bilinear(d, cx + (x - cx) / s.0, cy + (y - cy) / s.1)
    }

    /// D(t, p) at frame position k + alpha (spec §4.5), bilinear, blended as
    /// [`scales_at`] says.
    fn inbetween(deltas: &[Vec<[f32; 4]>], k: usize, alpha: f32, x: f32, y: f32) -> [f32; 4] {
        let (next, a, b, weight) = scales_at(k, alpha);
        let a = sample_scaled(&deltas[k], (a[0], a[1]), x, y);
        let b = sample_scaled(&deltas[next], (b[0], b[1]), x, y);
        std::array::from_fn(|j| (1.0 - weight) * a[j] + weight * b[j])
    }

    /// The box (x0, x1, y0, y1), inclusive, of `d`'s nonzero pixels.
    fn nonzero_box(d: &[[f32; 4]]) -> Option<(usize, usize, usize, usize)> {
        let mut found = None;
        for (i, t) in d.iter().enumerate() {
            if t[..3].iter().all(|&c| c == 0.0) {
                continue;
            }
            let (x, y) = (i % WIDTH, i / WIDTH);
            let (x0, x1, y0, y1) = found.unwrap_or((x, x, y, y));
            found = Some((x0.min(x), x1.max(x), y0.min(y), y1.max(y)));
        }
        found
    }

    /// The fit's error (spec §4.5, `fit_scales.py`): the mean absolute
    /// difference, over the 3 channels and every pixel p of `dst`'s nonzero box,
    /// between `src` scaled by `s` and `dst`.
    fn pair_error(src: &[[f32; 4]], dst: &[[f32; 4]], s: (f32, f32)) -> f64 {
        let (x0, x1, y0, y1) = nonzero_box(dst).expect("a delta with pixels");
        let mut sum = 0.0f64;
        for y in y0..=y1 {
            for x in x0..=x1 {
                let w = sample_scaled(src, s, x as f32 + 0.5, y as f32 + 0.5);
                let t = dst[y * WIDTH + x];
                sum += (0..3).map(|j| f64::from((w[j] - t[j]).abs())).sum::<f64>();
            }
        }
        sum / (3 * (x1 - x0 + 1) * (y1 - y0 + 1)) as f64
    }

    /// The 40 deltas D_k = lin(PAL[F_k]) − lin(PAL[B]) per pixel, linear RGB, alpha 0: the CPU picture the scales were fitted on.
    fn cached() -> &'static [Vec<[f32; 4]>] {
        static D: std::sync::OnceLock<Vec<Vec<[f32; 4]>>> = std::sync::OnceLock::new();
        D.get_or_init(|| {
            let lin = anim::palette().map(|rgb| rgb.map(srgb::decode6));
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
        })
    }

    /// Spec §5: for every pair the pinned scale's error is at most a plain
    /// crossfade's (S = 1), and no pinned scale sits on an upper grid bound.
    #[test]
    fn the_pinned_scales_beat_or_tie_a_crossfade_and_are_off_the_bounds() {
        let d = cached();
        let mut worse = Vec::new();
        for (k, &s) in SCALES.iter().enumerate() {
            let (ux, uy) = grid_upper(k);
            assert!(s.0 >= 1.0 && s.1 >= 1.0, "pair {k}");
            assert!(s.0 != ux && s.1 != uy, "pair {k}: {s:?} on a bound");
            let e = pair_error(&d[k], &d[k + 1], s);
            let e1 = pair_error(&d[k], &d[k + 1], (1.0, 1.0));
            if e > e1 {
                worse.push((k, e, e1));
            }
        }
        assert!(worse.is_empty(), "pairs worse than S = 1: {worse:?}");
    }

    /// Mean (crossfade, warp) error predicting each interior frame k + 1,
    /// k = 1..=37, from D_k and D_{k+2} at α = ½ with S = S_k·S_{k+1} at half
    /// powers, over D_{k+2}'s nonzero box (`midframe.py`'s pair-fitted rows).
    fn pair_fitted_mid_frames() -> (f64, f64) {
        let d = cached();
        let (mut xf, mut warp) = (0.0, 0.0);
        for k in 1..=37 {
            let s = (
                (SCALES[k].0 * SCALES[k + 1].0).sqrt(),
                (SCALES[k].1 * SCALES[k + 1].1).sqrt(),
            );
            let inv = (1.0 / s.0, 1.0 / s.1);
            let (a, t, c) = (&d[k], &d[k + 1], &d[k + 2]);
            let (x0, x1, y0, y1) = nonzero_box(c).unwrap();
            let (mut ec, mut ew) = (0.0f64, 0.0f64);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let wa = sample_scaled(a, s, px, py);
                    let wc = sample_scaled(c, inv, px, py);
                    let i = y * WIDTH + x;
                    for j in 0..3 {
                        ec += f64::from(((a[i][j] + c[i][j]) / 2.0 - t[i][j]).abs());
                        ew += f64::from(((wa[j] + wc[j]) / 2.0 - t[i][j]).abs());
                    }
                }
            }
            let n = (3 * (x1 - x0 + 1) * (y1 - y0 + 1)) as f64;
            xf += ec / n;
            warp += ew / n;
        }
        (xf / 37.0, warp / 37.0)
    }

    /// `midframe.py`'s pair-fitted warp / crossfade ratio in linear light,
    /// 0.6142 (2026-11-02: warp 0.009223, crossfade 0.015015, hold 0.019924
    /// over the 37 frames), plus 0.1 of margin.
    const MID_FRAME_THRESHOLD: f64 = 0.7142;

    /// Spec §5: on the 37 interior frames the pair-fitted warp
    /// predicts the real frame with less error than [`MID_FRAME_THRESHOLD`]
    /// times a crossfade's.
    #[test]
    fn the_pair_fitted_warp_predicts_mid_frames_better_than_a_crossfade() {
        let (xf, warp) = pair_fitted_mid_frames();
        assert!(
            warp < MID_FRAME_THRESHOLD * xf,
            "warp {warp} crossfade {xf}: ratio {}",
            warp / xf
        );
    }

    /// Spec §4.5: at α = 0 the in-between is D_k exactly at pixel centres, at
    /// α = 1 D_{k+1}; k = 39 at α = 0 is D_39.
    #[test]
    fn the_inbetween_meets_the_frames_at_whole_positions() {
        let d = cached();
        for k in [0, 1, 5, 15, 38, 39] {
            for i in (0..WIDTH * HEIGHT).step_by(13) {
                let (x, y) = ((i % WIDTH) as f32 + 0.5, (i / WIDTH) as f32 + 0.5);
                assert_eq!(inbetween(d, k, 0.0, x, y), d[k][i], "k {k} pixel {i}");
                if k < 39 {
                    assert_eq!(inbetween(d, k, 1.0, x, y), d[k + 1][i], "k {k} pixel {i}");
                }
            }
        }
    }

    #[test]
    fn the_bilinear_sampler_interpolates_and_clamps() {
        let mut d = vec![[0.0f32; 4]; WIDTH * HEIGHT];
        d[0] = [1.0, 2.0, 3.0, 0.0];
        d[1] = [3.0, 2.0, 1.0, 0.0];
        assert_eq!(sample_bilinear(&d, 0.5, 0.5), d[0]);
        assert_eq!(sample_bilinear(&d, 1.0, 0.5), [2.0, 2.0, 2.0, 0.0]);
        // Clamp-to-edge: left of and above texel 0 is texel 0.
        assert_eq!(sample_bilinear(&d, -5.0, -5.0), d[0]);
        assert_eq!(sample_bilinear(&d, 0.0, 0.5), d[0]);
        d[WIDTH * HEIGHT - 1] = [4.0; 4];
        assert_eq!(sample_bilinear(&d, 400.0, 300.0), [4.0; 4]);
    }
}
