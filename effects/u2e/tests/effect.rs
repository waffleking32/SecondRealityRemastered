//! The whole `U2e` effect: driven through `Effect`, into a 4-sample target
//! as the player and export create it.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};
use u2e::U2e;

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, effect: &mut U2e, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &Time::from_ticks(ticks), &frame)
    })
}

#[test]
fn the_effect_is_u2e_and_lasts_3899_ticks() {
    let effect = U2e::new(Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "u2e");
    assert!((effect.duration().ticks() - 3899.0).abs() < 1e-9);
}

/// Tick 3000 rendered cold equals tick 3000 rendered after other ticks: no
/// history (vertex buffer growth, uniforms, palette) carries between frames.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let mut fresh = U2e::new(style);
            let direct = render(&gpu, &mut fresh, 3000.0, w, h);
            let mut used = U2e::new(style);
            for tick in [0.0, 1000.0, 2000.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 3000.0, w, h);
            assert!(
                direct.chunks(4).any(|p| p[..3] != direct[..3]),
                "{style:?} {w}x{h}: a flat frame"
            );
            assert!(direct == after, "{style:?} {w}x{h}: frames differ");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        let mut effect = U2e::new(style);
        let (w, h) = SHAPES[0];
        let last = render(&gpu, &mut effect, 3898.9, w, h);
        assert!(
            last.chunks(4).all(|p| p[..3].iter().all(|&c| c >= 254)),
            "{style:?}: not white"
        );
        for t in [3899.0, 5000.0] {
            let other = render(&gpu, &mut effect, t, w, h);
            assert!(last == other, "{style:?} tick {t}: frames differ");
        }
    }
}

/// Tick 1400 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = U2e::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 1400.0, w, h);
        golden::check(&format!("u2e-1400-{style_name}-{w}x{h}"), w, h, &rgba);
    }
}
