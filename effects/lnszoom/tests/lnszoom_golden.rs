//! LNS&ZOOM on the GPU (spec §4.8, §5): golden frames at ticks 20 (the
//! wipe), 530 (the ball fading in), 1000 (the clear ball), 1500 (an eye,
//! turned), 2448 (the tiles) and 3100 (washed toward white), in both styles,
//! landscape and portrait, rendered through `LnszoomPass` into a 4-sample
//! target as the player and export create it (the pass draws single-sample
//! into the resolved `view`); and the golden-free checks against the CPU
//! model.

use lnszoom::classic::{classic_frame, classic_grid, grid_for};
use lnszoom::palette::{classic_palette, to_rgb8};
use lnszoom::pass::{Draw, LnszoomPass, smooth_uniforms, view_transform};
use lnszoom::rotozoom::{smooth_params, smooth_uv};
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
const TICKS: [i64; 6] = [20, 530, 1000, 1500, 2448, 3100];

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

fn render(gpu: &Gpu, pass: &mut LnszoomPass, tick: i64, style: Style, w: u32, h: u32) -> Vec<u8> {
    let frame = framing(w, h);
    match style {
        Style::Classic => {
            let grid = grid_for(&frame);
            let cells = classic_grid(tick, &grid);
            let palette = classic_palette(tick);
            render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
                let draw = Draw::Classic {
                    grid: &grid,
                    cells: &cells,
                    palette: &palette,
                };
                pass.draw(gpu, enc, target, &frame, draw)
            })
        }
        Style::Smooth => {
            let u = smooth_uniforms(tick as f64, &frame, pass.face_scale());
            render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
                pass.draw(gpu, enc, target, &frame, Draw::Smooth(u))
            })
        }
    }
}

