//! The whole `U2a` effect: driven through `Effect`, into a 4-sample target
//! as the player and export create it.

use alku::Alku;
use srr_core::{Style, TICK_HZ, Time};
use srr_gpu::golden::{
    SHAPES, assert_end_holds, assert_pure_function_of_time, render_effect as render,
    render_effect_at,
};
use srr_gpu::{golden, require_adapter};
use u2a::U2a;

/// No history (vertex buffer growth, uniforms, the decal mesh) carries between frames.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, U2a::new, 1400.0, &[0.0, 1100.0, 1300.0]);
}

/// From the teardown (1551) the bare landscape holds, through the part's end and past it.
#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(&gpu, U2a::new, 1551.5, &[1552.0, 3000.0], |_, _, _, _| {});
}

/// Export determinism over a lead-in (spec §5): the exporter's frame times
/// (i / fps, at 120 fps) covering ticks 1050–1080, through two fresh effects,
/// give byte-identical frames. The exporter has no start offset, so this
/// renders those frames as its job would, through `Effect` and the same
/// 4-sample target. The whole-part 4K export is a hand check.
#[test]
fn two_fresh_effects_render_the_lead_in_identically() {
    let Some(gpu) = require_adapter() else { return };
    const FPS: f64 = 120.0;
    let first = (1050.0 / TICK_HZ * FPS).floor() as u64;
    let last = (1080.0 / TICK_HZ * FPS).ceil() as u64;
    let (w, h) = SHAPES[0];
    for style in Style::ALL {
        let mut runs = Vec::new();
        for _ in 0..2 {
            let mut effect = U2a::new(style);
            let frames: Vec<_> = (first..=last)
                .map(|i| {
                    let t = Time {
                        seconds: i as f64 / FPS,
                    };
                    render_effect_at(&gpu, &mut effect, t, w, h)
                })
                .collect();
            runs.push(frames);
        }
        assert!(
            runs[0][0].chunks(4).any(|p| p[..3] != runs[0][0][..3]),
            "{style:?}: a flat frame"
        );
        for (i, (a, b)) in runs[0].iter().zip(&runs[1]).enumerate() {
            assert!(
                a == b,
                "{style:?} frame {}: the two runs differ",
                first + i as u64
            );
        }
    }
}

/// Tick 1320 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = U2a::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 1320.0, w, h);
        golden::check(&format!("u2a-1320-{style}-{w}x{h}"), w, h, &rgba);
    }
}

/// ALKU's last frame (tick 5551) is U2A's first (tick 0): the landscape at
/// pan's end, in every shape and style, within the golden tolerance (≤ 0.5%
/// of pixels differ by more than 3/255). Smooth's few off-by-one pixels at 4K
/// come from ALKU's sRGB round trip around its fade. Measured on Mesa Dozen,
/// 2026-11-02: 0 pixels differ by more than 3/255 in every shape here, in
/// both styles; classic is the same lookup, so it is held to exactly 0.
///
/// The stars twinkle on one landscape clock across the hand-over: ALKU's
/// frame holds from its tick 5549 (`END`), and U2A's clock starts there.
#[test]
fn the_handover_is_seamless() {
    assert_eq!(landscape::stars::U2A_CLOCK, alku::timeline::END as f64);
    assert_eq!(landscape::stars::ALKU_CLOCK, 0.0);
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        for (w, h) in [(320, 180), (180, 320), (420, 180)] {
            let alku = render(&gpu, &mut Alku::new(style), 5551.0, w, h);
            let u2a = render(&gpu, &mut U2a::new(style), 0.0, w, h);
            assert!(
                u2a.chunks(4).any(|p| p[..3] != u2a[..3]),
                "{style:?} {w}x{h}: a flat frame"
            );
            let off = golden::differing_pixels(&alku, &u2a);
            let share = off as f64 / f64::from(w * h);
            eprintln!("{style:?} {w}x{h}: {off} pixels differ by more than 3/255");
            if style == Style::Classic {
                assert_eq!(off, 0, "classic {w}x{h}: pixels differ by more than 3/255");
            }
            assert!(
                share <= 0.005,
                "{style:?} {w}x{h}: {off} pixels ({:.3}%) differ by more than 3/255",
                share * 100.0
            );
        }
    }
}
