//! The whole `Lnszoom` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use lnszoom::Lnszoom;
use srr_core::Style;
use srr_gpu::golden::{
    SHAPES, assert_end_holds, assert_pure_function_of_time, is_black, render_effect,
};
use srr_gpu::{golden, require_adapter};

/// The pass is one single-sample full-screen draw, so renders of one
/// instant are exact; any history carried between frames would show.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for at in [1000.5, 2600.25] {
        assert_pure_function_of_time(&gpu, Lnszoom::new, at, &[0.0, 2448.0, 300.0]);
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(
        &gpu,
        Lnszoom::new,
        3195.5,
        &[3196.0, 5000.0],
        |style, w, h, rgba| {
            let white = rgba.chunks(4).all(|p| p[..3].iter().all(|&c| c >= 254));
            assert!(white, "{style} {w}x{h}: not white");
        },
    );
}

/// Tick 1000 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Lnszoom::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render_effect(&gpu, &mut effect, 1000.0, w, h);
        golden::check(&format!("lnszoom-1000-{style}-{w}x{h}"), w, h, &rgba);
    }
}

/// Classic's grid is cut to the largest texture the GPU allows, so a frame
/// far wider or taller than 16:9 still renders; its middle is unchanged.
#[test]
fn classic_renders_in_a_very_wide_or_tall_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Lnszoom::new(Style::Classic);
    for (w, h) in [(4000, 40), (40, 4000)] {
        let rgba = render_effect(&gpu, &mut effect, 1000.0, w, h);
        assert!(rgba.chunks(4).any(|p| !is_black(p)), "{w}x{h}");
    }
}