fn pixel(rgba: &[u8], w: u32, x: usize, y: usize) -> [u8; 3] {
    let at = (y * w as usize + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

fn within(a: [u8; 3], b: [u8; 3], tol: u8) -> bool {
    a.iter().zip(b).all(|(&x, y)| x.abs_diff(y) <= tol)
}

#[test]
fn lnszoom_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    for tick in TICKS {
        for (style, name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut pass, tick, style, w, h);
                golden::check(&format!("lnszoom-{tick}-{name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn black_and_white_frames() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    for (style, name) in STYLES {
        for (w, h) in SHAPES {
            for tick in [0, 1195] {
                let rgba = render(&gpu, &mut pass, tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(|p| p[..3] == [0; 3]),
                    "{tick} {name} {w}x{h}: not black"
                );
            }
            for tick in [1196, 3195, 4000] {
                let rgba = render(&gpu, &mut pass, tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(|p| p[..3].iter().all(|&c| c >= 254)),
                    "{tick} {name} {w}x{h}: not white"
                );
            }
        }
    }
}

/// At 4:3 an original pixel is 5 × 6 output pixels; its centre is the
/// port's frame through the palette.
#[test]
fn classic_at_4_3_is_the_ports_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    let (w, h) = (1600, 1200);
    for tick in [1000, 2448] {
        let rgba = render(&gpu, &mut pass, tick, Style::Classic, w, h);
        let frame = classic_frame(tick);
        let pal = classic_palette(tick);
        for y in 0..200usize {
            for x in 0..320usize {
                let want = pal[usize::from(frame[y * 320 + x])].map(to_rgb8);
                let got = pixel(&rgba, w, 5 * x + 2, 6 * y + 3);
                assert!(
                    within(got, want, 1),
                    "tick {tick} ({x}, {y}): {got:?} {want:?}"
                );
            }
        }
    }
    // The grid texture is built once per grid size.
    assert_eq!(pass.grid_builds(), 1);
    render(&gpu, &mut pass, 1000, Style::Classic, 320, 180);
    render(&gpu, &mut pass, 1001, Style::Classic, 320, 180);
    assert_eq!(pass.grid_builds(), 2);
}

/// The interior rule (sharp-pixels spec §6.3): a source position whose
/// footprint `f` lies inside one source pixel.
fn interior(s: f64, f: f64) -> bool {
    let fr = s - s.floor();
    fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
}

/// Sharp pixels (sharp-pixels spec §4.6): at 1600×1200 (5 px a column, 6 a
/// row) at tick 300 (the whole face, no ball) every output pixel whose
/// footprint lies inside one painted picture pixel is that pixel's palette
/// colour, which is also what classic shows there.
#[test]
fn smooth_face_is_the_picture() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    let (w, h) = (1600u32, 1200u32);
    let d = lnszoom::data::data();
    assert_eq!(
        classic_palette(300),
        d.palette,
        "tick 300 is the plain palette"
    );
    let v = view_transform(&framing(w, h));
    let upp = f64::from(v.units_per_px);
    let (fx, fy) = (upp, upp / 1.2);
    let smooth = render(&gpu, &mut pass, 300, Style::Smooth, w, h);
    let classic = render(&gpu, &mut pass, 300, Style::Classic, w, h);
    let (mut area, mut checked) = (0usize, 0usize);
    for py in 0..h as usize {
        for px in 0..w as usize {
            let sx = (px as f64 + 0.5) * upp;
            let sy = (py as f64 + 0.5) * upp / 1.2;
            if !(48.0..282.0).contains(&sx) || !(7.0..189.0).contains(&sy) {
                continue;
            }
            area += 1;
            if !interior(sx, fx) || !interior(sy, fy) {
                continue;
            }
            checked += 1;
            let index = d.picture[sy as usize * 320 + sx as usize];
            let want = d.palette[usize::from(index)].map(to_rgb8);
            let got = pixel(&smooth, w, px, py);
            assert!(
                within(got, want, 2),
                "({px}, {py}) source ({sx:.3}, {sy:.3}): {got:?}, want {want:?}"
            );
            assert!(
                within(pixel(&classic, w, px, py), want, 1),
                "classic ({px}, {py})"
            );
        }
    }
    assert!(checked * 10 >= area, "{checked} interior of {area}");
}

/// Sharp pixels (sharp-pixels spec §4.7): where the rotozoomer magnifies
/// `rotpic`, every output pixel whose footprint lies inside one texel is that
/// texel's palette colour. The tick is the widest view that still has three
/// output pixels a texel, with no flash and no whitening, so the frame holds
/// the whole picture's detail.
#[test]
fn the_rotozoomer_shows_rotpic_pixels() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    let (w, h) = (1600u32, 1200u32);
    let frame = framing(w, h);
    let zoom = |tick: i64| {
        let p = smooth_params((tick - 1196) as f64);
        p[2].hypot(p[3])
    };
    let limit = 0.33 * 2048.0 / f64::from(view_transform(&frame).units_per_px);
    let quiet = |tick: &i64| {
        let u = smooth_uniforms(*tick as f64, &frame, 1);
        u.phase == lnszoom::pass::ROT
            && u.flash == 0.0
            && u.whiten == 0.0
            && u.lod_rot == 0.0
            && zoom(*tick) <= limit
    };
    let tick = (1196..3195i64)
        .filter(quiet)
        .max_by(|a, b| zoom(*a).total_cmp(&zoom(*b)))
        .expect("a magnified rotozoomer tick with no flash and no whitening");
    let k = smooth_params((tick - 1196) as f64);
    let upp = f64::from(view_transform(&frame).units_per_px);
    // The footprint: the gradient lengths of the affine map (spec §4.7).
    let q = (307.0 / 256.0) / 1.2;
    let fx = upp / 2048.0 * k[3].hypot(k[2] * q);
    let fy = upp / 2048.0 * k[2].hypot(k[3] * q);
    assert!(fx < 0.5 && fy < 0.5, "tick {tick}: footprint ({fx}, {fy})");
    let d = lnszoom::data::data();
    let rgba = render(&gpu, &mut pass, tick, Style::Smooth, w, h);
    let (mut area, mut checked) = (0usize, 0usize);
    let mut seen = [false; 256];
    for py in 0..h as usize {
        for px in 0..w as usize {
            let rx = (px as f64 + 0.5) * upp;
            let ry = (py as f64 + 0.5) * upp / 1.2;
            let [uu, vv] = smooth_uv(k, rx, ry);
            area += 1;
            if !interior(uu, fx) || !interior(vv, fy) {
                continue;
            }
            checked += 1;
            let (tu, tv) = (uu.floor().rem_euclid(256.0), vv.floor().rem_euclid(256.0));
            let index = d.rotpic[tv as usize * 256 + tu as usize];
            seen[usize::from(index)] = true;
            let want = d.palette[usize::from(index)].map(to_rgb8);
            let got = pixel(&rgba, w, px, py);
            assert!(
                within(got, want, 2),
                "tick {tick} ({px}, {py}) texel ({uu:.3}, {vv:.3}): {got:?}, want {want:?}"
            );
        }
    }
    assert!(
        checked * 10 >= area,
        "tick {tick}: {checked} interior of {area}"
    );
}

