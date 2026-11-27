//! The rings keep one shape on screen in every frame shape (review round 5,
//! ruling R5-T1): "The aspect of the circle in TUNNELI should not change. The
//! circle aspect should not change with the display."
//!
//! A ring's 64 dots sit at equal angles on an ellipse, so the second moments
//! of their light give its semi-axes exactly: `var_x = a²/2`, `var_y = b²/2`.
//! The on-screen width:height is `√(var_x / var_y)`. The original's ring on
//! its 4:3 display is `1.7 : 1.2` (`1.7·z` pixels wide, `z` rows of 1.2
//! pixel-widths tall), 1.4167.

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, render_to_rgba_samples, require_adapter, srgb};
use tunneli::chain::Ramp;
use tunneli::dots::dots;
use tunneli::pass::{TunneliPass, view_transform};
use tunneli::rings::Ring;

/// The original's ring aspect on a 4:3 display.
const ORIGINAL: f64 = 1.7 / 1.2;

/// 16:9, 9:16, 4:3, 1:1 and 64:27 (21:9).
const SHAPES: [(u32, u32); 5] = [
    (3840, 2160),
    (2160, 3840),
    (1440, 1080),
    (1080, 1080),
    (2560, 1080),
];

/// A lone smooth ring at depth `d`, centred (no bend).
fn ring(d: f64) -> Ring {
    Ring {
        record: 0,
        depth: d,
        offset: [0.0, 0.0],
        ramp: Ramp::Bright,
        grey: 63.0,
        alpha: 1.0,
    }
}

/// Width:height of weighted points `(x, y, w)` from their second moments.
fn aspect(points: impl Iterator<Item = (f64, f64, f64)>) -> f64 {
    let points: Vec<_> = points.collect();
    let w: f64 = points.iter().map(|p| p.2).sum();
    let mx = points.iter().map(|p| p.0 * p.2).sum::<f64>() / w;
    let my = points.iter().map(|p| p.1 * p.2).sum::<f64>() / w;
    let vx = points.iter().map(|p| (p.0 - mx).powi(2) * p.2).sum::<f64>() / w;
    let vy = points.iter().map(|p| (p.1 - my).powi(2) * p.2).sum::<f64>() / w;
    (vx / vy).sqrt()
}

/// The ring's aspect as smooth's view transform puts its dot centres on the
/// output's pixels (unclipped, so the camera's ring counts too).
fn projected_aspect(d: f64, w: u32, h: u32) -> f64 {
    let frame = Framing {
        width: w,
        height: h,
    };
    let t = view_transform(&frame, Style::Smooth);
    aspect(dots(&[ring(d)], 0.0, Style::Smooth).into_iter().map(|dot| {
        let [nx, ny] = t.apply(dot.x, dot.y);
        (
            (f64::from(nx) + 1.0) * 0.5 * f64::from(w),
            (1.0 - f64::from(ny)) * 0.5 * f64::from(h),
            1.0,
        )
    }))
}

#[test]
fn smooth_rings_keep_the_originals_aspect_in_every_frame_shape() {
    for (w, h) in SHAPES {
        for d in [6.0, 20.0, 80.0] {
            let a = projected_aspect(d, w, h);
            assert!(
                (a / ORIGINAL - 1.0).abs() < 0.01,
                "{w}x{h} d {d}: ring width:height {a:.4}, not {ORIGINAL:.4}"
            );
        }
    }
}

/// The ring as drawn: its pixels' linear light.
fn drawn_aspect(gpu: &Gpu, pass: &TunneliPass, d: f64, w: u32, h: u32) -> f64 {
    let frame = Framing {
        width: w,
        height: h,
    };
    let dots = dots(&[ring(d)], 0.0, Style::Smooth);
    let rgba = render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &dots, &frame, Style::Smooth)
    });
    // Nothing of the ring may be cut off by the frame's edges.
    let (wu, hu) = (w as usize, h as usize);
    for (i, p) in rgba.chunks(4).enumerate() {
        let (y, x) = (i / wu, i % wu);
        let edge = x == 0 || y == 0 || x == wu - 1 || y == hu - 1;
        assert!(!edge || p[0] == 0, "{w}x{h} d {d}: clipped at ({x}, {y})");
    }
    // Each dot's centre: the light-weighted centroid of its pixels (the dots
    // are several pixels apart). The centres then count alike: a dot's summed
    // coverage varies a few per cent with where it falls on the pixel grid
    // (`tunneli.wgsl`), which would bias light-weighted moments by about 1%.
    let light: Vec<f64> = rgba
        .chunks(4)
        .map(|p| f64::from(srgb::decode(f32::from(p[0]) / 255.0)))
        .collect();
    let mut seen = vec![false; wu * hu];
    let mut centres = Vec::new();
    for start in 0..wu * hu {
        if seen[start] || light[start] <= 0.0 {
            continue;
        }
        let (mut sw, mut sx, mut sy) = (0.0, 0.0, 0.0);
        let mut stack = vec![start];
        seen[start] = true;
        while let Some(i) = stack.pop() {
            let (y, x) = (i / wu, i % wu);
            sw += light[i];
            sx += light[i] * (x as f64 + 0.5);
            sy += light[i] * (y as f64 + 0.5);
            for (nx, ny) in [
                (x + 1, y),
                (x.wrapping_sub(1), y),
                (x, y + 1),
                (x, y.wrapping_sub(1)),
            ] {
                let j = ny.wrapping_mul(wu).wrapping_add(nx);
                if nx < wu && ny < hu && !seen[j] && light[j] > 0.0 {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        centres.push((sx / sw, sy / sw, 1.0));
    }
    assert_eq!(centres.len(), dots.len(), "{w}x{h} d {d}: dots touch");
    aspect(centres.into_iter())
}

/// The same on the GPU: a near ring (d = 50, the nearest whole ring every
/// frame shape shows unclipped) and the far ring (d = 80), drawn alone,
/// agree within 1% across the five frame shapes (at half of their 4K
/// size).
#[test]
fn drawn_rings_keep_one_aspect_in_every_frame_shape() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    for d in [50.0, 80.0] {
        let measured: Vec<f64> = SHAPES
            .iter()
            .map(|&(w, h)| drawn_aspect(&gpu, &pass, d, w / 2, h / 2))
            .collect();
        let four_three = measured[2];
        for (&(w, h), &a) in SHAPES.iter().zip(&measured) {
            assert!(
                (a / four_three - 1.0).abs() < 0.01,
                "d {d} {w}x{h}: {a:.4}, 4:3 {four_three:.4} (all {measured:.4?})"
            );
            assert!(
                (a / ORIGINAL - 1.0).abs() < 0.01,
                "d {d} {w}x{h}: {a:.4}, not {ORIGINAL:.4}"
            );
        }
    }
}
