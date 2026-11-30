//! The whole `Sinfld` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use sinfld::Sinfld;
use srr_core::Style;
use srr_gpu::golden::{
    SHAPES, assert_end_holds, assert_pure_function_of_time, is_black, render_effect,
};
use srr_gpu::{golden, require_adapter};

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, Sinfld::new, 1500.5, &[0.0, 600.0, 1900.0, 1200.0]);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(
        &gpu,
        Sinfld::new,
        2014.9,
        &[2015.0, 4000.0],
        |style, w, h, rgba| {
            assert!(rgba.chunks(4).all(is_black), "{style} {w}x{h}: not black");
        },
    );
}

/// Tick 500 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Sinfld::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render_effect(&gpu, &mut effect, 500.0, w, h);
        golden::check(&format!("3dsinfld-500-{style}-{w}x{h}"), w, h, &rgba);
    }
}

/// Classic's grid is cut to the largest texture the GPU allows, so a frame
/// far wider or taller than 16:9 still renders.
#[test]
fn classic_renders_in_a_very_wide_or_tall_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Sinfld::new(Style::Classic);
    for (w, h) in [(60, 4000), (10_000, 60)] {
        let rgba = render_effect(&gpu, &mut effect, 500.0, w, h);
        assert!(rgba.chunks(4).any(|p| !is_black(p)), "{w}x{h}");
    }
}
