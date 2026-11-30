//! The whole `Minvball` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use minvball::Minvball;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, effect: &mut Minvball, ticks: f64, w: u32, h: u32) -> Vec<u8> {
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
fn the_effect_is_minvball_and_lasts_2580_ticks() {
    let effect = Minvball::new(Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "minvball");
    assert!((effect.duration().ticks() - 2580.0).abs() < 1e-9);
}

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let mut fresh = Minvball::new(style);
            let direct = render(&gpu, &mut fresh, 2200.5, w, h);
            let mut used = Minvball::new(style);
            for tick in [0.0, 600.0, 1500.0, 2400.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 2200.5, w, h);
            assert!(direct.chunks(4).any(|p| !is_black(p)), "{style:?} {w}x{h}");
            assert!(direct == after, "{style:?} {w}x{h}");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        let mut effect = Minvball::new(style);
        let (w, h) = SHAPES[0];
        let last = render(&gpu, &mut effect, 2579.9, w, h);
        assert!(last.chunks(4).all(is_black), "{style:?}: not black");
        assert!(render(&gpu, &mut effect, 2580.0, w, h) == last, "{style:?}");
        assert!(render(&gpu, &mut effect, 4000.0, w, h) == last, "{style:?}");
    }
}

/// Tick 532 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = Minvball::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 532.0, w, h);
        golden::check(&format!("minvball-532-{style_name}-{w}x{h}"), w, h, &rgba);
    }
}

/// Classic's grid is cut to the largest texture the GPU allows, so a frame
/// far wider or taller than 16:9 still renders.
#[test]
fn classic_renders_in_a_very_wide_or_tall_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Minvball::new(Style::Classic);
    for (w, h) in [(4000, 40), (40, 4000)] {
        let rgba = render(&gpu, &mut effect, 532.0, w, h);
        assert!(rgba.chunks(4).any(|p| !is_black(p)), "{w}x{h}");
    }
}
