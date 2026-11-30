//! The whole `U2e` effect: driven through `Effect`, into a 4-sample target
//! as the player and export create it.

use srr_core::Style;
use srr_gpu::golden::{SHAPES, assert_end_holds, assert_pure_function_of_time, render_effect};
use srr_gpu::{golden, require_adapter};
use u2e::U2e;

/// No history (vertex buffer growth, uniforms, palette) carries between frames.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, U2e::new, 3000.0, &[0.0, 1000.0, 2000.0]);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(
        &gpu,
        U2e::new,
        3898.9,
        &[3899.0, 5000.0],
        |style, w, h, rgba| {
            let white = rgba.chunks(4).all(|p| p[..3].iter().all(|&c| c >= 254));
            assert!(white, "{style} {w}x{h}: not white");
        },
    );
}

/// Tick 1400 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = U2e::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render_effect(&gpu, &mut effect, 1400.0, w, h);
        golden::check(&format!("u2e-1400-{style}-{w}x{h}"), w, h, &rgba);
    }
}
