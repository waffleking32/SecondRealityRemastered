//! The `lnszoom-tilt` experiment on the GPU (review round 4): off, and wherever the plane is
//! flat, it is today's frame byte for byte; on, the tilted plane is the CPU reference's
//! (`tilt::ground`), black above the horizon; and its golden frames.

use lnszoom::Lnszoom;
use lnszoom::palette::to_rgb8;
use lnszoom::pass::{
    Draw, LnszoomPass, ROT, smooth_uniforms, smooth_uniforms_with, view_transform,
};
use lnszoom::rotozoom::smooth_params;
use lnszoom::tilt::{tilt_at, tilt_uv};
use lnszoom::timeline::ROT_START;
use srr_core::{Effect, Experiment, Experiments, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
/// k 700 (50°, close in) and k 1600 (58° easing down, the far zoom-out).
const GOLDEN_TICKS: [i64; 2] = [1896, 2796];

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

fn tilted() -> Experiments {
    Experiments::NONE.with(Experiment::LnszoomTilt)
}

fn render_effect(gpu: &Gpu, effect: &mut Lnszoom, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = framing(w, h);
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
    let frame = framing(w, h);
    let u = smooth_uniforms_with(tick, &frame, pass.face_scale(), tilt);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &frame, Draw::Smooth(u))
    })
}

