//! Golden frames of the whole `Plzpart` effect around the cube (spec §4 "The
//! cube"): ticks 2700, 3500 and 4600 in both styles, landscape and portrait,
//! rendered through `Effect::render` into a 4-sample target, as the player
//! and export create it.

use plzpart::Plzpart;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, effect: &mut Plzpart, ticks: f64, w: u32, h: u32) -> Vec<u8> {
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
fn cube_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = Plzpart::new(style);
        for tick in [2700, 3500, 4600] {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut effect, tick as f64, w, h);
                golden::check(&format!("cube-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn between_the_parts_the_frame_is_black() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        let mut effect = Plzpart::new(style);
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut effect, 2620.0, w, h);
            assert!(
                rgba.chunks(4).all(|p| p[..3] == [0, 0, 0]),
                "{w}x{h} {style:?}: not black at tick 2620"
            );
        }
    }
}

/// The plasma, drawn through the effect into the 4-sample target's resolve
/// view, is the plasma pass's own golden frame.
#[test]
fn the_effect_draws_the_plasma_before_2591() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = Plzpart::new(style);
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut effect, 300.0, w, h);
            golden::check(&format!("plasma-300-{style_name}-{w}x{h}"), w, h, &rgba);
        }
    }
}

#[test]
fn after_the_last_draw_the_cube_holds_its_last_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Plzpart::new(Style::Smooth);
    let (w, h) = SHAPES[0];
    let last = render(&gpu, &mut effect, 4642.0, w, h);
    assert!(last.chunks(4).any(|p| p[..3] != [0, 0, 0]));
    assert_eq!(render(&gpu, &mut effect, 4642.9, w, h), last);
    assert_eq!(render(&gpu, &mut effect, 5000.0, w, h), last);
}

#[test]
fn the_effect_is_plzpart_and_lasts_to_the_last_draw() {
    let effect = Plzpart::new(Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "plzpart");
    assert!((effect.duration().ticks() - 4643.0).abs() < 1e-9);
}
