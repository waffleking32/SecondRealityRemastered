//! Golden frames of MINVBALL (spec §5): ticks 120 (the floor fading in), 532
//! (act 1's stream), 832 (act 2's rings), 1432 (the fountain), 2032 (the
//! scatter's spin) and 2510 (the ramp to white), in both styles, landscape
//! and portrait, rendered through `MinvballPass` into a 4-sample target, as
//! the player and export create it.

use std::sync::OnceLock;

use minvball::palette;
use minvball::pass::{MinvballPass, view_transform};
use minvball::raster::{Grid, classic};
use minvball::timeline::Timeline;
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn timeline() -> &'static Timeline {
    static T: OnceLock<Timeline> = OnceLock::new();
    T.get_or_init(Timeline::new)
}

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

fn render(gpu: &Gpu, pass: &mut MinvballPass, tick: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
    let t = timeline();
    let state = t.at(tick, style);
    let frame = framing(w, h);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, t, &state, &frame, style)
    })
}

/// The 8-bit display value of the 6-bit `v`, through decode and encode.
fn display(v: f32) -> f32 {
    (255.0 * srgb::encode(srgb::decode(v / 63.0))).round()
}

#[test]
fn minvball_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = MinvballPass::new(&gpu);
    for tick in [120, 532, 832, 1432, 2032, 2510] {
        for (style, name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut pass, tick as f64, style, w, h);
                golden::check(&format!("minvball-{tick}-{name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn black_before_the_fade_and_after_the_flash() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = MinvballPass::new(&gpu);
    for tick in [50.0, 2570.0] {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut pass, tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(|p| p[..3] == [0, 0, 0]),
                    "{tick} {style:?} {w}x{h}: not black"
                );
            }
        }
    }
}

#[test]
fn white_at_the_flash() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = MinvballPass::new(&gpu);
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut pass, 2530.0, style, w, h);
            assert!(
                rgba.chunks(4).all(|p| p[..3].iter().all(|&c| c >= 254)),
                "{style:?} {w}x{h}: not white"
            );
        }
    }
}

/// At 4:3 (1600×1200) each original cell is 5 × 6 output pixels; its centre
/// is the CPU original mode's palette entry.
#[test]
fn classic_cells_are_the_cpu_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = MinvballPass::new(&gpu);
    let (w, h) = (1600u32, 1200u32);
    let rgba = render(&gpu, &mut pass, 1432.0, Style::Classic, w, h);
    let idx = classic(timeline().replay(), 1432 - 129, &Grid::ORIGINAL);
    let pal = palette::base();
    for y in 0..200usize {
        for x in 0..320usize {
            let entry = pal[idx[y * 320 + x] as usize];
            let (px, py) = (5 * x + 2, 6 * y + 3);
            let p = &rgba[(py * w as usize + px) * 4..][..3];
            for c in 0..3 {
                let want = display(f32::from(entry[c]));
                assert!(
                    (f32::from(p[c]) - want).abs() <= 1.0,
                    "cell ({x}, {y}) index {} channel {c}: {} not {want}",
                    idx[y * 320 + x],
                    p[c]
                );
            }
        }
    }
}

/// 9:16 at tick 1432: below reference row 290 the floor is 6-bit 15, and the
/// darkest smooth shadow leaves 6, so every pixel has a channel ≥ 16/255.
#[test]
fn portrait_shows_floor_below_the_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = MinvballPass::new(&gpu);
    let (w, h) = (180u32, 320u32);
    let frame = framing(w, h);
    let (_, eh) = frame.fit_inside(320.0, 240.0);
    let top = 120.0 - eh / 2.0;
    for (style, _) in STYLES {
        let rgba = render(&gpu, &mut pass, 1432.0, style, w, h);
        let mut checked = 0;
        for py in 0..h {
            let row = (top + (f64::from(py) + 0.5) * eh / f64::from(h)) / 1.2;
            if row < 290.0 {
                continue;
            }
            for px in 0..w {
                let p = &rgba[((py * w + px) * 4) as usize..][..3];
                assert!(
                    p.iter().any(|&c| c >= 16),
                    "{style:?} ({px}, {py}) row {row:.1}: {p:?}"
                );
                checked += 1;
            }
        }
        assert!(checked > 0);
    }
}

