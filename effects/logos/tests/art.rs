//! BEGLOGO's and JPLOGO's shipped replacement art (`assets/art/beglogo.png`, `jplogo.png`, LOGOS
//! ruling LG-A1): what the parts draw in smooth, registered to the pictures, with the invariants
//! the recipes keep (`scripts/art/make.sh`): the title's flat white exact, and the jelly's frame
//! lines, black sides and mark the source's own texels, the model's output only inside the
//! painting. Classic never reads art (`classic_never_reads_the_art`).

use logos::Logo;
use logos::pass::LogoPass;
use logos::picture::{self, CROP_LEFT, HEIGHT, Picture, STRIP_WIDTH, WIDTH};
use logos::timeline::{Kind, Timeline};
use srr_core::{Framing, Style};
use srr_gpu::golden::{SHAPES, pixel, render_effect};
use srr_gpu::{SAMPLES, render_to_rgba_samples, require_adapter, srgb};
use srr_picture::{ArtImage, art, validate_art};

/// The art's scale: 4x.
const K: usize = 4;
/// JPLOGO's painting, whole-picture columns 72-252 (the strip's 2-182); the model's output is
/// art columns 288-1011.
const PAINTING: (usize, usize) = (72, 253);

fn shipped(name: &str) -> Option<ArtImage> {
    let png = art::lookup(name)?;
    let img = validate_art(
        png,
        (WIDTH as u32, HEIGHT as u32),
        false,
        art::allowed_scales(name),
    )
    .unwrap_or_else(|e| panic!("the shipped {name}.png: {e:#}"));
    assert_eq!(img.scale as usize, K, "{name}");
    Some(img)
}

/// An art texel as 8-bit sRGB.
fn byte(t: [f32; 4]) -> [u8; 3] {
    [0, 1, 2].map(|c| (srgb::encode(t[c].clamp(0.0, 1.0)) * 255.0).round() as u8)
}

/// A picture's colour at (x, y), 8-bit as picture-review writes it (`widen6`).
fn colour(p: &Picture, x: usize, y: usize) -> [u8; 3] {
    p.palette[usize::from(p.pixels[y * p.width + x])].map(srgb::widen6)
}

/// The art's 4 x 4 block at picture texel (x, y), shifted by (dx, dy) art texels, averaged in
/// display values.
fn block(img: &ArtImage, x: usize, y: usize, dx: i64, dy: i64) -> [f64; 3] {
    let w = img.width as i64;
    let h = img.height as i64;
    let mut sum = [0.0; 3];
    for v in 0..K as i64 {
        for u in 0..K as i64 {
            let ax = (x as i64 * K as i64 + u + dx).clamp(0, w - 1);
            let ay = (y as i64 * K as i64 + v + dy).clamp(0, h - 1);
            let b = byte(img.texels[(ay * w + ax) as usize]);
            for c in 0..3 {
                sum[c] += f64::from(b[c]);
            }
        }
    }
    sum.map(|s| s / (K * K) as f64)
}

/// Over the texels `cells`, the mean absolute difference between the art's blocks shifted by
/// (dx, dy) art texels and the picture's colours, and the mean of each.
fn compare(
    img: &ArtImage,
    pic: &Picture,
    cells: &[(usize, usize)],
    dx: i64,
    dy: i64,
) -> (f64, [f64; 3], [f64; 3]) {
    let (mut err, mut art_mean, mut pic_mean) = (0.0, [0.0; 3], [0.0; 3]);
    for &(x, y) in cells {
        let a = block(img, x, y, dx, dy);
        let p = colour(pic, x, y);
        for c in 0..3 {
            err += (a[c] - f64::from(p[c])).abs();
            art_mean[c] += a[c];
            pic_mean[c] += f64::from(p[c]);
        }
    }
    let n = cells.len() as f64;
    (
        err / (3.0 * n),
        art_mean.map(|m| m / n),
        pic_mean.map(|m| m / n),
    )
}

/// The art is registered to the picture (its blocks match the picture's texels best unshifted,
/// to the art texel) and keeps its mean level (within 3/255 per channel; the model lifts the
/// jelly's painting by about 2/255 in display values, which the frames show as about 1/255).
fn assert_registered(name: &str, img: &ArtImage, pic: &Picture, cells: &[(usize, usize)]) {
    let (at_zero, art_mean, pic_mean) = compare(img, pic, cells, 0, 0);
    for (dx, dy) in [
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-2, 0),
        (2, 0),
        (0, -2),
        (0, 2),
    ] {
        let (shifted, _, _) = compare(img, pic, cells, dx, dy);
        assert!(
            shifted > at_zero,
            "{name}: shifted ({dx}, {dy}) art texels matches better, {shifted:.3} < {at_zero:.3}"
        );
    }
    for c in 0..3 {
        assert!(
            (art_mean[c] - pic_mean[c]).abs() <= 3.0,
            "{name} channel {c}: art mean {:.2}, picture {:.2}",
            art_mean[c],
            pic_mean[c]
        );
    }
    println!(
        "{name}: mean |art block - picture| {at_zero:.2}/255; means art {art_mean:.2?}, picture {pic_mean:.2?}"
    );
}

