//! CRED smooth's ambient backdrop (ruling CR-M1, after JPLOGO's JL-M2 in
//! `effects/logos/src/backdrop.rs`): each screen's picture very heavily blurred, which the
//! composite stretches to cover the whole output, darkened and slightly desaturated, behind
//! the picture and the caption. It fades with the share of the picture that is on screen, so
//! the iris's black ticks stay black.
//!
//! - **The background** ([`background`], ruling CR-M1a): many pictures are renders
//!   letterboxed or cut out on black. Their pure-black pixels connected to the picture's edge
//!   are the screen's own black background in the original (indistinguishable from it), so
//!   smooth shows the backdrop there, the BL3 rule. Pure black inside the artwork stays.
//! - **The blur**: LOGOS's method, ported rather than shared (its builder is tied to JPLOGO's
//!   strip): the picture's colours (index + 16 through the screen's repaired palette) in linear
//!   light, a separable Gaussian of [`SIGMA_UNITS`] units with clamp-to-edge, weighted by the
//!   artwork (not the background) so the margins take the artwork's own colours, stored
//!   sRGB-encoded as `Rgba8Unorm`. A CRED picture is only 160 × 100, so no box reduction comes
//!   first, and the Gaussian is anisotropic in texels (a row is 1.2 units) so it is round in
//!   units.
//! - **The gain** ([`gain`]): JL-M2's 20% of display brightness, raised for a dark picture
//!   (screens 0 and 12 are night scenes) so its backdrop's mean reaches [`TARGET_MEAN`], up to
//!   [`MAX_GAIN`].

use srr_gpu::srgb;
use srr_picture::ArtImage;

use crate::cred::{PICTURE_COLOUR_OFFSET, PICTURE_HEIGHT, PICTURE_WIDTH, ROW_UNITS, Screen};

/// The Gaussian's standard deviation in units: about 9% of the picture's width, as JL-M2's
/// 16 of the strip's 185 texels.
pub const SIGMA_UNITS: f64 = 14.0;
/// The display gain and the share of chroma kept (`logos.wgsl`'s `BACKDROP_GAIN`,
/// `BACKDROP_SATURATION`).
pub const GAIN: f32 = 0.2;
pub const SATURATION: f32 = 0.7;
/// The mean display luma a dark picture's backdrop is raised to, and the largest gain.
pub const TARGET_MEAN: f32 = 0.06;
pub const MAX_GAIN: f32 = 0.5;
/// The Gaussians' reach, in σ: wide enough that the cut-off (e^−12.5) is far below the fill's
/// weight, so the weighted blur has no step where the kernel's edge crosses the artwork.
const KERNEL_SIGMAS: f64 = 5.0;
/// The fill blur's width, in local σ, and its weight against the local blur.
const FILL_SCALE: f64 = 4.0;
const FILL_WEIGHT: f64 = 1e-3;

/// Whether a picture texel is black (the repaired palette's (0, 0, 0)).
fn black(screen: &Screen, i: usize) -> bool {
    screen.palette[usize::from(screen.picture[i].wrapping_add(PICTURE_COLOUR_OFFSET))] == [0; 3]
}

/// The picture's background: its pure-black texels 4-connected to its edge (160 × 100,
/// row-major).
pub fn background(screen: &Screen) -> Vec<bool> {
    let (w, h) = (PICTURE_WIDTH, PICTURE_HEIGHT);
    let mut out = vec![false; w * h];
    let mut stack: Vec<usize> = (0..w * h)
        .filter(|&i| {
            let (x, y) = (i % w, i / w);
            (x == 0 || x == w - 1 || y == 0 || y == h - 1) && black(screen, i)
        })
        .collect();
    while let Some(i) = stack.pop() {
        if out[i] {
            continue;
        }
        out[i] = true;
        let (x, y) = (i % w, i / w);
        let neighbours = [
            (x > 0).then(|| i - 1),
            (x + 1 < w).then(|| i + 1),
            (y > 0).then(|| i - w),
            (y + 1 < h).then(|| i + w),
        ];
        stack.extend(
            neighbours
                .into_iter()
                .flatten()
                .filter(|&j| !out[j] && black(screen, j)),
        );
    }
    out
}

/// One screen's blurred picture: 160 × 100 RGBA8 texels, sRGB-encoded, the artwork's colours
/// carried over its [`background`].
pub fn build(screen: &Screen) -> Vec<u8> {
    let background = background(screen);
    // Linear colour premultiplied by the artwork's weight, the weight in the fourth lane.
    let img: Vec<[f64; 4]> = screen
        .picture
        .iter()
        .zip(&background)
        .map(|(&p, &bg)| {
            if bg {
                return [0.0; 4];
            }
            let entry = screen.palette[usize::from(p.wrapping_add(PICTURE_COLOUR_OFFSET))];
            let c = entry.map(|v| f64::from(srgb::decode(f32::from(v) / 63.0)));
            [c[0], c[1], c[2], 1.0]
        })
        .collect();
    blur_weighted(&img)
}

