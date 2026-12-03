//! `JellyPicture`: JPLOGO's settled picture under U2E's fade-in (the U2E spec §4.2, rulings
//! U16–U18). Step 0 is JPLOGO's last frame; by step 32 the picture is a white rectangle on
//! black in both styles; smooth's replacement art whitens by the indexed picture's rule.

use logos::pass::LogoPass;
use logos::picture;
use logos::timeline::{Kind, Timeline};
use logos::{JellyPicture, Logo};
use srr_core::{Framing, Style};
use srr_gpu::golden::{SHAPES, render_effect};
use srr_gpu::{Gpu, SAMPLES, render_to_rgba_samples, require_adapter};
use srr_picture::art;

fn draw(gpu: &Gpu, picture: &mut JellyPicture, n: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing::new(w, h);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        picture.draw(gpu, enc, target, &frame, n)
    })
}

/// The pixels wholly inside and wholly outside `rect` (output pixels), by index.
fn split(rect: [f64; 4], w: u32, h: u32) -> (Vec<usize>, Vec<usize>) {
    let (mut inside, mut outside) = (Vec::new(), Vec::new());
    for y in 0..h {
        for x in 0..w {
            let (x0, y0) = (f64::from(x), f64::from(y));
            let i = (y * w + x) as usize;
            if x0 >= rect[0] && x0 + 1.0 <= rect[2] && y0 >= rect[1] && y0 + 1.0 <= rect[3] {
                inside.push(i);
            } else if x0 + 1.0 <= rect[0] || x0 >= rect[2] || y0 + 1.0 <= rect[1] || y0 >= rect[3] {
                outside.push(i);
            }
        }
    }
    (inside, outside)
}

/// At step 0 the picture is JPLOGO's last frame, byte for byte, in both styles and four shapes.
#[test]
fn step_0_is_jplogos_last_frame() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut jplogo = Logo::jplogo(style);
        let mut picture = JellyPicture::new(&gpu, style);
        for (w, h) in SHAPES.into_iter().chain([(400, 300), (192, 108)]) {
            let last = render_effect(&gpu, &mut jplogo, Kind::Jp.last_tick() as f64, w, h);
            let drawn = draw(&gpu, &mut picture, 0.0, w, h);
            assert!(drawn == last, "{style} {w}x{h}: step 0 differs");
        }
    }
}

/// From step 32 (smooth: 31.5) every pixel wholly inside the settled picture's rectangle is
/// white, and from 32 every pixel wholly outside it black (smooth's backdrop has faded out), in both
/// styles and in 16:9, 9:16 and the original's 4:3 grid; at step 16 neither is.
#[test]
fn the_picture_whitens_into_a_white_rectangle_on_black() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut picture = JellyPicture::new(&gpu, style);
        for (w, h) in SHAPES.into_iter().chain([(1600, 1200)]) {
            let (inside, outside) = split(JellyPicture::rect(&Framing::new(w, h), style), w, h);
            assert!(inside.len() > (w * h / 5) as usize, "{style} {w}x{h}");
            let first = if style == Style::Smooth { 31.5 } else { 32.0 };
            for n in [first, 32.0, 33.0] {
                let rgba = draw(&gpu, &mut picture, n, w, h);
                let px = |i: usize| &rgba[i * 4..i * 4 + 3];
                let grey = inside.iter().filter(|&&i| px(i) != [255; 3]).count();
                assert_eq!(grey, 0, "{style} {w}x{h} step {n}: {grey} inside not white");
                // Smooth's backdrop reaches black at step 32.
                if n >= 32.0 {
                    let lit = outside.iter().filter(|&&i| px(i) != [0; 3]).count();
                    assert_eq!(lit, 0, "{style} {w}x{h} step {n}: {lit} outside not black");
                }
            }
            let rgba = draw(&gpu, &mut picture, 16.0, w, h);
            let white = inside.iter().filter(|&&i| rgba[i * 4] == 255).count();
            assert!(white < inside.len(), "{style} {w}x{h}: white at step 16");
        }
    }
}

/// The mean display value (0–1) of `rgba` over the pixels `at`.
fn mean(rgba: &[u8], at: &[usize]) -> f64 {
    let sum: f64 = at
        .iter()
        .flat_map(|&i| &rgba[i * 4..i * 4 + 3])
        .map(|&c| f64::from(c))
        .sum();
    sum / (at.len() * 3) as f64 / 255.0
}

/// Replacement art has no palette: it whitens as `min(1, v + 2n/63)` on its display value. The
/// indexed picture (the painting decoded through the whitened palette) gives the same where a
/// pixel is one palette colour; where the art's filtering blends colours, the art's clamp comes
/// after the blend. Over the picture at 16:9, the two keep within 0.02 of each other's mean
/// display value at every step (measured: 0.009 at step 0, where they differ by their own
/// detail, 0.0016 at 24) and are both white at 31.5.
#[test]
fn art_whitens_as_the_indexed_picture_does() {
    let Some(gpu) = require_adapter() else { return };
    let Some(png) = art::lookup(Kind::Jp.name()) else {
        return;
    };
    let strip = picture::jplogo_strip().unwrap();
    let timeline = Timeline::new(Kind::Jp, &strip);
    let state = timeline.at(Kind::Jp.last_tick() as f64, Style::Smooth);
    let mut with_art = LogoPass::new(&gpu, Kind::Jp, &strip, Style::Smooth, Some(png));
    let mut indexed = LogoPass::new(&gpu, Kind::Jp, &strip, Style::Smooth, None);
    let (w, h) = (1920, 1080);
    let frame = Framing::new(w, h);
    let (inside, _) = split(JellyPicture::rect(&frame, Style::Smooth), w, h);
    let render = |pass: &mut LogoPass, n: f64| {
        render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
            pass.draw_whitened(&gpu, enc, target, &state, &frame, n)
        })
    };
    for n in [0.0, 4.0, 8.0, 16.0, 24.0, 28.0, 31.5] {
        let a = mean(&render(&mut with_art, n), &inside);
        let b = mean(&render(&mut indexed, n), &inside);
        println!("step {n}: art {a:.4}, indexed {b:.4}");
        assert!(
            (a - b).abs() <= 0.02,
            "step {n}: art {a:.4}, indexed {b:.4}"
        );
        if n == 31.5 {
            assert_eq!((a, b), (1.0, 1.0));
        }
    }
}
