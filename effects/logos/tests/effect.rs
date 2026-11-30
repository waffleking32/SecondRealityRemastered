//! The three `Logo` effects: driven through `Effect`, into a `SAMPLES`-sample
//! target as the player and export create it.

use logos::Logo;
use srr_core::{Effect, Style};
use srr_gpu::golden::{SHAPES, assert_end_holds, assert_pure_function_of_time, render_effect};
use srr_gpu::{golden, require_adapter};

/// A part's constructor.
type Make = fn(Style) -> Logo;

const MAKERS: [Make; 3] = [Logo::beglogo, Logo::jplogo, Logo::endlogo];

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    let before = [0.0, 100.0, 463.0, 784.0];
    assert_pure_function_of_time(&gpu, Logo::jplogo, 300.5, &before);
    assert_pure_function_of_time(&gpu, Logo::endlogo, 560.5, &before);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for make in MAKERS {
        let duration = make(Style::Smooth).duration().ticks();
        assert_end_holds(
            &gpu,
            make,
            duration - 0.1,
            &[duration, 10_000.0],
            |_, _, _, _| {},
        );
    }
}

/// BEGLOGO 100 and JPLOGO 235 through `Effect::render` are the pass's own
/// golden frames.
#[test]
fn the_effects_draw_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let cases: [(Make, i64); 2] = [(Logo::beglogo, 100), (Logo::jplogo, 235)];
    for (make, tick) in cases {
        for style in Style::ALL {
            let mut effect = make(style);
            let (w, h) = SHAPES[0];
            let rgba = render_effect(&gpu, &mut effect, tick as f64, w, h);
            let name = effect.name();
            golden::check(&format!("{name}-{tick}-{style}-{w}x{h}"), w, h, &rgba);
        }
    }
}
