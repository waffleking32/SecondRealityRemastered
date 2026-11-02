//! The whole `Alku` effect: driven through `Effect`, into a 4-sample target
//! as the player and export create it.

use alku::Alku;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [Style; 2] = [Style::Smooth, Style::Classic];

fn render(gpu: &Gpu, effect: &mut Alku, ticks: f64, w: u32, h: u32) -> Vec<u8> {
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
fn the_effect_is_alku_and_lasts_5552_ticks() {
    let effect = Alku::new(Style::Smooth);
    assert_eq!(effect.style(), Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "alku");
    assert!((effect.duration().ticks() - 5552.0).abs() < 1e-9);
}

/// Tick 4600 rendered cold equals tick 4600 rendered after other ticks: no
/// history (uniforms, the coverage target) carries between frames.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for style in STYLES {
        for (w, h) in SHAPES {
            let mut fresh = Alku::new(style);
            let direct = render(&gpu, &mut fresh, 4600.0, w, h);
            let mut used = Alku::new(style);
            for tick in [0.0, 3550.0, 4599.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 4600.0, w, h);
            assert!(
                direct.chunks(4).any(|p| p[..3] != direct[..3]),
                "{style:?} {w}x{h}: a flat frame"
            );
            assert!(direct == after, "{style:?} {w}x{h}: frames differ");
        }
    }
}

/// From `END` (5549) the frame holds, through the part's end and past it.
/// The base is 5550, not 5549: `Time` stores seconds, and 5549 ticks come back
/// from `Time::from_ticks(5549.0).ticks()` a hair under 5549, which is
/// classic's tick 5548 (one pan pixel earlier). The golden suite checks 5549
/// itself, on exact ticks.
#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for style in STYLES {
        for (w, h) in SHAPES {
            let mut effect = Alku::new(style);
            let last = render(&gpu, &mut effect, 5550.0, w, h);
            for t in [5551.9, 5552.0, 9000.0] {
                let other = render(&gpu, &mut effect, t, w, h);
                assert!(last == other, "{style:?} {w}x{h} tick {t}: frames differ");
            }
        }
    }
}

/// Before the first card (tick 1135) the frame is black.
#[test]
fn the_opening_is_black() {
    let Some(gpu) = require_adapter() else { return };
    for style in STYLES {
        let mut effect = Alku::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 600.0, w, h);
        assert!(
            rgba.chunks(4).all(|p| p[..3] == [0, 0, 0]),
            "{style:?}: not black"
        );
    }
}
