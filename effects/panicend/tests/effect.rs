//! The whole `Panicend` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use panicend::Panicend;
use panicend::pass::classic_transform;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, effect: &mut Panicend, ticks: f64, w: u32, h: u32) -> Vec<u8> {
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
fn the_effect_is_panicend_and_lasts_452_ticks() {
    let effect = Panicend::new(Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "panicend");
    assert!((effect.duration().ticks() - 452.0).abs() < 1e-9);
    assert_eq!(panicend::DURATION_TICKS, 452.0);
}

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let mut fresh = Panicend::new(style);
            let direct = render(&gpu, &mut fresh, 30.5, w, h);
            let mut used = Panicend::new(style);
            for tick in [0.0, 2.0, 13.0, 61.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 30.5, w, h);
            assert!(direct.chunks(4).any(|p| !is_black(p)), "{style:?} {w}x{h}");
            assert!(direct == after, "{style:?} {w}x{h}");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let mut effect = Panicend::new(style);
            let last = render(&gpu, &mut effect, 451.0, w, h);
            // Classic's dot is one cell, 1 × 1.2 units. Where a unit is
            // under one output pixel (in both directions: units are square),
            // e.g. 0.76 px at 180 wide, no pixel centre need fall in it
            // (point sampling), so the check is skipped there.
            let k = classic_transform(&Framing {
                width: w,
                height: h,
            });
            let sub_pixel = k[0] > 1.0 && k[1] > 1.0;
            if !(style == Style::Classic && sub_pixel) {
                assert!(last.chunks(4).any(|p| !is_black(p)), "{style:?}: black");
            }
            assert!(render(&gpu, &mut effect, 452.0, w, h) == last, "{style:?}");
            assert!(render(&gpu, &mut effect, 900.0, w, h) == last, "{style:?}");
        }
    }
}

/// Tick 4 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = Panicend::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 4.0, w, h);
        golden::check(&format!("panicend-4-{style_name}-{w}x{h}"), w, h, &rgba);
    }
}
