//! The whole `Plzpart` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use plzpart::Plzpart;
use srr_core::Style;
use srr_gpu::golden::{
    SHAPES, assert_end_holds, assert_pure_function_of_time, is_black, render_effect,
};
use srr_gpu::{golden, require_adapter};

/// Renders of one instant are exact whatever was drawn before, the plasma and the cube alike:
/// no history is carried between frames.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for at in [1000.5, 3500.25] {
        assert_pure_function_of_time(&gpu, Plzpart::new, at, &[0.0, 2700.0, 300.0]);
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
    assert_end_holds(
        &gpu,
        Plzpart::new,
        4642.0,
        &[4642.9, 5000.0],
        |style, w, h, rgba| {
            assert!(
                rgba.chunks(4).any(|p| !is_black(p)),
                "{style} {w}x{h}: black"
            );
        },
    );
}
