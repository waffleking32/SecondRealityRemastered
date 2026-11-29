//! LNS&ZOOM with the face's replacement art (`assets/art/lens.png`; the learned-art round,
//! `docs/superpowers/rulings/2026-11-28-learned-art.md`): the lens phase draws the art, the
//! rotozoomer's tile is built from it (`textures::rotpic_from_art`), and classic never reads it.
//! Art that is the picture itself (4x, nearest) draws what the index path draws; art that is a
//! different picture shows that picture in every phase.

use lnszoom::data::data;
use lnszoom::pass::{Draw, LnszoomPass, ROT, smooth_uniforms, view_transform};
use lnszoom::rotozoom::{smooth_params, smooth_uv};
use lnszoom::textures::rotpic_row;
use lnszoom::timeline::ROT_START;
use srr_core::Framing;
use srr_gpu::{Gpu, SAMPLES, render_to_rgba_samples, require_adapter};
use srr_picture::art;

/// The picture's painted bounds in picture pixels (columns 47-282, rows 6-189).
const PAINTED: ([f64; 2], [f64; 2]) = ([47.0, 6.0], [283.0, 190.0]);

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

fn smooth(gpu: &Gpu, pass: &mut LnszoomPass, tick: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = framing(w, h);
    let u = smooth_uniforms(tick, &frame, pass.face_scale());
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &frame, Draw::Smooth(u))
    })
}

fn classic(gpu: &Gpu, pass: &mut LnszoomPass, tick: i64, w: u32, h: u32) -> Vec<u8> {
    let frame = framing(w, h);
    let grid = lnszoom::classic::grid_for(&frame);
    let cells = lnszoom::classic::classic_grid(tick, &grid);
    let palette = lnszoom::palette::classic_palette(tick);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        let draw = Draw::Classic {
            grid: &grid,
            cells: &cells,
            palette: &palette,
        };
        pass.draw(gpu, enc, target, &frame, draw)
    })
}