/// The blurred picture of a screen with replacement art (review round 4, `cred-stills`): the
/// art boxed down to 160 × 100 in linear light, its alpha the artwork's weight (so a cut-out's
/// transparent margin is the background), so the backdrop follows the art's composition.
pub fn build_from_art(art: &ArtImage) -> Vec<u8> {
    blur_weighted(&art_weights(art))
}

/// `art` boxed down to the picture's 160 × 100 texels: each the mean of its `k × k` premultiplied
/// linear texels, alpha in the fourth lane.
pub fn art_weights(art: &ArtImage) -> Vec<[f64; 4]> {
    let (w, h) = (PICTURE_WIDTH, PICTURE_HEIGHT);
    assert_eq!(art.picture(), (w as u32, h as u32), "a CRED picture's art");
    let k = art.scale as usize;
    let aw = art.width as usize;
    let mut out = vec![[0.0f64; 4]; w * h];
    for (i, t) in art.texels.iter().enumerate() {
        let (x, y) = (i % aw / k, i / aw / k);
        let o = &mut out[y * w + x];
        (0..4).for_each(|c| o[c] += f64::from(t[c]));
    }
    let n = (k * k) as f64;
    out.iter_mut()
        .for_each(|o| o.iter_mut().for_each(|v| *v /= n));
    out
}

/// The weighted blur of `img` (160 × 100, linear colour premultiplied by the artwork's weight,
/// the weight in the fourth lane), normalised by the blurred weight and sRGB-encoded as RGBA8.
fn blur_weighted(img: &[[f64; 4]]) -> Vec<u8> {
    let (w, h) = (PICTURE_WIDTH, PICTURE_HEIGHT);
    assert_eq!(img.len(), w * h);
    // A normalised Gaussian over an axis of `len` texels. Taps |d| ≥ len − 1 always clamp to
    // an edge texel, so their mass is folded into the ±(len − 1) taps: the same blur, shorter.
    let kernel = |sigma: f64, len: usize| -> Vec<f64> {
        let reach = (KERNEL_SIGMAS * sigma).ceil() as isize;
        let radius = reach.min(len as isize - 1);
        let mut k = vec![0.0; (2 * radius + 1) as usize];
        for d in -reach..=reach {
            let at = d.clamp(-radius, radius) + radius;
            k[at as usize] += (-(d * d) as f64 / (2.0 * sigma * sigma)).exp();
        }
        let total: f64 = k.iter().sum();
        k.iter().map(|v| v / total).collect()
    };
    let blur = |src: &[[f64; 4]], kernel: &[f64], horizontal: bool| -> Vec<[f64; 4]> {
        let radius = (kernel.len() / 2) as isize;
        let mut out = vec![[0.0; 4]; w * h];
        for j in 0..h {
            for i in 0..w {
                let mut sum = [0.0; 4];
                for (n, k) in kernel.iter().enumerate() {
                    let d = n as isize - radius;
                    let (x, y) = if horizontal {
                        ((i as isize + d).clamp(0, w as isize - 1) as usize, j)
                    } else {
                        (i, (j as isize + d).clamp(0, h as isize - 1) as usize)
                    };
                    let c = src[y * w + x];
                    (0..4).for_each(|ch| sum[ch] += k * c[ch]);
                }
                out[j * w + i] = sum;
            }
        }
        out
    };
    let gaussian = |sigma: f64| {
        let across = blur(img, &kernel(sigma, w), true);
        blur(&across, &kernel(sigma / ROW_UNITS, h), false)
    };
    // Far from any artwork the local blur has (next to) no weight: a blur
    // [`FILL_SCALE`] times as wide, which reaches every texel, fills in there, with a weight
    // too small to show where the local blur has any.
    let local = gaussian(SIGMA_UNITS);
    let wide = gaussian(SIGMA_UNITS * FILL_SCALE);
    local
        .iter()
        .zip(&wide)
        .flat_map(|(l, f)| {
            let c: [f64; 4] = std::array::from_fn(|ch| l[ch] + FILL_WEIGHT * f[ch]);
            let weight = c[3];
            let e = [c[0], c[1], c[2]].map(|v| {
                let v = if weight > 1e-9 { v / weight } else { 0.0 };
                (255.0 * srgb::encode(v as f32)).round().clamp(0.0, 255.0) as u8
            });
            [e[0], e[1], e[2], 255]
        })
        .collect()
}

/// The screen's backdrop gain for its built backdrop `rgba`: [`GAIN`], or more for a dark
/// picture, so the mean display luma (desaturation keeps it) reaches [`TARGET_MEAN`], at most
/// [`MAX_GAIN`].
pub fn gain(rgba: &[u8]) -> f32 {
    let texels = rgba.len() / 4;
    let mean = rgba
        .chunks(4)
        .map(|p| 0.2126 * f32::from(p[0]) + 0.7152 * f32::from(p[1]) + 0.0722 * f32::from(p[2]))
        .sum::<f32>()
        / (255.0 * texels.max(1) as f32);
    if mean <= 0.0 {
        return GAIN;
    }
    (TARGET_MEAN / mean).clamp(GAIN, MAX_GAIN)
}

