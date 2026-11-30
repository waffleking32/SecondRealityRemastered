//! The `Cred` and `Endscrl` effects: driven through `Effect`, into a `SAMPLES`-sample target as
//! the player and export create it.

use credscrl::{Cred, Endscrl};
use srr_core::{Effect, Style};
use srr_gpu::golden::{
    SHAPES, assert_end_holds, assert_pure_function_of_time, is_black, render_effect,
};
use srr_gpu::{Gpu, golden, require_adapter};

fn make(name: &str, style: Style) -> Box<dyn Effect<Gpu>> {
    match name {
        "cred" => Box::new(Cred::new(style)),
        "endscrl" => Box::new(Endscrl::new(style)),
        _ => unreachable!("{name}"),
    }
}

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, Cred::new, 3300.5, &[0.0, 200.0, 7000.0]);
    assert_pure_function_of_time(&gpu, Endscrl::new, 5000.5, &[0.0, 22000.0, 100.0]);
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    let black = |style, w, h, rgba: &[u8]| {
        let black = rgba.chunks(4).all(is_black);
        assert!(black, "{style} {w}x{h}: the last frame is not black");
    };
    let cred = Cred::new(Style::Smooth).duration().ticks();
    assert_end_holds(&gpu, Cred::new, cred - 0.1, &[cred, 100_000.0], black);
    let endscrl = Endscrl::new(Style::Smooth).duration().ticks();
    assert_end_holds(
        &gpu,
        Endscrl::new,
        endscrl - 0.1,
        &[endscrl, 100_000.0],
        black,
    );
}

/// CRED 200 and ENDSCRL 1000 through `Effect::render` are the passes' own golden frames.
#[test]
fn the_effects_draw_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (name, tick) in [("cred", 200), ("endscrl", 1000)] {
        for style in Style::ALL {
            let mut effect = make(name, style);
            let (w, h) = SHAPES[0];
            let rgba = render_effect(&gpu, effect.as_mut(), f64::from(tick), w, h);
            golden::check(&format!("{name}-{tick}-{style}-{w}x{h}"), w, h, &rgba);
        }
    }
}