/// Whether every texel within `r` of (x, y) (clamped to the picture) is pure white.
fn white_around(white: &[bool], x: usize, y: usize, r: usize) -> bool {
    (y.saturating_sub(r)..=(y + r).min(HEIGHT - 1))
        .all(|v| (x.saturating_sub(r)..=(x + r).min(WIDTH - 1)).all(|u| white[v * WIDTH + u]))
}

fn title_white(pic: &Picture) -> Vec<bool> {
    (0..WIDTH * HEIGHT)
        .map(|i| colour(pic, i % WIDTH, i / WIDTH) == [255; 3])
        .collect()
}

/// The title's art: the flat white is exact (every texel of a source texel whose 5 x 5
/// neighbourhood is white, `scripts/art/flat_white.py`), and the art is registered to the
/// picture with its mean level.
#[test]
fn the_title_art_is_registered_and_its_flat_white_exact() {
    let Some(img) = shipped("beglogo") else {
        return;
    };
    let pic = picture::beglogo().unwrap();
    let white = title_white(&pic);
    let mut flat = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            if !white_around(&white, x, y, 2) {
                continue;
            }
            flat += 1;
            for v in 0..K {
                for u in 0..K {
                    let t = img.texels[(y * K + v) * img.width as usize + x * K + u];
                    assert_eq!(t[..3], [1.0; 3], "texel ({}, {})", x * K + u, y * K + v);
                }
            }
        }
    }
    assert!(flat > 50_000, "{flat} flat white texels");
    let cells: Vec<(usize, usize)> = (0..WIDTH * HEIGHT)
        .map(|i| (i % WIDTH, i / WIDTH))
        .collect();
    assert_registered("beglogo", &img, &pic, &cells);
}

/// The jelly's art: outside the painting (art columns 288-1011) every texel is the source's own
/// colour, enlarged by nearest neighbour: the white frame lines (columns 70, 71, 253, 254), the
/// black sides and the mark (columns 256, 257). The painting is registered to the strip's texels
/// (strip column c is whole-picture column 70 + c) with its mean level.
#[test]
fn the_jelly_art_keeps_the_frame_and_lines_up_with_the_strip() {
    let Some(img) = shipped("jplogo") else {
        return;
    };
    let whole = picture::jplogo().unwrap();
    let strip = picture::jplogo_strip().unwrap();
    let aw = img.width as usize;
    for ay in 0..HEIGHT * K {
        for ax in (0..aw).filter(|&x| !(PAINTING.0 * K..PAINTING.1 * K).contains(&x)) {
            let want = colour(&whole, ax / K, ay / K);
            assert_eq!(byte(img.texels[ay * aw + ax]), want, "texel ({ax}, {ay})");
        }
    }
    for x in [70, 71, 253, 254] {
        assert!(
            (0..HEIGHT).all(|y| colour(&whole, x, y) == [255; 3]),
            "column {x}"
        );
    }
    // The strip is the whole picture's columns CROP_LEFT.. (its 0 remapped to the black 64).
    for y in 0..HEIGHT {
        for c in 0..STRIP_WIDTH - 1 {
            assert_eq!(colour(&strip, c, y), colour(&whole, CROP_LEFT + c, y));
        }
    }
    let cells: Vec<(usize, usize)> = (0..HEIGHT)
        .flat_map(|y| (PAINTING.0..PAINTING.1).map(move |x| (x, y)))
        .collect();
    assert_registered("jplogo", &img, &whole, &cells);
}

/// `pass` at `t` into a `w`x`h` target.
fn render(
    gpu: &srr_gpu::Gpu,
    timeline: &Timeline,
    pass: &mut LogoPass,
    t: f64,
    style: Style,
    (w, h): (u32, u32),
) -> Vec<u8> {
    let frame = Framing::new(w, h);
    let state = timeline.at(t, style);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &state, &frame)
    })
}

/// The parts draw the shipped art in smooth: `Logo::beglogo` and `Logo::jplogo` render what a
/// pass given the shipped file renders, which is not the sharp pixels.
#[test]
fn the_parts_draw_the_shipped_art() {
    let Some(gpu) = require_adapter() else { return };
    for (kind, make, t, pic) in [
        (
            Kind::Beg,
            Logo::beglogo as fn(Style) -> Logo,
            171.0,
            picture::beglogo().unwrap(),
        ),
        (
            Kind::Jp,
            Logo::jplogo,
            635.0,
            picture::jplogo_strip().unwrap(),
        ),
    ] {
        let Some(png) = art::lookup(kind.name()) else {
            continue;
        };
        let timeline = Timeline::new(kind, &pic);
        let mut with_art = LogoPass::new(&gpu, kind, &pic, Style::Smooth, Some(png));
        let mut pixels = LogoPass::new(&gpu, kind, &pic, Style::Smooth, None);
        for (w, h) in SHAPES {
            let mut effect = make(Style::Smooth);
            let drawn = render_effect(&gpu, &mut effect, t, w, h);
            let a = render(&gpu, &timeline, &mut with_art, t, Style::Smooth, (w, h));
            let b = render(&gpu, &timeline, &mut pixels, t, Style::Smooth, (w, h));
            assert!(drawn == a, "{kind:?} {w}x{h}: not the shipped art");
            assert!(drawn != b, "{kind:?} {w}x{h}: the sharp pixels");
        }
    }
}