fn pixel(rgba: &[u8], w: u32, x: usize, y: usize) -> [u8; 3] {
    let at = (y * w as usize + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

fn to8(v: u8) -> u8 {
    (f32::from(v) / 63.0 * 255.0).round() as u8
}

/// The picture's palette colours with the channels turned (`[r, g, b]` to `[g, b, r]`) when
/// `turned`: a different picture of the same shapes.
fn colour(index: u8, turned: bool) -> [u8; 3] {
    let [r, g, b] = data().palette[usize::from(index)].map(to8);
    if turned { [g, b, r] } else { [r, g, b] }
}

/// The face as 4x replacement art, enlarged by nearest neighbour: the picture itself, or with its
/// channels turned.
fn nearest_art(turned: bool) -> Vec<u8> {
    let rgba: Vec<[u8; 4]> = data().picture[..64_000]
        .iter()
        .map(|&i| {
            let [r, g, b] = colour(i, turned);
            [r, g, b, 255]
        })
        .collect();
    art::nearest_png(320, 200, &rgba, 4)
}

/// The share of pixels any of whose channels differ by more than `tol`, and the largest
/// difference, over the pixels `keep` keeps.
fn compare(
    a: &[u8],
    b: &[u8],
    w: u32,
    tol: u8,
    keep: impl Fn(usize, usize) -> bool,
) -> (f64, u8, usize) {
    let (mut n, mut off, mut worst) = (0usize, 0usize, 0u8);
    for (i, (p, q)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
        if !keep(i % w as usize, i / w as usize) {
            continue;
        }
        let d = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap();
        n += 1;
        off += usize::from(d > tol);
        worst = worst.max(d);
    }
    (off as f64 / n.max(1) as f64, worst, n)
}

/// `rgba` (w x h) averaged over kx x ky blocks.
fn reduce(rgba: &[u8], w: u32, h: u32, kx: u32, ky: u32) -> Vec<u8> {
    let (rw, rh) = (w / kx, h / ky);
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    for y in 0..rh {
        for x in 0..rw {
            let mut sum = [0u32; 4];
            for dy in 0..ky {
                for dx in 0..kx {
                    let at = (((y * ky + dy) * w + x * kx + dx) * 4) as usize;
                    for (c, v) in sum.iter_mut().enumerate() {
                        *v += u32::from(rgba[at + c]);
                    }
                }
            }
            out.extend(sum.map(|v| (v as f32 / (kx * ky) as f32).round() as u8));
        }
    }
    out
}

/// The flat rotozoomer's most zoomed-out tick, in a `w` x `h` frame, at which 4x art is still at
/// its level 0 (a tile texel at least four output pixels), with no flash and no whitening.
fn magnified_rot_tick(frame: &Framing) -> i64 {
    let zoom = |tick: i64| {
        let p = smooth_params((tick - ROT_START) as f64);
        p[2].hypot(p[3])
    };
    (ROT_START..3195)
        .filter(|&t| {
            let u = smooth_uniforms(t as f64, frame, 4);
            u.phase == ROT
                && u.flash == 0.0
                && u.whiten == 0.0
                && u.lod_rot == 0.0
                && u.tilt == [0.0; 4]
        })
        .max_by(|a, b| zoom(*a).total_cmp(&zoom(*b)))
        .expect("a flat, magnified rotozoomer tick with no flash and no whitening")
}

/// The shipped face (`assets/art/lens.png`) is 4x art that keeps the picture's black border
/// (review round 3's policy): every texel outside the painted bounds is black, so the border is
/// black, the frame beyond it is (the sampler clamps to the outermost texels), and the
/// rotozoomer's tile built from it has a black edge on every side.
#[test]
fn the_shipped_face_keeps_its_black_border() {
    let Some(png) = art::lookup("lens") else {
        return;
    };
    let img = srr_picture::validate_art(png, (320, 200), false, art::allowed_scales("lens"))
        .expect("the shipped lens.png");
    assert_eq!(img.scale, 4);
    let k = 4;
    let (x0, x1) = (PAINTED.0[0] as usize * k, PAINTED.1[0] as usize * k);
    let (y0, y1) = (PAINTED.0[1] as usize * k, PAINTED.1[1] as usize * k);
    let mut lit = 0usize;
    for (i, t) in img.texels.iter().enumerate() {
        let (x, y) = (i % 1280, i / 1280);
        if (x0..x1).contains(&x) && (y0..y1).contains(&y) {
            lit += usize::from(t[..3] != [0.0; 3]);
        } else {
            assert_eq!(
                t[..3],
                [0.0; 3],
                "texel ({x}, {y}) outside the painted bounds"
            );
        }
    }
    assert!(lit > 400_000, "{lit} lit texels");
    let tile = lnszoom::textures::rotpic_from_art(&img.texels, 4);
    let side = 1024;
    for i in 0..side {
        for t in [
            tile[i],
            tile[(side - 1) * side + i],
            tile[i * side],
            tile[i * side + side - 1],
        ] {
            assert_eq!(t[..3], [0.0; 3], "the tile's edge");
        }
    }
}

/// The art path at 1x is the index path. Art that is the picture itself (4x, nearest):
///
/// - the face at tick 300 (no ball) at 1600x1200, magnified so the art is at its level 0: every
///   output pixel whose centre is in the middle quarter of a painted pixel on both axes (all the
///   filter's taps read that pixel's texels) is the index path's colour within 2 levels;
/// - the ball at tick 1000, reduced to 1x (a picture pixel is 5 x 6 output pixels): at most 3 %
///   of blocks off by more than 3, none by more than 40 (measured 0.96 %, worst 20; the art is
///   filtered and the index path sharp, so where neighbouring pixels differ a block mixes them a
///   little differently);
/// - the flat, magnified rotozoomer: every output pixel inside one texel of the original's tile
///   (the interior rule) whose filter taps on the art's tile all read that same picture pixel is
///   the index path's colour within 2 levels. The art's tile maps its rows at the art's scale
///   (`rotpic_row`), so a third of its rows show the next picture row a little before the 1x
///   tile does (its rows step 10 in 11 in quarter rows, not whole rows); those are not compared.
#[test]
fn the_art_path_is_the_index_path() {
    let Some(gpu) = require_adapter() else { return };
    let mut index = LnszoomPass::with_art(&gpu, None);
    let art = nearest_art(false);
    let mut ours = LnszoomPass::with_art(&gpu, Some(&art));
    assert_eq!((index.face_scale(), ours.face_scale()), (1, 4));
    let (w, h) = (1600u32, 1200u32);
    let frame = framing(w, h);
    let upp = f64::from(view_transform(&frame).units_per_px);
    let (a, b) = (
        smooth(&gpu, &mut index, 300.0, w, h),
        smooth(&gpu, &mut ours, 300.0, w, h),
    );
    let middle = |s: f64| (0.375..0.625).contains(&(s - s.floor()));
    let mut checked = 0;
    for py in 0..h as usize {
        for px in 0..w as usize {
            let (sx, sy) = ((px as f64 + 0.5) * upp, (py as f64 + 0.5) * upp / 1.2);
            if !middle(sx) || !middle(sy) {
                continue;
            }
            let (got, want) = (pixel(&b, w, px, py), pixel(&a, w, px, py));
            assert!(
                got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 2),
                "tick 300 ({px}, {py}) source ({sx:.3}, {sy:.3}): art {got:?}, index {want:?}"
            );
            checked += 1;
        }
    }
    assert!(checked > 50_000, "{checked} pixels checked");

    let (a, b) = (
        smooth(&gpu, &mut index, 1000.0, w, h),
        smooth(&gpu, &mut ours, 1000.0, w, h),
    );
    let (ra, rb) = (reduce(&a, w, h, 5, 6), reduce(&b, w, h, 5, 6));
    let (share, worst, n) = compare(&ra, &rb, w / 5, 3, |_, _| true);
    eprintln!(
        "tick 1000: at 1x {:.3} % of {n} blocks off by more than 3, worst {worst}",
        100.0 * share
    );
    assert!(
        share <= 0.03 && worst <= 40,
        "tick 1000: {share} off, worst {worst}"
    );

    let tick = magnified_rot_tick(&frame);
    let k = smooth_params((tick - ROT_START) as f64);
    let q = (307.0 / 256.0) / 1.2;
    let (fx, fy) = (
        upp / 2048.0 * k[3].hypot(k[2] * q),
        upp / 2048.0 * k[2].hypot(k[3] * q),
    );
    let interior = |s: f64, f: f64| {
        let fr = s - s.floor();
        fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
    };
    let (a, b) = (
        smooth(&gpu, &mut index, tick as f64, w, h),
        smooth(&gpu, &mut ours, tick as f64, w, h),
    );
    let (mut inside, mut checked) = (0usize, 0usize);
    for py in 0..h as usize {
        for px in 0..w as usize {
            let [uu, vv] = smooth_uv(k, (px as f64 + 0.5) * upp, (py as f64 + 0.5) * upp / 1.2);
            if !interior(uu, fx) || !interior(vv, fy) {
                continue;
            }
            inside += 1;
            let (tu, tv) = (
                uu.floor().rem_euclid(256.0) as usize,
                vv.floor().rem_euclid(256.0) as usize,
            );
            let theirs = (tu + 32, rotpic_row(tv, 1).unwrap_or(0));
            if art_pixel(uu, vv) != Some(theirs) {
                continue;
            }
            checked += 1;
            let (got, want) = (pixel(&b, w, px, py), pixel(&a, w, px, py));
            assert!(
                got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 2),
                "tick {tick} ({px}, {py}) texel ({uu:.3}, {vv:.3}): art {got:?}, index {want:?}"
            );
        }
    }
    eprintln!("tick {tick}: {checked} of {inside} interior pixels compared");
    assert!(
        checked * 2 >= inside && checked > 100_000,
        "{checked} of {inside}"
    );
}

