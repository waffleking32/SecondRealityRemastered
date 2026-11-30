//! The whole `Techno` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use srr_core::Style;
use srr_gpu::golden::{
    SHAPES, assert_end_holds, assert_pure_function_of_time, is_black, render_effect,
};
use srr_gpu::{golden, require_adapter};
use techno::Techno;

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, Techno::new, 3000.5, &[0.0, 1000.0, 2000.0, 3500.0]);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(
        &gpu,
        Techno::new,
        3967.9,
        &[3968.0, 5000.0],
        |style, w, h, rgba| {
            assert!(
                rgba.chunks(4).any(|p| !is_black(p)),
                "{style} {w}x{h}: black"
            );
        },
    );
}

/// Tick 1480 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Techno::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render_effect(&gpu, &mut effect, 1480.0, w, h);
        golden::check(&format!("techno-1480-{style}-{w}x{h}"), w, h, &rgba);
    }
}
