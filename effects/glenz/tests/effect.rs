//! The whole `Glenz` effect (spec §3): driven through `Effect`, into a
//! 4-sample target as the player and export create it.

mod common;

use common::one_device_at_a_time;
use glenz::Glenz;
use srr_core::Style;
use srr_gpu::golden::{SHAPES, assert_end_holds, assert_pure_function_of_time, render_effect};
use srr_gpu::{golden, require_adapter};

#[test]
fn rendering_is_a_pure_function_of_time() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, Glenz::new, 3000.0, &[0.0, 1000.0, 2000.0]);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    assert_end_holds(&gpu, Glenz::new, 3312.9, &[3313.0, 4000.0], |_, _, _, _| {});
}

/// Tick 1300 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Glenz::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render_effect(&gpu, &mut effect, 1300.0, w, h);
        golden::check(&format!("glenz-1300-{style}-{w}x{h}"), w, h, &rgba);
    }
}