fn pixel(rgba: &[u8], w: u32, x: usize, y: usize) -> [u8; 3] {
    let at = (y * w as usize + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

/// Off, the uniforms are the default look's at every tick; on, they differ only in the tilt's
/// lanes and only while the plane is tilted.
#[test]
fn the_experiment_changes_only_the_tilted_frames_uniforms() {
    for (w, h) in [(320, 180), (180, 320), (3840, 2160), (900, 900)] {
        let f = framing(w, h);
        let mut tick = -3.0;
        while tick < 3300.0 {
            let plain = smooth_uniforms(tick, &f, 1);
            assert_eq!(smooth_uniforms_with(tick, &f, 1, false), plain);
            assert_eq!((plain.tilt, plain.fog), ([0.0; 4], 0.0), "tick {tick}");
            let on = smooth_uniforms_with(tick, &f, 1, true);
            let k = tick - ROT_START as f64;
            let tilting = plain.phase == ROT && tilt_at(k, &f, 1.0).is_some();
            assert_eq!(on.tilt[0] > 0.0, tilting, "tick {tick}");
            assert_eq!(
                lnszoom::pass::SmoothUniforms {
                    tilt: [0.0; 4],
                    fog: 0.0,
                    ..on
                },
                plain,
                "tick {tick}"
            );
            tick += 7.3;
        }
    }
}

/// With the experiment off, or on where the plane is flat (before k 264, from k 1816, and every
/// other phase), the effect draws the default frame byte for byte; on and tilted it differs.
#[test]
fn flat_frames_are_todays_byte_for_byte() {
    let Some(gpu) = require_adapter() else { return };
    for (w, h) in SHAPES {
        let mut plain = Lnszoom::new(Style::Smooth);
        let mut off = Lnszoom::with_experiments(Style::Smooth, Experiments::NONE);
        let mut on = Lnszoom::with_experiments(Style::Smooth, tilted());
        assert!(!plain.tilt() && !off.tilt() && on.tilt());
        for tick in [20.0, 1000.0, 1200.5, 1459.0, 1460.0, 3012.0, 3100.0, 3195.5] {
            let want = render_effect(&gpu, &mut plain, tick, w, h);
            assert!(
                render_effect(&gpu, &mut off, tick, w, h) == want,
                "off {tick} {w}x{h}"
            );
            assert!(
                render_effect(&gpu, &mut on, tick, w, h) == want,
                "on {tick} {w}x{h}"
            );
        }
        for tick in [1500.0, 2448.0, 2796.0] {
            let want = render_effect(&gpu, &mut plain, tick, w, h);
            assert!(
                render_effect(&gpu, &mut off, tick, w, h) == want,
                "off {tick} {w}x{h}"
            );
            assert!(
                render_effect(&gpu, &mut on, tick, w, h) != want,
                "on {tick} {w}x{h}"
            );
        }
        // Classic ignores the experiment.
        let mut classic = Lnszoom::new(Style::Classic);
        let mut classic_on = Lnszoom::with_experiments(Style::Classic, tilted());
        for tick in [1500.0, 2448.0] {
            let want = render_effect(&gpu, &mut classic, tick, w, h);
            assert!(
                render_effect(&gpu, &mut classic_on, tick, w, h) == want,
                "classic {tick}"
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
            let on = smooth_uniforms_with(tick, &framing(w, h), 1, true);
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

/// The interior rule (sharp-pixels spec §6.3).
fn interior(s: f64, f: f64) -> bool {
    let fr = s - s.floor();
    fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
}

/// The near floor (below the hinge row: no fog) is `rotpic`'s own pixels where the CPU
/// reference of the tilted mapping puts them: every output pixel whose footprint lies inside one
/// texel is that texel's palette colour. The far floor and the sky: the light the reference
/// gives, so black above the horizon, at 16:9 and 9:16.
#[test]
fn the_tilted_floor_is_the_cpu_reference() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    let d = lnszoom::data::data();
    // k 700: 50°, magnified, no flash and no whitening.
    let tick = 1896.0;
    for (w, h) in [(1600u32, 900u32), (900, 1600)] {
        let frame = framing(w, h);
        let u = smooth_uniforms_with(tick, &frame, 1, true);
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

#[test]
fn tilted_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    for tick in GOLDEN_TICKS {
        for (w, h) in SHAPES {
            let rgba = render_pass(&gpu, &mut pass, tick as f64, true, w, h);
            golden::check(&format!("lnszoom-tilt-{tick}-smooth-{w}x{h}"), w, h, &rgba);
        }
    }
}

/// The far field's temporal stability, measured (review round 4: shimmer at the far zoom-out).
/// Renders 120 fps runs at 3840×2160 and 2160×3840 around k 1400–1700 and prints, per depth
/// band, how much the mean display value (0–255) of each 4-row strip across the whole frame
/// changes from one frame to the next, relative to its mean. On the tilted floor a row is a line
/// of one depth through dozens of tiles, so a well-filtered floor keeps a steady strip mean
/// however fast it moves, while shimmer and moiré make it beat. Today's flat frames, over the
/// same strips, are the yardstick. Slow; run with
/// `cargo test --release -p lnszoom --test tilt -- --ignored --nocapture`.
/// `SRR_TILT_FOG` overrides the fog density for a trial.
#[test]
#[ignore]
fn far_field_flicker() {
    const S: usize = 4;
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    let fog = std::env::var("SRR_TILT_FOG")
        .ok()
        .and_then(|s| s.parse::<f32>().ok());
    for (w, h) in [(3840u32, 2160u32), (2160, 3840)] {
        let frame = framing(w, h);
        let upp = f64::from(view_transform(&frame).units_per_px);
        let top = 120.0 - upp * f64::from(h) / 2.0;
        let strips = h as usize / S;
        for k0 in [1400.0, 1500.0, 1607.0, 1700.0] {
            let step = 70.086 / 120.0;
            let tilt = tilt_at(k0, &frame, upp).unwrap();
            // Bands by the depth at a strip's centre at the run's start.
            let bands: Vec<Option<usize>> = (0..strips)
                .map(|j| {
                    let g = tilt.ground([160.0, top + ((j * S + S / 2) as f64) * upp]);
                    if tilt.light(&g, upp) < 0.02 {
                        None
                    } else if g.z < 1.0 {
                        Some(0usize)
                    } else if g.z < 2.0 {
                        Some(1)
                    } else if g.z < 4.0 {
                        Some(2)
                    } else {
                        Some(3)
                    }
                })
                .collect();
            let strip_means = |rgba: &[u8]| -> Vec<f64> {
                let mut m = vec![0.0; strips];
                for (y, row) in rgba.chunks(4 * w as usize).take(strips * S).enumerate() {
                    let sum: u64 = row
                        .chunks(4)
                        .map(|p| u64::from(p[0]) + u64::from(p[1]) + u64::from(p[2]))
                        .sum();
                    m[y / S] += sum as f64 / (3.0 * f64::from(w) * S as f64);
                }
                m
            };
            let mut change = [[0.0f64; 4]; 2];
            let mut level = [[0.0f64; 4]; 2];
            let mut counts = [0usize; 4];
            for (which, tilt_on) in [(0usize, false), (1, true)] {
                let mut last: Option<Vec<f64>> = None;
                for i in 0..32 {
                    let tick = ROT_START as f64 + k0 + f64::from(i) * step;
                    let mut u = smooth_uniforms_with(tick, &frame, 1, tilt_on);
                    if let (Some(f), true) = (fog, tilt_on) {
                        u.fog = f;
                    }
                    let rgba = render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
                        pass.draw(&gpu, enc, target, &frame, Draw::Smooth(u))
                    });
                    let m = strip_means(&rgba);
                    if let Some(a) = &last {
                        for (j, band) in bands.iter().enumerate() {
                            let Some(band) = *band else { continue };
                            change[which][band] += (m[j] - a[j]).abs();
                            level[which][band] += m[j];
                            if which == 0 {
                                counts[band] += 1;
                            }
                        }
                    }
                    last = Some(m);
                }
            }
            let row = |which: usize| {
                (0..4)
                    .map(|b| {
                        if counts[b] == 0 {
                            return "-".to_string();
                        }
                        let n = counts[b] as f64;
                        let (c, l) = (change[which][b] / n, level[which][b] / n);
                        format!("{c:.2}/{l:.1} ({:.2}%)", 100.0 * c / l.max(1e-9))
                    })
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            println!(
                "{w}x{h} k {k0} ({:.1}°): strips per band [z<1, 1-2, 2-4, >=4 lit] {:?}",
                lnszoom::tilt::tilt_deg(k0),
                counts.map(|n| n / 31)
            );
            println!("  flat {}\n  tilt {}", row(0), row(1));
        }
    }
}
