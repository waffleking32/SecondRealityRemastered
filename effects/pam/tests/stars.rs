//! PAM smooth's stars under the explosion (review round 3, after review):
//! where the explosion's mask covers a star, the star is still drawn as a
//! sharp point at its place in the sky, as bright as the frame leaves it,
//! not as the frames' star texel filtered and scaled into a soft blob.

use landscape::Panorama;
use pam::anim;
use pam::pass::{PamPass, Params, VISIBILITY_MAX, frame_texels, star_visibility, starless_page};
use srr_core::{Framing, Style};
use srr_gpu::{SAMPLES, render_to_rgba_samples, require_adapter, srgb};

/// Linear luminance of each pixel.
fn luminance(rgba: &[u8]) -> Vec<f32> {
    rgba.chunks(4)
        .map(|p| {
            let c = [p[0], p[1], p[2]].map(|v| srgb::decode(f32::from(v) / 255.0));
            0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
        })
        .collect()
}

/// At three ticks where two frames blend at different scales, at 2560 × 1440
/// (8 output pixels a texel), every on-screen star whose texels the mask
/// covers in both frames, and which both frames leave at least 0.9 of its
/// contrast, shows a sharp point: the brightest of the five samples at its
/// centre stands above the mean of four samples 4 pixels out by more than
/// 0.004 in linear luminance (8 of 10 stars at least; the median above
/// 0.008). Before this, the drawn star was taken out under the mask and the
/// frames' star texel came back as a blob over a texel wide: the same measure
/// gave a median of 0.0003.
#[test]
fn stars_under_the_explosion_stay_sharp_points() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = PamPass::new(&gpu).unwrap();
    let canvas = landscape::canvas::build(&Panorama::decode().unwrap());
    let masks = frame_texels();
    let vis = star_visibility(&canvas, &starless_page(&canvas));
    let at_least = (0.9 / VISIBILITY_MAX * 255.0) as u8;
    let (w, h) = (2560u32, 1440u32);
    let xform = landscape::band_transform(&Framing {
        width: w,
        height: h,
    });
    let on = landscape::stars::on_screen(&canvas.smooth.stars, xform, w, h, 320.0);
    let mut sharp = Vec::new();
    for tick in [266.5, 276.0, 287.3] {
        let (p, _) = Params::at(tick, Style::Smooth, xform, (w, h));
        let alpha = p.weights[0];
        assert!(alpha > 0.2 && alpha < 0.8, "tick {tick}: α {alpha}");
        let frames = [p.state[2] as usize, p.state[3] as usize];
        let rgba = render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(&gpu, enc, target, tick, Style::Smooth, xform)
        });
        let lum = luminance(&rgba);
        for &(id, sx, sy) in &on {
            if sx < 16.0 || sy < 16.0 || sx > (w - 16) as f32 || sy > (h - 16) as f32 {
                continue;
            }
            let star = &canvas.smooth.stars[id as usize];
            let page: Option<Vec<usize>> = star
                .texels
                .iter()
                .map(|&(x, y)| {
                    let (x, y) = (usize::from(x), usize::from(y));
                    (y >= landscape::canvas::EXTEND && x >= 320)
                        .then(|| (y - landscape::canvas::EXTEND + 25) * 320 + x - 320)
                })
                .collect();
            let Some(page) = page else { continue };
            let shown = frames.iter().all(|&k| {
                page.iter()
                    .all(|&i| masks[2 * (k * anim::PIXELS + i) + 1] == 1)
                    && page.iter().any(|&i| vis[k * anim::PIXELS + i] >= at_least)
            });
            if !shown {
                continue;
            }
            let at = |dx: f32, dy: f32| {
                let (x, y) = ((sx + dx).floor() as usize, (sy + dy).floor() as usize);
                lum[y * w as usize + x]
            };
            let centre = [
                (0.0, 0.0),
                (-0.5, -0.5),
                (0.5, -0.5),
                (-0.5, 0.5),
                (0.5, 0.5),
            ]
            .iter()
            .map(|&(dx, dy)| at(dx, dy))
            .fold(f32::MIN, f32::max);
            let around = (at(4.0, 0.0) + at(-4.0, 0.0) + at(0.0, 4.0) + at(0.0, -4.0)) / 4.0;
            sharp.push(centre - around);
        }
    }
    sharp.sort_by(f32::total_cmp);
    let n = sharp.len();
    eprintln!("{n} covered stars; sharpness {sharp:?}");
    assert!(n >= 20, "{n} stars measured");
    let median = sharp[n / 2];
    let points = sharp.iter().filter(|&&s| s > 0.004).count();
    assert!(median > 0.008, "median sharpness {median}");
    assert!(
        points * 10 >= n * 8,
        "{points} of {n} stars are sharp points"
    );
}
