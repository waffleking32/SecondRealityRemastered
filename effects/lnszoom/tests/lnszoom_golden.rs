//! LNS&ZOOM on the GPU (spec §4.8, §5): golden frames at ticks 20 (the
//! wipe), 530 (the ball fading in), 1000 (the clear ball), 1500 (an eye,
//! turned; smooth's floor starting to tilt), 2448 (the tiles; smooth's floor
//! at 58°) and 3100 (washed toward white), in both styles, and smooth's tilted
//! floor at 1896 (50°, close in) and 2796 (easing down, the far zoom-out),
//! landscape and portrait, rendered through `LnszoomPass` into a 4-sample
//! target as the player and export create it (the pass draws single-sample
//! into the resolved `view`); and the golden-free checks against the CPU
//! model. The goldens draw the bundled face art (`assets/art/lens.png`) when
//! there is one; the checks of the original's pixels build the pass without
//! art (`LnszoomPass::with_art(.., None)`). The art's own checks are in
//! `art.rs`.

use lnszoom::classic::{classic_frame, classic_grid, grid_for};
use lnszoom::palette::{classic_palette, to_rgb8};
use lnszoom::pass::{Draw, LnszoomPass, smooth_uniforms, view_transform};
use lnszoom::rotozoom::{smooth_params, smooth_uv};
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
const TICKS: [i64; 6] = [20, 530, 1000, 1500, 2448, 3100];
/// Smooth only: the tilted floor (review round 5; round 4's `lnszoom-tilt-*` goldens). Classic's
/// rotozoom is flat, and its frames at these ticks are no different from 1500's and 2448's.
const SMOOTH_TICKS: [i64; 2] = [1896, 2796];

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
    for tick in SMOOTH_TICKS {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut pass, tick, Style::Smooth, w, h);
            golden::check(&format!("lnszoom-{tick}-smooth-{w}x{h}"), w, h, &rgba);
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
    let mut pass = LnszoomPass::with_art(&gpu, None);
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
/// the whole picture's detail, and with the plane flat (the tilted floor's
/// pixels are `tilt.rs`'s `the_tilted_floor_is_the_cpu_reference`).
#[test]
fn the_rotozoomer_shows_rotpic_pixels() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::with_art(&gpu, None);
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
            && u.tilt == [0.0; 4]
            && zoom(*tick) <= limit
    };
    let tick = (1196..3195i64)
        .filter(quiet)
        .max_by(|a, b| zoom(*a).total_cmp(&zoom(*b)))
        .expect("a flat, magnified rotozoomer tick with no flash and no whitening");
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

/// The picture's painted bounds in picture pixels: columns 47–282, rows
/// 6–189. Everything else of the 320×200 picture is index 0, its own black
/// border.
const PAINTED: ([f64; 2], [f64; 2]) = ([47.0, 6.0], [283.0, 190.0]);

/// Review round 3, "Leave the black border on the image. Same for all
/// static images": smooth smeared the painted edge over the picture's own
/// black border and on to the frame's edge (rulings LZ7, LZ8): the stones on
/// columns 47 and 282 became pipes to the sides, and row 189's neck two bars
/// down a portrait frame. Now the face is the picture: every output pixel
/// outside the painted bounds is black, the border's index 0 and the same
/// black beyond the picture, in every shape; in the wipe as well, and around
/// the ball.
#[test]
fn the_smooth_face_keeps_its_black_border() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::with_art(&gpu, None);
    let d = lnszoom::data::data();
    assert_eq!(d.palette[0], [0, 0, 0], "index 0 is black");
    for (y, row) in d.picture.chunks(320).take(200).enumerate() {
        for (x, &i) in row.iter().enumerate() {
            let inside = (47..=282).contains(&x) && (6..=189).contains(&y);
            assert!(inside || i == 0, "({x}, {y}) is painted outside the bounds");
        }
    }
    for (w, h) in [(1600u32, 900u32), (1600, 1200), (900, 900), (900, 1600)] {
        let frame = framing(w, h);
        let upp = f64::from(view_transform(&frame).units_per_px);
        // The frame's top-left corner in units: `fit_inside(320, 240)`
        // centred on (160, 120).
        let left = 160.0 - upp * f64::from(w) / 2.0;
        let top = 120.0 - upp * f64::from(h) / 2.0;
        for tick in [20i64, 300, 1000] {
            let u = smooth_uniforms(tick as f64, &frame, pass.face_scale());
            let ball = (u.fade_in > 0.0).then_some(u.centre.map(f64::from));
            let rgba = render(&gpu, &mut pass, tick, Style::Smooth, w, h);
            let (mut border, mut painted) = (0usize, 0usize);
            for py in 0..h as usize {
                for px in 0..w as usize {
                    let r = [
                        left + (px as f64 + 0.5) * upp,
                        top + (py as f64 + 0.5) * upp,
                    ];
                    if ball.is_some_and(|c| (r[0] - c[0]).hypot(r[1] - c[1]) < 62.0) {
                        continue;
                    }
                    // The pixel's footprint in picture pixels, with a margin.
                    let x = [r[0] - 0.51 * upp, r[0] + 0.51 * upp];
                    let y = [(r[1] - 0.51 * upp) / 1.2, (r[1] + 0.51 * upp) / 1.2];
                    let outside = x[1] <= PAINTED.0[0]
                        || x[0] >= PAINTED.1[0]
                        || y[1] <= PAINTED.0[1]
                        || y[0] >= PAINTED.1[1];
                    if outside {
                        border += 1;
                        assert_eq!(
                            pixel(&rgba, w, px, py),
                            [0; 3],
                            "{w}x{h} tick {tick} ({px}, {py}) = picture ({:.1}, {:.1})",
                            r[0],
                            r[1] / 1.2
                        );
                    } else {
                        painted += usize::from(pixel(&rgba, w, px, py) != [0; 3]);
                    }
                }
            }
            assert!(
                border > 100_000,
                "{w}x{h} tick {tick}: {border} border pixels"
            );
            assert!(
                painted > 50_000,
                "{w}x{h} tick {tick}: {painted} lit pixels"
            );
        }
    }
}

/// Classic is unchanged: the painted edge reaches above the picture in 9:16,
/// constant up each column (ruling LZ9): row 6's cells through the palette.
#[test]
fn classic_extends_the_painted_edge_in_9_16() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    let (w, h) = (180u32, 320u32);
    let frame = framing(w, h);
    let v = view_transform(&frame);
    let upp = f64::from(v.units_per_px);
    let top = 120.0 - upp * f64::from(h) / 2.0;
    let row_of = |j: u32| (top + (f64::from(j) + 0.5) * upp) / 1.2;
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
    let classic = render(&gpu, &mut pass, 300, Style::Classic, w, h);
    for &j in &above {
        for i in 0..w as usize {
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
        (column(266.0)..=column(277.0)).any(|i| pixel(&classic, w, i, above[0] as usize) != [0; 3]);
    assert!(lit, "classic's stone does not reach the top");
}
