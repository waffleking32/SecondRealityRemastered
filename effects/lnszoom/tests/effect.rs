//! The whole `Lnszoom` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use lnszoom::Lnszoom;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, effect: &mut Lnszoom, ticks: f64, w: u32, h: u32) -> Vec<u8> {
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
fn the_effect_is_lnszoom_and_lasts_3196_ticks() {
    let effect = Lnszoom::new(Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "lnszoom");
    assert!((effect.duration().ticks() - 3196.0).abs() < 1e-9);
}

/// The pass is one single-sample full-screen draw, so renders of one
/// instant are exact; any history carried between frames would show.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            for at in [1000.5, 2600.25] {
                let mut fresh = Lnszoom::new(style);
                let direct = render(&gpu, &mut fresh, at, w, h);
                let mut used = Lnszoom::new(style);
                for tick in [0.0, 2448.0, 300.0] {
                    render(&gpu, &mut used, tick, w, h);
                }
                let after = render(&gpu, &mut used, at, w, h);
                assert!(
                    direct.chunks(4).any(|p| !is_black(p)),
                    "{style:?} {w}x{h} {at}"
                );
                assert!(direct == after, "{style:?} {w}x{h} {at}: frames differ");
            }
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        let mut effect = Lnszoom::new(style);
        let (w, h) = SHAPES[0];
        let last = render(&gpu, &mut effect, 3195.5, w, h);
        assert!(
            last.chunks(4).all(|p| p[..3].iter().all(|&c| c >= 254)),
            "{style:?}: not white"
        );
        for t in [3196.0, 5000.0] {
            let other = render(&gpu, &mut effect, t, w, h);
            assert!(last == other, "{style:?} tick {t}: frames differ");
        }
    }
}

/// Tick 1000 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = Lnszoom::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 1000.0, w, h);
        golden::check(&format!("lnszoom-1000-{style_name}-{w}x{h}"), w, h, &rgba);
    }
}

/// Classic's grid is cut to the largest texture the GPU allows, so a frame
/// far wider or taller than 16:9 still renders; its middle is unchanged.
#[test]
fn classic_renders_in_a_very_wide_or_tall_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Lnszoom::new(Style::Classic);
    for (w, h) in [(4000, 40), (40, 4000)] {
        let rgba = render(&gpu, &mut effect, 1000.0, w, h);
        assert!(rgba.chunks(4).any(|p| !is_black(p)), "{w}x{h}");
    }
}
