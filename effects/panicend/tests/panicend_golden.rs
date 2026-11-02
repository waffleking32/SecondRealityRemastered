//! Golden frames of the PANICEND full-screen pass (spec §5): ticks 1.5 (the
//! flash; classic's tick 1), 4 (the collapse), 30 (the eroding line) and 61
//! (the dot), in both styles, landscape and portrait, rendered through
//! `PanicendPass` into a 4-sample target as the player and export create it
//! (the pass draws single-sample into the resolved `view`). Also the
//! golden-free checks: classic's cells, the black tick 60, classic's flash
//! and the seam with TECHNO.

use panicend::pass::PanicendPass;
use panicend::replay::Replay;
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};
use techno::pass::{TechnoPass, troll_transform};
use techno::timeline::Timeline;
use techno::troll::{Picture, decode};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
const TICKS: [(f64, &str); 4] = [(1.5, "1.5"), (4.0, "4"), (30.0, "30"), (61.0, "61")];

struct Rig {
    gpu: Gpu,
    replay: Replay,
    pass: PanicendPass,
}

impl Rig {
    fn new() -> Option<Rig> {
        let gpu = require_adapter()?;
        let picture: Picture = decode().expect("troll");
        let replay = Replay::new(&picture);
        let pass = PanicendPass::new(&gpu, &picture, &replay);
        Some(Rig { gpu, replay, pass })
    }

    fn render(&mut self, t: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
        let frame = Framing {
            width: w,
            height: h,
        };
        let (gpu, pass) = (&self.gpu, &mut self.pass);
        render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(gpu, enc, target, t, &frame, style)
        })
    }
}

/// A 6-bit display value through decode and encode, as the tonemap writes it.
fn byte(v: u8) -> f32 {
    (255.0 * srgb::encode(srgb::decode(f32::from(v) / 63.0))).round()
}

fn pixel(rgba: &[u8], w: u32, x: usize, y: usize) -> [u8; 3] {
    let at = (y * w as usize + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

#[test]
fn panicend_frames_match_their_goldens() {
    let Some(mut rig) = Rig::new() else { return };
    for (t, name) in TICKS {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = rig.render(t, style, w, h);
                golden::check(
                    &format!("panicend-{name}-{style_name}-{w}x{h}"),
                    w,
                    h,
                    &rgba,
                );
            }
        }
    }
}

/// At 4:3 a 320×400 cell is 5 × 3 output pixels and a 320×200 cell 5 × 6;
/// each cell centre is the replay's colour, `dac[index]`.
#[test]
fn classic_cells_are_the_replays_colours() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600, 1200);
    for tick in [0i64, 2, 10, 20] {
        let rgba = rig.render(tick as f64, Style::Classic, w, h);
        let f = rig.replay.frame(tick).clone();
        let cell_h = 1200 / f.height;
        for y in 0..f.height {
            for x in 0..f.width {
                let index = usize::from(f.indices[y * f.width + x]);
                let got = pixel(&rgba, w, 5 * x + 2, cell_h * y + cell_h / 2);
                for c in 0..3 {
                    let want = byte(f.dac[3 * index + c]);
                    assert!(
                        (f32::from(got[c]) - want).abs() <= 1.0,
                        "tick {tick} cell ({x}, {y}): {got:?}, index {index}, want {want} in {c}"
                    );
                }
            }
        }
    }
}

#[test]
fn black_at_tick_60() {
    let Some(mut rig) = Rig::new() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let rgba = rig.render(60.0, style, w, h);
            assert!(
                rgba.chunks(4).all(|p| p[..3] == [0; 3]),
                "{style:?} {w}x{h}: not all black"
            );
        }
    }
}

/// Classic's tick 1: entry 0 is white, so outside the decimated troll at
/// rows 150–249 the whole output is white (the clamp repeats index 0).
#[test]
fn classic_flash_is_white_outside_the_band() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (320, 180);
    let rgba = rig.render(1.0, Style::Classic, w, h);
    let k = troll_transform(&Framing {
        width: w,
        height: h,
    });
    let mut outside = 0;
    for py in 0..h as usize {
        let row = (((py as f32 + 0.5) * k[1] + k[3]) / 0.6 + 1.0 / 256.0).floor() as i64;
        if (150..250).contains(&row) {
            continue;
        }
        for px in 0..w as usize {
            outside += 1;
            assert_eq!(pixel(&rgba, w, px, py), [255; 3], "({px}, {py}) row {row}");
        }
    }
    assert!(outside > 0);
}

/// Spec success criterion 4: smooth at t = 0 is TECHNO's smooth last frame
/// (tick 3967) within the golden tolerance.
#[test]
fn smooth_starts_where_techno_ends() {
    let Some(mut rig) = Rig::new() else { return };
    let tl = Timeline::new().expect("timeline");
    let mut techno = TechnoPass::new(&rig.gpu, tl.picture());
    let scene = tl.at(3967.0, Style::Smooth);
    for (w, h) in SHAPES {
        let frame = Framing {
            width: w,
            height: h,
        };
        let ours = rig.render(0.0, Style::Smooth, w, h);
        let gpu = &rig.gpu;
        let theirs = render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            techno.draw(gpu, enc, target, &scene, &frame, Style::Smooth)
        });
        assert!(ours.chunks(4).any(|p| p[..3] != [0; 3]), "{w}x{h}: black");
        let differing = golden::differing_pixels(&ours, &theirs);
        let total = (w * h) as usize;
        assert!(
            differing * 1000 <= total * golden::PIXEL_SHARE_PER_MILLE,
            "{w}x{h}: {differing} of {total} pixels differ"
        );
    }
}
