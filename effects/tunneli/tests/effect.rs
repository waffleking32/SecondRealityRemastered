//! The whole `Tunneli` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};
use tunneli::Tunneli;

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, effect: &mut Tunneli, ticks: f64, w: u32, h: u32) -> Vec<u8> {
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

#[test]
fn the_effect_is_tunneli_and_lasts_1061_ticks() {
    let effect = Tunneli::new(Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "tunneli");
    assert!((effect.duration().ticks() - 1061.0).abs() < 1e-9);
}

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let mut fresh = Tunneli::new(style);
            let direct = render(&gpu, &mut fresh, 700.5, w, h);
            let mut used = Tunneli::new(style);
            for tick in [0.0, 300.0, 1000.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 700.5, w, h);
            assert!(direct.chunks(4).any(|p| !is_black(p)), "{style:?} {w}x{h}");
            assert!(direct == after, "{style:?} {w}x{h}");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        let mut effect = Tunneli::new(style);
        let (w, h) = SHAPES[0];
        let last = render(&gpu, &mut effect, 1060.9, w, h);
        assert!(last.chunks(4).all(is_black), "{style:?}: not black");
        assert!(render(&gpu, &mut effect, 1061.0, w, h) == last, "{style:?}");
        assert!(render(&gpu, &mut effect, 2000.0, w, h) == last, "{style:?}");
    }
}

/// Tick 300 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = Tunneli::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 300.0, w, h);
        golden::check(&format!("tunneli-300-{style_name}-{w}x{h}"), w, h, &rgba);
    }
}
