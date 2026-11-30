//! Helpers shared by LNS&ZOOM's test files.

#![allow(dead_code, reason = "each test file uses a subset")]

use lnszoom::classic::{classic_grid, grid_for};
use lnszoom::palette::classic_palette;
use lnszoom::pass::{Draw, LnszoomPass, ROT, SmoothUniforms, smooth_uniforms_with, view_transform};
use lnszoom::rotozoom::smooth_params;
use lnszoom::textures::{PAINTED_X, PAINTED_Y};
use lnszoom::timeline::ROT_START;
use srr_core::Framing;
use srr_gpu::golden::pixel;
use srr_gpu::{Gpu, SAMPLES, render_to_rgba_samples};

/// The picture's painted bounds in picture pixels, as half-open ranges:
/// `[x0, y0]` to `[x1, y1]` (columns 47–282, rows 6–189).
pub const PAINTED: ([f64; 2], [f64; 2]) = (
    [PAINTED_X.0 as f64, PAINTED_Y.0 as f64],
    [(PAINTED_X.1 + 1) as f64, (PAINTED_Y.1 + 1) as f64],
);

/// The interior rule (sharp-pixels spec §6.3): a source position `s` whose
/// footprint `f` lies inside one source pixel.
pub fn interior(s: f64, f: f64) -> bool {
    let fr = s - s.floor();
    fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
}

/// Smooth's frame at `tick` through `pass`, its rotozoomer tilted when `tilt`.
pub fn smooth(gpu: &Gpu, pass: &mut LnszoomPass, tick: f64, tilt: bool, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing::new(w, h);
    let u = smooth_uniforms_with(tick, &frame, pass.face_scale(), tilt);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &frame, Draw::Smooth(u))
    })
}

/// Classic's frame at `tick` through `pass`, over the whole covering grid.
pub fn classic(gpu: &Gpu, pass: &mut LnszoomPass, tick: i64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing::new(w, h);
    let grid = grid_for(&frame);
    let cells = classic_grid(tick, &grid);
    let palette = classic_palette(tick);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        let draw = Draw::Classic {
            grid: &grid,
            cells: &cells,
            palette: &palette,
        };
        pass.draw(gpu, enc, target, &frame, draw)
    })
}

/// The frame's top-left corner in reference units and the units an output pixel spans:
/// `fit_inside(320, 240)` centred on (160, 120).
pub fn frame_origin(frame: &Framing) -> (f64, f64, f64) {
    let upp = f64::from(view_transform(frame).units_per_px);
    let left = 160.0 - upp * f64::from(frame.width) / 2.0;
    let top = 120.0 - upp * f64::from(frame.height) / 2.0;
    (left, top, upp)
}

/// Asserts that every output pixel of smooth's face frame `rgba` (drawn with uniforms `u`) whose
/// centre, widened by `reach` picture pixels on each axis, lies outside the painted bounds is
/// black, skipping the ball. Returns the border pixels checked and the lit pixels inside.
pub fn assert_black_outside_painted(
    rgba: &[u8],
    frame: &Framing,
    u: &SmoothUniforms,
    reach: [f64; 2],
    what: &str,
) -> (usize, usize) {
    let (left, top, upp) = frame_origin(frame);
    let ball = (u.fade_in > 0.0).then_some(u.centre.map(f64::from));
    let (mut border, mut painted) = (0usize, 0usize);
    for py in 0..frame.height as usize {
        for px in 0..frame.width as usize {
            let r = [
                left + (px as f64 + 0.5) * upp,
                top + (py as f64 + 0.5) * upp,
            ];
            if ball.is_some_and(|c| (r[0] - c[0]).hypot(r[1] - c[1]) < 62.0) {
                continue;
            }
            let x = [r[0] - reach[0], r[0] + reach[0]];
            let y = [r[1] / 1.2 - reach[1], r[1] / 1.2 + reach[1]];
            let outside = x[1] <= PAINTED.0[0]
                || x[0] >= PAINTED.1[0]
                || y[1] <= PAINTED.0[1]
                || y[0] >= PAINTED.1[1];
            let got = pixel(rgba, frame.width, px, py);
            if outside {
                border += 1;
                assert_eq!(
                    got,
                    [0; 3],
                    "{what} ({px}, {py}) = picture ({:.1}, {:.1})",
                    r[0],
                    r[1] / 1.2
                );
            } else {
                painted += usize::from(got != [0; 3]);
            }
        }
    }
    (border, painted)
}

/// The flat rotozoomer's most zoomed-out tick in `frame` at which a face of `face_scale` is still
/// at its level 0, with no flash and no whitening, and its zoom (`|(XA, YA)|`) at most `limit`.
pub fn magnified_rot_tick(frame: &Framing, face_scale: u32, limit: f64) -> i64 {
    let zoom = |tick: i64| {
        let p = smooth_params((tick - ROT_START) as f64);
        p[2].hypot(p[3])
    };
    (ROT_START..3195)
        .filter(|&t| {
            let u = smooth_uniforms_with(t as f64, frame, face_scale, true);
            u.phase == ROT
                && u.flash == 0.0
                && u.whiten == 0.0
                && u.lod_rot == 0.0
                && u.tilt == [0.0; 4]
                && zoom(t) <= limit
        })
        .max_by(|a, b| zoom(*a).total_cmp(&zoom(*b)))
        .expect("a flat, magnified rotozoomer tick with no flash and no whitening")
}

/// The flat rotozoomer's footprint in texels per output pixel of `upp` units, for its
/// parameters `k`: the gradient lengths of the affine map (spec §4.7), as `lnszoom.wgsl`'s
/// `rotozoom` computes it.
pub fn affine_footprint(k: [f64; 4], upp: f64) -> (f64, f64) {
    let q = (307.0 / 256.0) / 1.2;
    (
        upp / 2048.0 * k[3].hypot(k[2] * q),
        upp / 2048.0 * k[2].hypot(k[3] * q),
    )
}
