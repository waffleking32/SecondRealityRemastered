//! The whole `Plzpart` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use plzpart::Plzpart;
use srr_core::{Effect, Style};
use srr_gpu::golden::{is_black, render_effect};
use srr_gpu::{Gpu, golden, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

#[test]
fn the_effect_lasts_to_the_last_draw() {
    let effect: &dyn Effect<Gpu> = &Plzpart::new(Style::Smooth);
    assert!((effect.duration().ticks() - 4643.0).abs() < 1e-9);
}

/// Renders of one instant are exact whatever was drawn before, the plasma and the cube alike:
/// no history is carried between frames.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        for (w, h) in SHAPES {
            for at in [1000.5, 3500.25] {
                let mut fresh = Plzpart::new(style);
                let direct = render_effect(&gpu, &mut fresh, at, w, h);
                let mut used = Plzpart::new(style);
                for tick in [0.0, 2700.0, 300.0] {
                    render_effect(&gpu, &mut used, tick, w, h);
                }
                let after = render_effect(&gpu, &mut used, at, w, h);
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
fn between_the_parts_the_frame_is_black() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Plzpart::new(style);
        for (w, h) in SHAPES {
            let rgba = render_effect(&gpu, &mut effect, 2620.0, w, h);
            assert!(
                rgba.chunks(4).all(is_black),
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
    for style in Style::ALL {
        let mut effect = Plzpart::new(style);
        for (w, h) in SHAPES {
            let rgba = render_effect(&gpu, &mut effect, 300.0, w, h);
            golden::check(&format!("plasma-300-{style}-{w}x{h}"), w, h, &rgba);
        }
    }
}

#[test]
fn after_the_last_draw_the_cube_holds_its_last_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Plzpart::new(Style::Smooth);
    let (w, h) = SHAPES[0];
    let last = render_effect(&gpu, &mut effect, 4642.0, w, h);
    assert!(last.chunks(4).any(|p| !is_black(p)));
    assert_eq!(render_effect(&gpu, &mut effect, 4642.9, w, h), last);
    assert_eq!(render_effect(&gpu, &mut effect, 5000.0, w, h), last);
}
