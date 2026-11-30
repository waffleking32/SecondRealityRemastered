//! Golden frames of the cube (spec §4 "The cube"): ticks 2700, 3500 and 4600 in both styles,
//! landscape and portrait, rendered through `Effect::render` into a 4-sample target, as the
//! player and export create it.

use plzpart::Plzpart;
use srr_core::Style;
use srr_gpu::golden::render_effect;
use srr_gpu::{golden, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

#[test]
fn cube_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = Plzpart::new(style);
        for tick in [2700, 3500, 4600] {
            for (w, h) in SHAPES {
                let rgba = render_effect(&gpu, &mut effect, tick as f64, w, h);
                golden::check(&format!("cube-{tick}-{style}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}
