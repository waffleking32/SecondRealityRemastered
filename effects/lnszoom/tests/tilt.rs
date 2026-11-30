//! Smooth's tilted floor on the GPU: wherever the plane is flat the effect draws the flat
//! rotozoomer byte for byte; tilted, the plane is the CPU reference's (`tilt::ground`), black
//! above the horizon; classic is the original's flat rotozoom whatever the tick. The tilted
//! golden frames are in `lnszoom_golden.rs`.

mod common;

use common::interior;
use lnszoom::Lnszoom;
use lnszoom::classic::{classic_grid, grid_for};
use lnszoom::palette::{classic_palette, to_rgb8};
use lnszoom::pass::{
    Draw, LnszoomPass, ROT, smooth_uniforms, smooth_uniforms_with, view_transform,
};
use lnszoom::rotozoom::smooth_params;
use lnszoom::tilt::{tilt_at, tilt_uv};
use lnszoom::timeline::ROT_START;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::golden::pixel;
use srr_gpu::{Gpu, SAMPLES, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

fn render_effect(gpu: &Gpu, effect: &mut Lnszoom, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing::new(w, h);
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &Time::from_ticks(ticks), &frame)
    })
}

fn render_pass(
    gpu: &Gpu,
    pass: &mut LnszoomPass,
    tick: f64,
    tilt: bool,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let frame = Framing::new(w, h);
    let u = smooth_uniforms_with(tick, &frame, pass.face_scale(), tilt);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &frame, Draw::Smooth(u))
    })
}

/// The default uniforms are the tilted ones; against the flat mapping they differ only in the
/// tilt's lanes and only while the plane is tilted.
#[test]
fn the_tilt_changes_only_the_tilted_frames_uniforms() {
    for (w, h) in [(320, 180), (180, 320), (3840, 2160), (900, 900)] {
        let f = Framing::new(w, h);
        let mut tick = -3.0;
        while tick < 3300.0 {
            let flat = smooth_uniforms_with(tick, &f, 1, false);
            assert_eq!(flat.tilt, [0.0; 4], "tick {tick}");
            let on = smooth_uniforms(tick, &f, 1);
            let k = tick - ROT_START as f64;
            let tilting = flat.phase == ROT && tilt_at(k, &f, 1.0).is_some();
            assert_eq!(on.tilt[0] > 0.0, tilting, "tick {tick}");
            assert_eq!(
                lnszoom::pass::SmoothUniforms {
                    tilt: [0.0; 4],
                    ..on
                },
                flat,
                "tick {tick}"
            );
            tick += 7.3;
        }
    }
}

/// Where the plane is flat (before k 264, from k 1816, and every other phase) smooth draws the
/// flat mapping byte for byte; tilted it differs. Classic draws the original's flat rotozoom
/// (its CPU grid) at every tick, tilted span included.
#[test]
fn flat_frames_are_the_flat_mapping_byte_for_byte() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    for (w, h) in SHAPES {
        let mut smooth = Lnszoom::new(Style::Smooth);
        for tick in [20.0, 1000.0, 1200.5, 1459.0, 1460.0, 3012.0, 3100.0, 3195.5] {
            let flat = render_pass(&gpu, &mut pass, tick, false, w, h);
            assert!(
                render_effect(&gpu, &mut smooth, tick, w, h) == flat,
                "flat {tick} {w}x{h}"
            );
        }
        for tick in [1500.0, 2448.0, 2796.0] {
            let flat = render_pass(&gpu, &mut pass, tick, false, w, h);
            let tilted = render_pass(&gpu, &mut pass, tick, true, w, h);
            let got = render_effect(&gpu, &mut smooth, tick, w, h);
            assert!(got == tilted, "tilted {tick} {w}x{h}");
            assert!(got != flat, "flat at {tick} {w}x{h}");
        }
        let mut classic = Lnszoom::new(Style::Classic);
        let frame = Framing::new(w, h);
        for tick in [1500i64, 1896, 2448, 2796] {
            let grid = grid_for(&frame);
            let cells = classic_grid(tick, &grid);
            let palette = classic_palette(tick);
            let want = render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
                let draw = Draw::Classic {
                    grid: &grid,
                    cells: &cells,
                    palette: &palette,
                };
                pass.draw(&gpu, enc, target, &frame, draw)
            });
            assert!(
                render_effect(&gpu, &mut classic, tick as f64, w, h) == want,
                "classic {tick} {w}x{h}"
            );
        }
    }
}

