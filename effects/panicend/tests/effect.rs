//! The whole `Panicend` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use panicend::Panicend;
use panicend::pass::classic_transform;
use srr_core::{Framing, Style};
use srr_gpu::golden::{
    SHAPES, assert_end_holds, assert_pure_function_of_time, is_black, render_effect,
};
use srr_gpu::{golden, require_adapter};

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, Panicend::new, 30.5, &[0.0, 2.0, 13.0, 61.0]);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(
        &gpu,
        Panicend::new,
        451.0,
        &[452.0, 900.0],
        |style, w, h, rgba| {
            // Classic's dot is one cell, 1 × 1.2 units. Where a unit is
            // under one output pixel (in both directions: units are square),
            // e.g. 0.76 px at 180 wide, no pixel centre need fall in it
            // (point sampling), so the check is skipped there.
            let k = classic_transform(&Framing::new(w, h));
            let sub_pixel = k[0] > 1.0 && k[1] > 1.0;
            if !(style == Style::Classic && sub_pixel) {
                assert!(
                    rgba.chunks(4).any(|p| !is_black(p)),
                    "{style} {w}x{h}: black"
                );
            }
        },
    );
}

/// Tick 4 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Panicend::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render_effect(&gpu, &mut effect, 4.0, w, h);
        golden::check(&format!("panicend-4-{style}-{w}x{h}"), w, h, &rgba);
    }
}