/// The picture pixel (column, row) whose texels hold the 2 x 2 texels nearest tile position
/// (`uu`, `vv`) (in the original's 256-texel units) at level 0 of the 4x tile, with a margin for
/// the footprint; `None` where they hold more than one. The filter is de-ringed (clamped to the
/// range of those four texels), so there it draws that pixel's colour exactly.
fn art_pixel(uu: f64, vv: f64) -> Option<(usize, usize)> {
    let source = |x: i64, y: i64| {
        let (x, y) = (x.rem_euclid(1024) as usize, y.rem_euclid(1024) as usize);
        ((x + 128) / 4, rotpic_row(y, 4).unwrap_or(0) / 4)
    };
    let (qx, qy) = (4.0 * uu - 0.5, 4.0 * vv - 0.5);
    let span = |q: f64| ((q - 0.1).floor() as i64)..=((q + 0.1).floor() as i64 + 1);
    let first = source(qx.floor() as i64, qy.floor() as i64);
    span(qx)
        .all(|x| span(qy).all(|y| source(x, y) == first))
        .then_some(first)
}

/// The rotozoomer's tile is the art's, not the picture's pixels: with art that is a different
/// picture (the face with its channels turned), every output pixel of the flat, magnified
/// rotozoomer whose filter taps all read one picture pixel's texels (the tile mapped at the art's
/// scale, `rotpic_row`) is that pixel's turned colour; the face at tick 300 is the turned
/// picture too. With the index path's tile the same pixels are the original colours.
#[test]
fn the_rotozoomer_reads_the_art() {
    let Some(gpu) = require_adapter() else { return };
    let art = nearest_art(true);
    let mut pass = LnszoomPass::with_art(&gpu, Some(&art));
    let (w, h) = (1600u32, 1200u32);
    let frame = framing(w, h);
    let upp = f64::from(view_transform(&frame).units_per_px);
    let tick = magnified_rot_tick(&frame);
    let k = smooth_params((tick - ROT_START) as f64);
    let rgba = smooth(&gpu, &mut pass, tick as f64, w, h);
    let d = data();
    let (mut checked, mut changed) = (0usize, 0usize);
    for py in (0..h as usize).step_by(3) {
        for px in 0..w as usize {
            let [uu, vv] = smooth_uv(k, (px as f64 + 0.5) * upp, (py as f64 + 0.5) * upp / 1.2);
            let Some((x, y)) = art_pixel(uu, vv) else {
                continue;
            };
            let first = d.picture[y * 320 + x];
            checked += 1;
            let want = colour(first, true);
            changed += usize::from(want != colour(first, false));
            let got = pixel(&rgba, w, px, py);
            assert!(
                got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 2),
                "tick {tick} ({px}, {py}) texel ({uu:.3}, {vv:.3}): {got:?}, want {want:?}"
            );
        }
    }
    assert!(
        checked > 50_000 && changed > 10_000,
        "{checked} checked, {changed} changed"
    );
    // The face in the lens phase is the turned picture too.
    let face = smooth(&gpu, &mut pass, 300.0, w, h);
    let (sx, sy) = (160.5, 100.5);
    let (px, py) = ((sx / upp) as usize, (sy * 1.2 / upp) as usize);
    let i = d.picture[100 * 320 + 160];
    let got = pixel(&face, w, px, py);
    let want = colour(i, true);
    assert!(
        got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 2),
        "face {got:?}, want {want:?}"
    );
}

