//! LNS&ZOOM with the face's replacement art (`assets/art/lens.png`): the lens phase draws the art, the
//! rotozoomer's tile is built from it (`textures::rotpic_from_art`), and classic never reads it.
//! Art that is the picture itself (4x, nearest) draws what the index path draws; art that is a
//! different picture shows that picture in every phase.

mod common;

use common::{
    PAINTED, affine_footprint, assert_black_outside_painted, classic, frame_origin, interior,
    magnified_rot_tick, smooth,
};
use lnszoom::data::data;
use lnszoom::palette::to_rgb8;
use lnszoom::pass::{LnszoomPass, smooth_uniforms};
use lnszoom::rotozoom::{smooth_params, smooth_uv};
use lnszoom::textures::rotpic_row;
use lnszoom::timeline::ROT_START;
use srr_core::Framing;
use srr_gpu::golden::{differ, pixel, reduce};
use srr_gpu::require_adapter;
use srr_picture::art;

/// The picture's palette colours with the channels turned (`[r, g, b]` to `[g, b, r]`) when
/// `turned`: a different picture of the same shapes.
fn colour(index: u8, turned: bool) -> [u8; 3] {
    let [r, g, b] = data().palette[usize::from(index)].map(to_rgb8);
    if turned { [g, b, r] } else { [r, g, b] }
}

/// The face as 4x replacement art, enlarged by nearest neighbour: the picture itself, or with its
/// channels turned.
fn nearest_art(turned: bool) -> Vec<u8> {
    let rgba: Vec<[u8; 4]> = data()
        .picture
        .iter()
        .map(|&i| {
            let [r, g, b] = colour(i, turned);
            [r, g, b, 255]
        })
        .collect();
    art::nearest_png(320, 200, &rgba, 4)
}

/// The shipped face (`assets/art/lens.png`) is 4x art that keeps the picture's black border
/// as every static picture does: every texel outside the painted bounds is black, so the border is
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
///   of blocks off by more than 3, none by more than 40 (the art is filtered and the index path
///   sharp, so where neighbouring pixels differ a block mixes them a little differently);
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
    let frame = Framing::new(w, h);
    let (_, _, upp) = frame_origin(&frame);
    let (a, b) = (
        smooth(&gpu, &mut index, 300.0, true, w, h),
        smooth(&gpu, &mut ours, 300.0, true, w, h),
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
        smooth(&gpu, &mut index, 1000.0, true, w, h),
        smooth(&gpu, &mut ours, 1000.0, true, w, h),
    );
    let (ra, rb) = (reduce(&a, w, h, 5, 6), reduce(&b, w, h, 5, 6));
    let (share, worst) = differ(&ra, &rb, 3, |_| true);
    assert!(
        share <= 0.03 && worst <= 40,
        "tick 1000: {share} off, worst {worst}"
    );

    let tick = magnified_rot_tick(&frame, 4, f64::INFINITY);
    let k = smooth_params((tick - ROT_START) as f64);
    let (fx, fy) = affine_footprint(k, upp);
    let (a, b) = (
        smooth(&gpu, &mut index, tick as f64, true, w, h),
        smooth(&gpu, &mut ours, tick as f64, true, w, h),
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
    let frame = Framing::new(w, h);
    let (_, _, upp) = frame_origin(&frame);
    let tick = magnified_rot_tick(&frame, 4, f64::INFINITY);
    let k = smooth_params((tick - ROT_START) as f64);
    let rgba = smooth(&gpu, &mut pass, tick as f64, true, w, h);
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
    let face = smooth(&gpu, &mut pass, 300.0, true, w, h);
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

/// The shipped face keeps its black border on screen as the pixel picture does:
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
        let frame = Framing::new(w, h);
        let (_, _, upp) = frame_origin(&frame);
        let reach = 0.51 * upp + 1.0;
        for tick in [20i64, 300, 1000] {
            let u = smooth_uniforms(tick as f64, &frame, pass.face_scale());
            let rgba = smooth(&gpu, &mut pass, tick as f64, true, w, h);
            let what = format!("{w}x{h} tick {tick}");
            let (border, _) = assert_black_outside_painted(&rgba, &frame, &u, [reach; 2], &what);
            assert!(border > 100_000, "{w}x{h} tick {tick}: {border}");
        }
    }
}
