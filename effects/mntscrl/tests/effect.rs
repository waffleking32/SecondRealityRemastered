//! The whole `Mntscrl` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use mntscrl::Mntscrl;
use srr_core::Style;
use srr_gpu::golden::{SHAPES, assert_end_holds, assert_pure_function_of_time, render_effect};
use srr_gpu::{golden, require_adapter};

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, Mntscrl::new, 1500.5, &[0.0, 300.0, 900.0, 2000.0]);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(
        &gpu,
        Mntscrl::new,
        2043.0,
        &[2044.0, 3000.0],
        |style, w, h, rgba| {
            // Black, as `black_frames` checks it: every channel at most 1.
            let brightest = rgba.chunks(4).flat_map(|p| p[..3].to_vec()).max();
            assert!(brightest <= Some(1), "{style} {w}x{h}: {brightest:?}");
        },
    );
}

/// Tick 681 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Mntscrl::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render_effect(&gpu, &mut effect, 681.0, w, h);
        golden::check(&format!("mntscrl-681-{style}-{w}x{h}"), w, h, &rgba);
    }
}
