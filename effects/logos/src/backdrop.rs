//! JPLOGO smooth's ambient backdrop (spec §4.5, ruling JL-M2): the jelly's
//! picture very heavily blurred, which the shader stretches through the
//! jelly's current mapping to cover the whole output, darkened and slightly
//! desaturated, behind the jelly's silhouette.
//!
//! Smooth JPLOGO's palette is constant (the strip's own, no fade), so the
//! blurred picture is constant too and is built once, on the CPU, by
//! `srr_picture::stage::build` (which this module's builder became in review
//! round 3, when the troll took the same stage): the strip's colours in
//! linear light, box-reduced to mip level [`BACKDROP_LEVEL`], then a
//! separable Gaussian of [`BACKDROP_SIGMA`] level-0 texels (clamp-to-edge),
//! stored sRGB-encoded as `Rgba8Unorm`. What makes it track the jelly (its
//! rows, bulge and entry) is the mapping in `logos.wgsl` (`backdrop`), per
//! pixel.

use srr_gpu::srgb;
use srr_picture::stage;

use crate::picture::Picture;

/// The mip level the blur runs at: 2× box reduction per level.
pub const BACKDROP_LEVEL: u32 = stage::LEVEL;
/// The Gaussian's standard deviation in level-0 strip texels (the strip is
/// 185 × 400): about 9% of its width.
pub const BACKDROP_SIGMA: f64 = stage::SIGMA;

/// The blurred picture: `width × height` RGBA8 texels, sRGB-encoded. Texel
/// `(i, j)` covers strip texels `[i·2^L, (i+1)·2^L)` × `[j·2^L, (j+1)·2^L)`.
pub type Backdrop = stage::Stage;

/// The strip's colour at an index, linear (the shader's `colour` with the
/// fade held).
fn linear(p: &Picture, index: u8) -> [f64; 3] {
    p.palette[usize::from(index)].map(|v| f64::from(srgb::decode(f32::from(v) / 63.0)))
}

/// Builds the backdrop of `strip` (JPLOGO's 185×400 strip).
pub fn build(strip: &Picture) -> Backdrop {
    stage::build(strip.width, strip.height, |x, y| {
        linear(strip, strip.pixels[y * strip.width + x])
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture;
    use sha2::{Digest, Sha256};

    /// The shared builder is this module's own, moved: the backdrop's bytes
    /// are what they were before review round 3.
    #[test]
    fn the_backdrop_is_what_it_was() {
        let b = build(&picture::jplogo_strip().unwrap());
        let hash: String = Sha256::digest(&b.rgba)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            hash,
            "8db8dd92dd238e2f68c65f0a1c3d6120dff711a96ca32e8ceb78b6e27a43610a"
        );
        assert_eq!((BACKDROP_LEVEL, BACKDROP_SIGMA), (1, 16.0));
    }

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
