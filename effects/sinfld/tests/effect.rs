//! The whole `Sinfld` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use sinfld::Sinfld;
use srr_core::{Effect, Style};
use srr_gpu::golden::{is_black, render_effect};
use srr_gpu::{Gpu, golden, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

#[test]
fn the_effect_is_3dsinfld_and_lasts_2015_ticks() {
    let effect = Sinfld::new(Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "3dsinfld");
    assert!((effect.duration().ticks() - 2015.0).abs() < 1e-9);
}

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        for (w, h) in SHAPES {
            let mut fresh = Sinfld::new(style);
            let direct = render_effect(&gpu, &mut fresh, 1500.5, w, h);
            let mut used = Sinfld::new(style);
            for tick in [0.0, 600.0, 1900.0, 1200.0] {
                render_effect(&gpu, &mut used, tick, w, h);
            }
            let after = render_effect(&gpu, &mut used, 1500.5, w, h);
            assert!(direct.chunks(4).any(|p| !is_black(p)), "{style:?} {w}x{h}");
            assert!(direct == after, "{style:?} {w}x{h}");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Sinfld::new(style);
        let (w, h) = SHAPES[0];
        let last = render_effect(&gpu, &mut effect, 2014.9, w, h);
        assert!(last.chunks(4).all(is_black), "{style:?}: not black");
        assert!(
            render_effect(&gpu, &mut effect, 2015.0, w, h) == last,
            "{style:?}"
        );
        assert!(
            render_effect(&gpu, &mut effect, 4000.0, w, h) == last,
            "{style:?}"
        );
    }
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
