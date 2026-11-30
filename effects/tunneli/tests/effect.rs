//! The whole `Tunneli` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use srr_core::Style;
use srr_gpu::golden::{
    SHAPES, assert_end_holds, assert_pure_function_of_time, is_black, render_effect,
};
use srr_gpu::{golden, require_adapter};
use tunneli::Tunneli;

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, Tunneli::new, 700.5, &[0.0, 300.0, 1000.0]);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(
        &gpu,
        Tunneli::new,
        1060.9,
        &[1061.0, 2000.0],
        |style, w, h, rgba| {
            assert!(rgba.chunks(4).all(is_black), "{style} {w}x{h}: not black");
        },
    );
}

/// Tick 300 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Tunneli::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render_effect(&gpu, &mut effect, 300.0, w, h);
        golden::check(&format!("tunneli-300-{style}-{w}x{h}"), w, h, &rgba);
    }
}