/// The share of the picture's width on an output whose units span `[left, right)`, with the
/// picture's left edge at `picture_left`: 0 off screen, 1 wholly on.
pub fn share(picture_left: f64, left: f64, right: f64) -> f64 {
    let width = PICTURE_WIDTH as f64;
    let on = (picture_left + width).min(right) - picture_left.max(left);
    (on / width).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cred::Credits;

    /// Art that is the picture itself, enlarged with an opaque artwork and a transparent
    /// background, builds the picture's own backdrop (up to the 6-bit to 8-bit colour step).
    #[test]
    fn art_of_the_picture_builds_its_backdrop() {
        let credits = Credits::new().unwrap();
        for k in [0usize, 4, 13] {
            let screen = &credits.screens[k];
            let bg = background(screen);
            let rgba: Vec<[u8; 4]> = screen
                .picture
                .iter()
                .zip(&bg)
                .map(|(&p, &b)| {
                    let e = screen.palette[usize::from(p.wrapping_add(PICTURE_COLOUR_OFFSET))];
                    let c = e.map(|v| (f32::from(v) * 255.0 / 63.0).round() as u8);
                    [c[0], c[1], c[2], if b { 0 } else { 255 }]
                })
                .collect();
            let png = srr_picture::art::nearest_png(160, 100, &rgba, 3);
            let art = srr_picture::validate_art(&png, (160, 100), true, &[3]).unwrap();
            let from_art = build_from_art(&art);
            let from_index = build(screen);
            let worst = from_art
                .iter()
                .zip(&from_index)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
                .unwrap();
            assert!(worst <= 2, "screen {k}: {worst}");
        }
    }

    #[test]
    fn the_backdrops_are_smooth_fields() {
        let credits = Credits::new().unwrap();
        let mut worst = 0.0f32;
        for (k, screen) in credits.screens.iter().enumerate() {
            let b = build(screen);
            assert_eq!(b.len(), PICTURE_WIDTH * PICTURE_HEIGHT * 4);
            let at = |i: usize, j: usize, c: usize| {
                srgb::decode(f32::from(b[(j * PICTURE_WIDTH + i) * 4 + c]) / 255.0)
            };
            // No hard edge: in linear light a 0-to-1 step through the Gaussian rises at most
            // 1/(σ√(2π)) a texel, 0.029 across (σ 14) and 0.034 down (σ 11.7 rows); the
            // weighting by the artwork and the 8-bit store add a little.
            for j in 0..PICTURE_HEIGHT {
                for i in 0..PICTURE_WIDTH {
                    for c in 0..3 {
                        if i > 0 {
                            worst = worst.max((at(i, j, c) - at(i - 1, j, c)).abs());
                        }
                        if j > 0 {
                            worst = worst.max((at(i, j, c) - at(i, j - 1, c)).abs());
                        }
                    }
                }
            }
            assert!(
                worst <= 0.045,
                "screen {k}: a step of {worst} in linear light"
            );
            // Some light everywhere: the artwork's colours reach every texel.
            assert!(
                b.chunks(4).all(|p| p[..3].iter().any(|&v| v > 0)),
                "screen {k} has a black texel"
            );
        }
    }

    #[test]
    fn the_background_is_the_edge_connected_black() {
        let credits = Credits::new().unwrap();
        let shares: Vec<usize> = credits
            .screens
            .iter()
            .map(|s| background(s).iter().filter(|&&b| b).count())
            .collect();
        // Screen 3 (the title picture) has no black; screens 0-2 have their 12-13 letterbox
        // rows top and bottom (and more where the sky is black at the edge).
        assert_eq!(shares[3], 0);
        for (k, &share) in shares.iter().enumerate().take(3) {
            assert!(share >= 24 * PICTURE_WIDTH, "screen {k}: {share}");
        }
        for screen in &credits.screens {
            let bg = background(screen);
            for (i, &b) in bg.iter().enumerate() {
                if b {
                    assert!(black(screen, i));
                }
            }
        }
    }

    #[test]
    fn dark_pictures_get_more_gain() {
        let credits = Credits::new().unwrap();
        let gains: Vec<f32> = credits.screens.iter().map(|s| gain(&build(s))).collect();
        assert_eq!(gains[3], GAIN, "the bright title picture keeps JL-M2's 0.2");
        assert_eq!(gains[0], MAX_GAIN, "the night scene is raised to the cap");
        assert!(gains.iter().all(|g| (GAIN..=MAX_GAIN).contains(g)));
    }

    #[test]
    fn the_share_is_the_visible_width() {
        assert_eq!(share(80.0, 0.0, 320.0), 1.0);
        assert_eq!(share(320.0, 0.0, 320.0), 0.0);
        assert_eq!(share(240.0, 0.0, 320.0), 0.5);
        assert_eq!(share(-160.0, 0.0, 320.0), 0.0);
        assert_eq!(share(-40.0, 0.0, 320.0), 0.75);
    }
}
