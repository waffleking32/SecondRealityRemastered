//! Golden frames of the TUNNELI dot pass (spec §4.5, §5): ticks 60 (forming),
//! 300 (full), 700 (bent, mouth low right) and 1000 (emptying), in both
//! styles, landscape and portrait, rendered through `TunneliPass` into a
//! 4-sample target, as the player and export create it (the pass draws
//! single-sample into its resolved `view`).

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};
use tunneli::dots::{Dot, HEIGHT, WIDTH, classic_raster, dots};
use tunneli::pass::TunneliPass;
use tunneli::rings::rings_at;

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn draw(gpu: &Gpu, pass: &TunneliPass, dots: &[Dot], style: Style, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, dots, &frame, style)
    })
}

fn render(gpu: &Gpu, pass: &TunneliPass, tick: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
    let d = dots(&rings_at(tick, style), tick, style);
    draw(gpu, pass, &d, style, w, h)
}

fn is_black(p: &[u8]) -> bool {
    p[..3] == [0, 0, 0]
}

#[test]
fn tunneli_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    for tick in [60, 300, 700, 1000] {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &pass, tick as f64, style, w, h);
                golden::check(&format!("tunneli-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn the_frame_is_black_before_and_after() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    for tick in [10.0, 1055.0, 1100.0] {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &pass, tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(is_black),
                    "{tick} {style:?} {w}x{h}: not black"
                );
            }
        }
    }
}

/// At 4:3 each original cell is exactly 5 × 6 output pixels, and its centre
/// pixel is lit exactly where the CPU raster is, with its grey.
#[test]
fn classic_at_4_3_is_the_ports_grid() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    let (w, h) = (1600, 1200);
    let rgba = render(&gpu, &pass, 300.0, Style::Classic, w, h);
    let raster = classic_raster(300.0);
    let mut lit = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let (px, py) = (5 * x + 2, 6 * y + 3);
            let at = (py * w as usize + px) * 4;
            let p = &rgba[at..at + 4];
            let grey = raster[y * WIDTH + x];
            if grey == 0 {
                assert!(is_black(p), "({x}, {y}) is lit: {:?}", &p[..3]);
                continue;
            }
            lit += 1;
            let want = (255.0 * srgb::encode(srgb::decode(f32::from(grey) / 63.0))).round();
            assert!(
                (f32::from(p[0]) - want).abs() <= 1.0,
                "({x}, {y}) grey {grey}: red {} not {want}",
                p[0]
            );
        }
    }
    assert_eq!(lit, 3_924);
}

/// A classic cell is widened to at least one output pixel: at 160×90
/// (0.375 output pixels per unit) a single dot lights a pixel wherever it is.
#[test]
fn a_classic_cell_is_at_least_one_pixel() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    for delta in [0.0, 0.13, 0.29, 0.41] {
        let dot = Dot {
            x: 160.5 + delta,
            y: 120.6 + delta,
            size: 1.0,
            grey: 63.0,
        };
        let rgba = draw(&gpu, &pass, &[dot], Style::Classic, 160, 90);
        let lit = rgba.chunks(4).filter(|p| !is_black(p)).count();
        assert!(lit >= 1, "δ {delta}: no pixel lit");
    }
}
