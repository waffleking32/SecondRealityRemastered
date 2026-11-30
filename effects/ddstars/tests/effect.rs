//! The whole `Ddstars` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use ddstars::Ddstars;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, effect: &mut Ddstars, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &Time::from_ticks(ticks), &frame)
    })
}

fn is_black(p: &[u8]) -> bool {
    p[..3] == [0, 0, 0]
}

/// The pixels whose channels differ by more than `step`/255.
fn differing(a: &[u8], b: &[u8], step: u8) -> usize {
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > step))
        .count()
}

/// The per-channel step two renders of one instant may differ by. Smooth
/// blends overlapping comets into 4 samples, and on Dozen (RTX 3090) two
/// renders from identical commands and data differ by 1/255 at a few pixels
/// (1-4 of 57,600 here): in 13 of 100 renders at tick 5,169.999, also with
/// additive blending in place of `Max` (64 of 100), never with 1 sample or
/// on lavapipe. Classic is exact on both, so it is held exactly. Any history
/// carried from frame to frame would differ by far more.
fn resolve_step(style: Style) -> u8 {
    match style {
        Style::Smooth => 1,
        Style::Classic => 0,
    }
}

#[test]
fn the_effect_is_ddstars_and_lasts_5170_ticks() {
    let effect = Ddstars::new(Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "ddstars");
    assert!((effect.duration().ticks() - 5170.0).abs() < 1e-9);
}

/// Equal, within [`resolve_step`].
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let mut fresh = Ddstars::new(style);
            let direct = render(&gpu, &mut fresh, 4000.5, w, h);
            let mut used = Ddstars::new(style);
            for tick in [0.0, 2900.0, 5100.0, 1500.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 4000.5, w, h);
            assert!(direct.chunks(4).any(|p| !is_black(p)), "{style:?} {w}x{h}");
            let differ = differing(&direct, &after, resolve_step(style));
            assert_eq!(differ, 0, "{style:?} {w}x{h}: {differ} pixels differ");
        }
    }
}

/// Equal, within [`resolve_step`].
#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        let mut effect = Ddstars::new(style);
        let (w, h) = SHAPES[0];
        let last = render(&gpu, &mut effect, 5169.999, w, h);
        assert!(last.chunks(4).any(|p| !is_black(p)), "{style:?}: black");
        for t in [5170.0, 9000.0] {
            let other = render(&gpu, &mut effect, t, w, h);
            let differ = differing(&last, &other, resolve_step(style));
            assert_eq!(differ, 0, "{style:?} tick {t}: {differ} pixels differ");
        }
    }
}

/// Tick 1600 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = Ddstars::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 1600.0, w, h);
        golden::check(&format!("ddstars-1600-{style_name}-{w}x{h}"), w, h, &rgba);
    }
}

/// The plan's performance number (reported, not a gate): `render`, submit
/// and wait through `Effect::render` for 120 frames at ticks 5,169.0 to
/// 5,169.99 (the densest frames), at 4K in both shapes and styles. Run with
/// `cargo test --release -p ddstars --test effect -- --ignored --nocapture`.
#[test]
#[ignore]
fn late_frames_at_4k() {
    let Some(gpu) = require_adapter() else { return };
    for (w, h) in [(3840, 2160), (2160, 3840)] {
        let target = srr_gpu::Target::new(&gpu, w, h, SAMPLES);
        let frame = Framing {
            width: w,
            height: h,
        };
        for (style, name) in STYLES {
            let mut effect = Ddstars::new(style);
            effect.prepare(&gpu, &frame);
            // One warm-up frame builds the size-dependent resources.
            effect.render(&gpu, &target, &Time::from_ticks(5169.0), &frame);
            gpu.device
                .poll(wgpu::PollType::wait_indefinitely())
                .expect("poll");
            let mut times = Vec::new();
            for k in 0..120 {
                let tick = 5169.0 + f64::from(k) * 0.99 / 119.0;
                let start = std::time::Instant::now();
                effect.render(&gpu, &target, &Time::from_ticks(tick), &frame);
                gpu.device
                    .poll(wgpu::PollType::wait_indefinitely())
                    .expect("poll");
                times.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            times.sort_by(f64::total_cmp);
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            eprintln!(
                "{w}x{h} {name}: mean {mean:.2} ms, median {:.2} ms, max {:.2} ms",
                times[times.len() / 2],
                times[times.len() - 1]
            );
        }
    }
}

/// Classic's grid is cut to the largest texture the GPU allows, so a frame
/// far wider or taller than 16:9 still renders.
#[test]
fn classic_renders_in_a_very_wide_or_tall_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Ddstars::new(Style::Classic);
    for (w, h) in [(100, 4000), (8000, 100)] {
        let rgba = render(&gpu, &mut effect, 2900.0, w, h);
        assert!(rgba.chunks(4).any(|p| !is_black(p)), "{w}x{h}");
    }
}