#[test]
fn the_textures_follow_the_target() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = MinvballPass::new(&gpu);
    for (style, _) in STYLES {
        let builds = |p: &MinvballPass| match style {
            Style::Smooth => p.raw_builds(),
            Style::Classic => p.grid_builds(),
        };
        let first = render(&gpu, &mut pass, 1432.0, style, 320, 180);
        let before = builds(&pass);
        assert!(before >= 1, "{style:?}");
        render(&gpu, &mut pass, 1432.0, style, 180, 320);
        let third = render(&gpu, &mut pass, 1432.0, style, 320, 180);
        assert_eq!(builds(&pass) - before, 2, "{style:?}: recreated twice");
        assert_eq!(first, third, "{style:?}");
        // Same size again: kept.
        render(&gpu, &mut pass, 1500.0, style, 320, 180);
        assert_eq!(builds(&pass) - before, 2, "{style:?}");
    }
}

#[test]
fn the_view_transform_centres_the_4_3_frame() {
    let ndc = |t: [f32; 4], x: f32, y: f32| (x * t[0] + t[2], y * t[1] + t[3]);
    let t = view_transform(&framing(320, 240));
    assert_eq!(ndc(t, 0.0, 0.0), (-1.0, 1.0));
    assert_eq!(ndc(t, 320.0, 240.0), (1.0, -1.0));
    for (w, h) in SHAPES {
        let t = view_transform(&framing(w, h));
        assert_eq!(ndc(t, 160.0, 120.0), (0.0, 0.0));
    }
    // 16:9 gains x −53.3 to 373.3; 9:16 rows −137 to 337.
    let t = view_transform(&framing(320, 180));
    assert!((ndc(t, -160.0 / 3.0, 0.0).0 + 1.0).abs() < 1e-5);
    let t = view_transform(&framing(180, 320));
    let top: f32 = 120.0 - 320.0 * 16.0 / 9.0 / 2.0;
    assert!((ndc(t, 0.0, top).1 - 1.0).abs() < 1e-5);
    assert!((top / 1.2 + 137.0).abs() < 0.1);
}

/// Smooth's shadows are bounded, as the original's sparse grey dots are. Two shadows over the same floor
/// pixels darken no more than the darker one alone (max α), never toward
/// black; one shadow still darkens.
#[test]
fn overlapping_shadows_darken_no_more_than_one() {
    use minvball::palette::Fx;
    use minvball::smooth::Shadow;
    let Some(gpu) = require_adapter() else { return };
    let mut pass = MinvballPass::new(&gpu);
    let (w, h) = (320u32, 180u32);
    let frame = framing(w, h);
    // A floor quad around reference (160, 200) (row ≈ 167), at the eye depth.
    let quad = |strength: f32| Shadow {
        dot: 0,
        corners: [
            [120.0, 185.0, 36000.0],
            [200.0, 185.0, 36000.0],
            [200.0, 215.0, 36000.0],
            [120.0, 215.0, 36000.0],
        ],
        strength,
    };
    let draw = |pass: &mut MinvballPass, shadows: &[Shadow]| {
        render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
            pass.draw_scene(&gpu, enc, target, &frame, Fx::Normal, &[], shadows)
        })
    };
    let floor = draw(&mut pass, &[]);
    let one = draw(&mut pass, &[quad(0.6)]);
    let two = draw(&mut pass, &[quad(0.6), quad(0.6)]);
    let weak_then_strong = draw(&mut pass, &[quad(0.3), quad(0.6)]);
    let strong_then_weak = draw(&mut pass, &[quad(0.6), quad(0.3)]);
    // The quad's centre: reference (160, 200) is output pixel
    // ((160 + 53.3) · 0.75, 200 · 0.75) at 320×180.
    let at = |rgba: &[u8]| {
        let (px, py) = (160usize, 150usize);
        let i = (py * w as usize + px) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2]]
    };
    assert!(
        at(&one)[0] < at(&floor)[0],
        "{:?} {:?}",
        at(&one),
        at(&floor)
    );
    assert!(at(&one)[0] > 0, "{:?}", at(&one));
    assert!(two == one, "two shadows {:?}, one {:?}", at(&two), at(&one));
    assert!(
        weak_then_strong == one,
        "{:?} {:?}",
        at(&weak_then_strong),
        at(&one)
    );
    assert!(
        strong_then_weak == one,
        "{:?} {:?}",
        at(&strong_then_weak),
        at(&one)
    );
}

/// A frame with no pixels (a minimised window) draws nothing, in both styles.
#[test]
fn a_frame_with_no_pixels_draws_nothing() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = MinvballPass::new(&gpu);
    let t = timeline();
    for (style, _) in STYLES {
        let state = t.at(532.0, style);
        for frame in [framing(0, 0), framing(320, 0), framing(0, 180)] {
            render_to_rgba_samples(&gpu, 8, 8, SAMPLES, |enc, target| {
                pass.draw(&gpu, enc, target, t, &state, &frame, style)
            });
        }
    }
}
