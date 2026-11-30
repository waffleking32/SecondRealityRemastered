//! The whole `Tunneli` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use srr_core::Style;
use srr_gpu::golden::{is_black, render_effect};
use srr_gpu::{golden, require_adapter};
use tunneli::Tunneli;

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        for (w, h) in SHAPES {
            let mut fresh = Tunneli::new(style);
            let direct = render_effect(&gpu, &mut fresh, 700.5, w, h);
            let mut used = Tunneli::new(style);
            for tick in [0.0, 300.0, 1000.0] {
                render_effect(&gpu, &mut used, tick, w, h);
            }
            let after = render_effect(&gpu, &mut used, 700.5, w, h);
            assert!(direct.chunks(4).any(|p| !is_black(p)), "{style:?} {w}x{h}");
            assert!(direct == after, "{style:?} {w}x{h}");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Tunneli::new(style);
        let (w, h) = SHAPES[0];
        let last = render_effect(&gpu, &mut effect, 1060.9, w, h);
        assert!(last.chunks(4).all(is_black), "{style:?}: not black");
        assert!(
            render_effect(&gpu, &mut effect, 1061.0, w, h) == last,
            "{style:?}"
        );
        assert!(
            render_effect(&gpu, &mut effect, 2000.0, w, h) == last,
            "{style:?}"
        );
    }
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
