//! The whole `Techno` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use srr_core::Style;
use srr_gpu::golden::{is_black, render_effect};
use srr_gpu::{golden, require_adapter};
use techno::Techno;

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        for (w, h) in SHAPES {
            let mut fresh = Techno::new(style);
            let direct = render_effect(&gpu, &mut fresh, 3000.5, w, h);
            let mut used = Techno::new(style);
            for tick in [0.0, 1000.0, 2000.0, 3500.0] {
                render_effect(&gpu, &mut used, tick, w, h);
            }
            let after = render_effect(&gpu, &mut used, 3000.5, w, h);
            assert!(direct.chunks(4).any(|p| !is_black(p)), "{style:?} {w}x{h}");
            assert!(direct == after, "{style:?} {w}x{h}");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Techno::new(style);
        let (w, h) = SHAPES[0];
        let last = render_effect(&gpu, &mut effect, 3967.9, w, h);
        assert!(last.chunks(4).any(|p| !is_black(p)), "{style:?}: black");
        assert!(
            render_effect(&gpu, &mut effect, 3968.0, w, h) == last,
            "{style:?}"
        );
        assert!(
            render_effect(&gpu, &mut effect, 5000.0, w, h) == last,
            "{style:?}"
        );
    }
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