/// No pop where the tilt starts and ends: just inside its span (k 264.05 and 1815.95, a few
/// millionths of a degree) the tilted path draws the flat frame of the same instant, up to the
/// rounding of the two paths (the derivatives' footprint against the analytic one).
#[test]
fn the_tilt_starts_and_ends_without_a_pop() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    for (w, h) in [(640u32, 360u32), (360, 640)] {
        for tick in [1460.05, 3011.95] {
            let on = smooth_uniforms(tick, &Framing::new(w, h), 1);
            assert!(
                on.tilt[0] > 0.0 && on.tilt[0] < 1e-6,
                "tick {tick}: {:?}",
                on.tilt
            );
            let flat = render_pass(&gpu, &mut pass, tick, false, w, h);
            let tilted = render_pass(&gpu, &mut pass, tick, true, w, h);
            let off = flat
                .chunks(4)
                .zip(tilted.chunks(4))
                .filter(|(a, b)| a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 3))
                .count();
            assert!(
                off * 1000 <= (w * h) as usize,
                "{w}x{h} tick {tick}: {off} pixels off by more than 3/255"
            );
        }
    }
}

/// The near floor (below the hinge row: no fog) is `rotpic`'s own pixels where the CPU
/// reference of the tilted mapping puts them: every output pixel whose footprint lies inside one
/// texel is that texel's palette colour. The far floor and the sky: the light the reference
/// gives, so black above the horizon, at 16:9 and 9:16. The pass is built without art, so
/// `rotpic` is the original's pixels.
#[test]
fn the_tilted_floor_is_the_cpu_reference() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::with_art(&gpu, None);
    let d = lnszoom::data::data();
    // k 700: 50°, magnified, no flash and no whitening.
    let tick = 1896.0;
    for (w, h) in [(1600u32, 900u32), (900, 1600)] {
        let frame = Framing::new(w, h);
        let u = smooth_uniforms(tick, &frame, 1);
        assert_eq!((u.phase, u.flash, u.whiten), (ROT, 0.0, 0.0));
        let upp = f64::from(view_transform(&frame).units_per_px);
        let k = tick - ROT_START as f64;
        let params = smooth_params(k);
        let tilt = tilt_at(k, &frame, upp).unwrap();
        let rgba = render_pass(&gpu, &mut pass, tick, true, w, h);
        let left = 160.0 - upp * f64::from(w) / 2.0;
        let top = 120.0 - upp * f64::from(h) / 2.0;
        let horizon_row = ((tilt.horizon() - top) / upp).floor();
        let (mut near, mut checked, mut sky) = (0usize, 0usize, 0usize);
        for py in 0..h as usize {
            for px in 0..w as usize {
                let r = [
                    left + (px as f64 + 0.5) * upp,
                    top + (py as f64 + 0.5) * upp,
                ];
                let g = tilt.ground(r);
                if (py as f64) < horizon_row - 1.0 {
                    sky += 1;
                    assert_eq!(pixel(&rgba, w, px, py), [0; 3], "{w}x{h} sky ({px}, {py})");
                    continue;
                }
                if g.z > 1.0 {
                    continue;
                }
                near += 1;
                let at = |dx: f64, dy: f64| tilt_uv(params, &tilt, [r[0] + dx, r[1] + dy]);
                let (c, x, y) = (at(0.0, 0.0), at(upp, 0.0), at(0.0, upp));
                let fu = (x[0] - c[0]).hypot(y[0] - c[0]);
                let fv = (x[1] - c[1]).hypot(y[1] - c[1]);
                assert!(fu < 0.5 && fv < 0.5, "({px}, {py}): footprint ({fu}, {fv})");
                if !interior(c[0], fu) || !interior(c[1], fv) {
                    continue;
                }
                checked += 1;
                let (tu, tv) = (
                    c[0].floor().rem_euclid(256.0),
                    c[1].floor().rem_euclid(256.0),
                );
                let index = d.rotpic[tv as usize * 256 + tu as usize];
                let want = d.palette[usize::from(index)].map(to_rgb8);
                let got = pixel(&rgba, w, px, py);
                assert!(
                    got.iter().zip(want).all(|(&a, b)| a.abs_diff(b) <= 2),
                    "{w}x{h} ({px}, {py}) texel ({:.3}, {:.3}): {got:?}, want {want:?}",
                    c[0],
                    c[1]
                );
            }
        }
        assert!(near * 3 >= (w * h) as usize, "{w}x{h}: {near} near pixels");
        assert!(checked * 2 >= near, "{w}x{h}: {checked} interior of {near}");
        if h > w {
            assert!(sky > 10_000, "{w}x{h}: {sky} sky pixels");
        }
    }
}

/// At the peak, in 9:16 the horizon is in the top third and the band just under it is lit but
/// fogged: darker than the near floor and never brighter than it.
#[test]
fn the_far_floor_fades_into_the_horizon() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    let (w, h) = (360u32, 640u32);
    let rgba = render_pass(&gpu, &mut pass, 2600.0, true, w, h);
    let luma = |y0: usize, y1: usize| {
        let mut sum = 0.0;
        for y in y0..y1 {
            for x in 0..w as usize {
                let p = pixel(&rgba, w, x, y);
                sum += f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2]);
            }
        }
        sum / ((y1 - y0) as f64 * f64::from(w) * 3.0)
    };
    let sky = luma(0, 150);
    let far = luma(190, 250);
    let near = luma(450, 640);
    assert_eq!(sky, 0.0);
    assert!(far > 0.5 && far < 0.8 * near, "far {far}, near {near}");
}
