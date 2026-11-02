//! Golden frames of the plasma shader (spec §4 "The plasma"): ticks 300 (the
//! plasma at rest), 1000 (mid-drop) and 1100 (the second palette, fading in),
//! in both styles, landscape and portrait.

use plzpart::plasma::PlasmaPass;
use plzpart::timeline::plasma_at;
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, golden, render_to_rgba, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, pass: &PlasmaPass, ticks: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
    let state = plasma_at(ticks, style).expect("the plasma is running");
    let frame = Framing {
        width: w,
        height: h,
    };
    render_to_rgba(gpu, w, h, |enc, target| {
        pass.draw(gpu, enc, target, &state, &frame, style)
    })
}

#[test]
fn plasma_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let pass = PlasmaPass::new(&gpu);
    for tick in [300, 1000, 1100] {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &pass, tick as f64, style, w, h);
                golden::check(&format!("plasma-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn mid_drop_the_top_rows_are_black_and_the_bottom_is_not() {
    let Some(gpu) = require_adapter() else { return };
    let pass = PlasmaPass::new(&gpu);
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &pass, 1000.0, style, w, h);
            let row = |y: u32| &rgba[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
            for y in 0..h / 10 {
                assert!(
                    row(y).chunks(4).all(|p| p[..3] == [0, 0, 0]),
                    "{w}x{h} {style:?}: row {y} is not black mid-drop"
                );
            }
            assert!(
                row(h - 1).chunks(4).any(|p| p[..3] != [0, 0, 0]),
                "{w}x{h} {style:?}: the bottom row is black mid-drop"
            );
        }
    }
}

#[test]
fn at_rest_no_row_is_black() {
    let Some(gpu) = require_adapter() else { return };
    let pass = PlasmaPass::new(&gpu);
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &pass, 300.0, style, w, h);
            for y in 0..h {
                let row = &rgba[(y * w * 4) as usize..((y + 1) * w * 4) as usize];
                assert!(
                    row.chunks(4).any(|p| p[..3] != [0, 0, 0]),
                    "{w}x{h} {style:?}: row {y} is black at rest"
                );
            }
        }
    }
}