/// Classic never reads the art: its frames with any art are the frames without, byte for byte.
#[test]
fn classic_ignores_the_art() {
    let Some(gpu) = require_adapter() else { return };
    let mut index = LnszoomPass::with_art(&gpu, None);
    let art = nearest_art(true);
    let mut ours = LnszoomPass::with_art(&gpu, Some(&art));
    for (w, h) in [(320u32, 180u32), (180, 320)] {
        for tick in [20i64, 530, 1000, 1500, 2448, 3100] {
            assert!(
                classic(&gpu, &mut index, tick, w, h) == classic(&gpu, &mut ours, tick, w, h),
                "classic {tick} {w}x{h}"
            );
        }
    }
}

/// The shipped face keeps its black border on screen as the pixel picture does (review round 3):
/// every output pixel whose footprint, widened by the art filter's reach (one picture pixel), lies
/// outside the painted bounds is black, in every shape, in the wipe, the whole face and around
/// the ball.
#[test]
fn the_bundled_face_keeps_its_black_border() {
    if art::lookup("lens").is_none() {
        return;
    }
    let Some(gpu) = require_adapter() else { return };
    let mut pass = LnszoomPass::new(&gpu);
    assert_eq!(pass.face_scale(), 4);
    for (w, h) in [(1600u32, 900u32), (900, 1600)] {
        let frame = framing(w, h);
        let upp = f64::from(view_transform(&frame).units_per_px);
        let left = 160.0 - upp * f64::from(w) / 2.0;
        let top = 120.0 - upp * f64::from(h) / 2.0;
        for tick in [20i64, 300, 1000] {
            let u = smooth_uniforms(tick as f64, &frame, pass.face_scale());
            let ball = (u.fade_in > 0.0).then_some(u.centre.map(f64::from));
            let rgba = smooth(&gpu, &mut pass, tick as f64, w, h);
            let mut border = 0usize;
            for py in 0..h as usize {
                for px in 0..w as usize {
                    let r = [
                        left + (px as f64 + 0.5) * upp,
                        top + (py as f64 + 0.5) * upp,
                    ];
                    if ball.is_some_and(|c| (r[0] - c[0]).hypot(r[1] - c[1]) < 62.0) {
                        continue;
                    }
                    let reach = 0.51 * upp + 1.0;
                    let x = [r[0] - reach, r[0] + reach];
                    let y = [r[1] / 1.2 - reach, r[1] / 1.2 + reach];
                    let outside = x[1] <= PAINTED.0[0]
                        || x[0] >= PAINTED.1[0]
                        || y[1] <= PAINTED.0[1]
                        || y[0] >= PAINTED.1[1];
                    if outside {
                        border += 1;
                        assert_eq!(
                            pixel(&rgba, w, px, py),
                            [0; 3],
                            "{w}x{h} tick {tick} ({px}, {py})"
                        );
                    }
                }
            }
            assert!(border > 100_000, "{w}x{h} tick {tick}: {border}");
        }
    }
}