/// Classic never reads the art: `Logo` in classic draws what a pass without art draws.
#[test]
fn classic_never_reads_the_art() {
    let Some(gpu) = require_adapter() else { return };
    for (kind, make, t, pic) in [
        (
            Kind::Beg,
            Logo::beglogo as fn(Style) -> Logo,
            100.0,
            picture::beglogo().unwrap(),
        ),
        (
            Kind::Jp,
            Logo::jplogo,
            100.0,
            picture::jplogo_strip().unwrap(),
        ),
    ] {
        let timeline = Timeline::new(kind, &pic);
        let mut pass = LogoPass::new(&gpu, kind, &pic, Style::Classic, None);
        let (w, h) = SHAPES[0];
        let mut effect = make(Style::Classic);
        let drawn = render_effect(&gpu, &mut effect, t, w, h);
        let want = render(&gpu, &timeline, &mut pass, t, Style::Classic, (w, h));
        assert!(drawn == want, "{kind:?}");
    }
}

/// The title's white is exact on screen: with the art, every output pixel outside the picture
/// (16:9's sides) or over a texel whose neighbourhood is white far enough for the filter's taps
/// at the frame's level is (255, 255, 255), so the picture meets the margin without a join.
#[test]
fn the_title_white_meets_the_margins_exactly() {
    let Some(gpu) = require_adapter() else { return };
    if art::lookup("beglogo").is_none() {
        return;
    }
    let pic = picture::beglogo().unwrap();
    let white = title_white(&pic);
    // (size, the texels the filter can reach at that size's level).
    for ((w, h), reach) in [
        ((1600u32, 1200u32), 3usize),
        ((640, 360), 6),
        ((1920, 1080), 3),
    ] {
        let mut effect = Logo::beglogo(Style::Smooth);
        let rgba = render_effect(&gpu, &mut effect, 171.0, w, h);
        // Units per pixel: the 4:3 frame fitted inside, centred.
        let k = (320.0 / f64::from(w)).max(240.0 / f64::from(h));
        let left = 160.0 - k * f64::from(w) / 2.0;
        let top = 120.0 - k * f64::from(h) / 2.0;
        let (mut margin, mut flat) = (0, 0);
        for py in 0..h as usize {
            for px in 0..w as usize {
                let ux = left + (px as f64 + 0.5) * k;
                let row = (top + (py as f64 + 0.5) * k) / 0.6;
                let inside = (0.0..320.0).contains(&ux) && (0.0..400.0).contains(&row);
                if inside {
                    let (x, y) = (ux as usize, row as usize);
                    if !white_around(&white, x, y, reach) {
                        continue;
                    }
                    flat += 1;
                } else {
                    margin += 1;
                }
                assert_eq!(
                    pixel(&rgba, w, px, py),
                    [255; 3],
                    "{w}x{h} pixel ({px}, {py}), picture ({ux:.2}, {row:.2})"
                );
            }
        }
        assert!(flat > (w * h / 5) as usize, "{w}x{h}: {flat} flat pixels");
        println!("{w}x{h}: {margin} margin and {flat} flat-white pixels exactly white");
    }
}

/// The jelly at rest at 4:3 (1600x1200: a unit is 5 output pixels, a row 3): strip column c
/// covers output x 5·(68 + c) to 5·(69 + c). The white frame lines (strip columns 0, 1 and 183,
/// and the synthetic border 184) are pure white in every row from the silhouette's edge to
/// within 3 pixels (the filter's reach, half a picture pixel) of the painting, with no dark
/// fringe from the black left of the strip; the backdrop is outside.
#[test]
fn the_jelly_frame_lines_stay_crisp_white() {
    let Some(gpu) = require_adapter() else { return };
    if art::lookup("jplogo").is_none() {
        return;
    }
    let (w, h) = (1600u32, 1200u32);
    let mut effect = Logo::jplogo(Style::Smooth);
    let rgba = render_effect(&gpu, &mut effect, 635.0, w, h);
    let x_of = |c: usize| 5 * (68 + c);
    for py in 2..h as usize - 2 {
        for px in (x_of(0)..x_of(2) - 3).chain(x_of(183) + 3..x_of(185)) {
            assert_eq!(pixel(&rgba, w, px, py), [255; 3], "({px}, {py})");
        }
        for px in [x_of(0) - 1, x_of(185)] {
            assert!(pixel(&rgba, w, px, py)[0] < 128, "backdrop at ({px}, {py})");
        }
    }
}
