//! JPLOGO smooth's ambient backdrop (spec §4.5, ruling JL-M2): the jelly's
//! picture very heavily blurred, which the shader stretches through the
//! jelly's current mapping to cover the whole output, darkened and slightly
//! desaturated, behind the jelly's silhouette.
//!
//! Smooth JPLOGO's palette is constant (the strip's own, no fade), so the
//! blurred picture is constant too and is built once here, on the CPU: the
//! strip's colours in linear light, box-reduced to mip level
//! [`BACKDROP_LEVEL`], then a separable Gaussian of [`BACKDROP_SIGMA`]
//! level-0 texels (clamp-to-edge), stored sRGB-encoded as `Rgba8Unorm`.
//! What makes it track the jelly (its rows, bulge and entry) is the mapping
//! in `logos.wgsl` (`backdrop`), per pixel.

use srr_gpu::srgb;

use crate::picture::Picture;

/// The mip level the blur runs at: 2× box reduction per level.
pub const BACKDROP_LEVEL: u32 = 1;
/// The Gaussian's standard deviation in level-0 strip texels (the strip is
/// 185 × 400): about 9% of its width.
pub const BACKDROP_SIGMA: f64 = 16.0;

/// The blurred picture: `width × height` RGBA8 texels, sRGB-encoded. Texel
/// `(i, j)` covers strip texels `[i·2^L, (i+1)·2^L)` × `[j·2^L, (j+1)·2^L)`.
pub struct Backdrop {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// The strip's colour at an index, linear (the shader's `colour` with the
/// fade held).
fn linear(p: &Picture, index: u8) -> [f64; 3] {
    p.palette[usize::from(index)].map(|v| f64::from(srgb::decode(f32::from(v) / 63.0)))
}

/// Builds the backdrop of `strip` (JPLOGO's 185×400 strip).
pub fn build(strip: &Picture) -> Backdrop {
    let step = 1usize << BACKDROP_LEVEL;
    let (w, h) = (strip.width.div_ceil(step), strip.height.div_ceil(step));
    // The box reduction, clamping at the strip's right and bottom edges.
    let mut img = vec![[0.0f64; 3]; w * h];
    for j in 0..h {
        for i in 0..w {
            let mut sum = [0.0; 3];
            for dy in 0..step {
                for dx in 0..step {
                    let x = (i * step + dx).min(strip.width - 1);
                    let y = (j * step + dy).min(strip.height - 1);
                    let c = linear(strip, strip.pixels[y * strip.width + x]);
                    (0..3).for_each(|k| sum[k] += c[k]);
                }
            }
            img[j * w + i] = sum.map(|v| v / (step * step) as f64);
        }
    }
    let sigma = BACKDROP_SIGMA / step as f64;
    let radius = (3.0 * sigma).ceil() as isize;
    let kernel: Vec<f64> = (-radius..=radius)
        .map(|d| (-(d * d) as f64 / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f64 = kernel.iter().sum();
    let kernel: Vec<f64> = kernel.iter().map(|k| k / total).collect();
    let blur = |src: &[[f64; 3]], horizontal: bool| -> Vec<[f64; 3]> {
        let mut out = vec![[0.0; 3]; w * h];
        for j in 0..h {
            for i in 0..w {
                let mut sum = [0.0; 3];
                for (n, k) in kernel.iter().enumerate() {
                    let d = n as isize - radius;
                    let (x, y) = if horizontal {
                        ((i as isize + d).clamp(0, w as isize - 1) as usize, j)
                    } else {
                        (i, (j as isize + d).clamp(0, h as isize - 1) as usize)
                    };
                    let c = src[y * w + x];
                    (0..3).for_each(|ch| sum[ch] += k * c[ch]);
                }
                out[j * w + i] = sum;
            }
        }
        out
    };
    let img = blur(&blur(&img, true), false);
    let rgba = img
        .iter()
        .flat_map(|c| {
            let e = c.map(|v| (255.0 * srgb::encode(v as f32)).round().clamp(0.0, 255.0) as u8);
            [e[0], e[1], e[2], 255]
        })
        .collect();
    Backdrop {
        width: w,
        height: h,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture;

    #[test]
    fn the_backdrop_is_a_smooth_bright_field() {
        let strip = picture::jplogo_strip().unwrap();
        let b = build(&strip);
        assert_eq!((b.width, b.height), (93, 200));
        let at = |i: usize, j: usize, c: usize| i32::from(b.rgba[(j * b.width + i) * 4 + c]);
        // No dark hole anywhere: the painting's grey sky and white horse.
        let min = (0..b.width * b.height * 4)
            .filter(|n| n % 4 != 3)
            .map(|n| b.rgba[n])
            .min()
            .unwrap();
        assert!(min > 40, "darkest texel {min}");
        // Heavily blurred, no hard edge: neighbouring texels differ by at
        // most about what a Gaussian (σ 8 level-1 texels) of a black-to-white
        // edge allows, 13/255; at the 0.2 gain that is ≤ 3.2/255.
        for j in 0..b.height {
            for i in 1..b.width {
                for c in 0..3 {
                    let d = (at(i, j, c) - at(i - 1, j, c)).abs();
                    assert!(d <= 16, "({i}, {j}) channel {c}: step {d}");
                }
            }
        }
        for j in 1..b.height {
            for i in 0..b.width {
                for c in 0..3 {
                    let d = (at(i, j, c) - at(i, j - 1, c)).abs();
                    assert!(d <= 16, "({i}, {j}) channel {c}: step {d}");
                }
            }
        }
    }
}
