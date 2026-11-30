//! The whole `Glenz` effect (spec §3): driven through `Effect`, into a
//! 4-sample target as the player and export create it.

mod common;

use common::one_device_at_a_time;
use glenz::Glenz;
use srr_core::Style;
use srr_gpu::golden::render_effect;
use srr_gpu::{golden, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

#[test]
fn rendering_is_a_pure_function_of_time() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        for (w, h) in SHAPES {
            let mut fresh = Glenz::new(style);
            let direct = render_effect(&gpu, &mut fresh, 3000.0, w, h);
            let mut used = Glenz::new(style);
            for tick in [0.0, 1000.0, 2000.0] {
                render_effect(&gpu, &mut used, tick, w, h);
            }
            let after = render_effect(&gpu, &mut used, 3000.0, w, h);
            assert!(direct.chunks(4).any(|p| p[..3] != [0, 0, 0]));
            assert!(direct == after, "{style:?} {w}x{h}");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Glenz::new(style);
        let (w, h) = SHAPES[0];
        let last = render_effect(&gpu, &mut effect, 3312.9, w, h);
        assert!(
            render_effect(&gpu, &mut effect, 3313.0, w, h) == last,
            "{style:?}"
        );
        assert!(
            render_effect(&gpu, &mut effect, 4000.0, w, h) == last,
            "{style:?}"
        );
    }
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