/// A classic draw between two smooth draws of the same tick leaves the
/// smooth frames byte-identical: no state leaks between styles.
#[test]
fn smooth_frames_are_pure_around_a_classic_draw() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    for tick in [1000, 2448] {
        let first = render(&gpu, &mut pass, tick, Style::Smooth, 320, 180);
        render(&gpu, &mut pass, tick, Style::Classic, 320, 180);
        let second = render(&gpu, &mut pass, tick, Style::Smooth, 320, 180);
        assert!(first == second, "tick {tick}: smooth frames differ");
    }
}

/// The painted edge reaches above the picture in 9:16, constant up each
/// column, in both styles (rulings LZ8, LZ9): smooth's filtered, classic's
/// row 6's cells through the palette.
#[test]
fn smooth_extends_the_painted_edge_in_9_16() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    let (w, h) = (180u32, 320u32);
    let frame = framing(w, h);
    let v = view_transform(&frame);
    let upp = f64::from(v.units_per_px);
    let top = 120.0 - upp * f64::from(h) / 2.0;
    let row_of = |j: u32| (top + (f64::from(j) + 0.5) * upp) / 1.2;
    // The last output row still at painted row 6.5 or above: the clamp holds
    // every row above it to its colour.
    let edge = (0..h).rev().find(|&j| row_of(j) <= 6.5).unwrap();
    // Classic's cell column under output column i, and row 6's colour there.
    let picture = &lnszoom::data::data().picture;
    let pal = classic_palette(300);
    let cell_x = |i: usize| (i as f64 + 0.5) * upp;
    let row6 = |i: usize| {
        let x = (cell_x(i).floor() as usize).clamp(47, 282);
        pal[usize::from(picture[6 * 320 + x])].map(to_rgb8)
    };
    let above: Vec<u32> = (0..h).filter(|&j| row_of(j) < 0.0).collect();
    assert!(above.len() > 50, "{} rows above the picture", above.len());
    let smooth = render(&gpu, &mut pass, 300, Style::Smooth, w, h);
    let classic = render(&gpu, &mut pass, 300, Style::Classic, w, h);
    for &j in &above {
        for i in 0..w as usize {
            let (got, want) = (
                pixel(&smooth, w, i, j as usize),
                pixel(&smooth, w, i, edge as usize),
            );
            assert!(within(got, want, 3), "({i}, {j}): {got:?} against {want:?}");
            // Skip a pixel whose centre is on a cell's edge.
            if (cell_x(i).fract() - 0.5).abs() < 0.49 && row_of(j) < -0.01 {
                let (got, want) = (pixel(&classic, w, i, j as usize), row6(i));
                assert!(
                    within(got, want, 1),
                    "classic ({i}, {j}): {got:?} against {want:?}"
                );
            }
        }
    }
    // Row 6's stone, picture x 266-276: output columns over it.
    let column = |x: f64| (x / upp) as usize;
    let lit =
        (column(266.0)..=column(277.0)).any(|i| pixel(&smooth, w, i, above[0] as usize) != [0; 3]);
    assert!(lit, "the stone does not reach the top");
    let lit =
        (column(266.0)..=column(277.0)).any(|i| pixel(&classic, w, i, above[0] as usize) != [0; 3]);
    assert!(lit, "classic's stone does not reach the top");
}
