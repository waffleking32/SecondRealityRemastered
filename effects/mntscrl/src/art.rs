//! The 1× sources of MNTSCRL's replacement art (review round 4), which
//! `picture-review` writes and `scripts/art/make.sh` upscales into
//! `assets/art/hillback-leaves.png` and `assets/art/hillback-sky.png`.
//!
//! HILLBACK splits in two layers, so the shader can fade each as the palette
//! does ([`crate::smooth::group_fade`]):
//!
//! - **the leaves**: RGBA, every leaf pixel (index ≥ 32) in its own colour,
//!   alpha 255, except the fringe ([`crate::smooth::fringe`], the artist's
//!   blue blends of a leaf's edge into the sky), which is transparent: the
//!   owner's choice, so the blue fringes are gone by construction;
//! - **the sky**: RGB, every sky pixel (index < 32) in its own colour, and
//!   under the leaves (fringe included) each channel filled from the
//!   surrounding sky ([`crate::smooth::fill_over_leaves`]), so the sky has a
//!   value wherever a leaf's edge lets it show.
//!
//! Colours are the palette's 6-bit values to 8 bits, `round(c · 255 / 63)`,
//! as `picture-review`'s `src/` pictures.

use crate::data::{Data, HEIGHT, WIDTH};
use crate::smooth::{self, LEAF_INDEX};

/// A 6-bit value to 8 bits.
pub fn to8(c: f32) -> u8 {
    (c / 63.0 * 255.0).round().clamp(0.0, 255.0) as u8
}

/// The leaves layer, 320×200 RGBA, row-major.
pub fn leaves(data: &Data) -> Vec<[u8; 4]> {
    let fringe = smooth::fringe(data);
    data.bg
        .iter()
        .zip(fringe)
        .map(|(&e, f)| {
            if e < LEAF_INDEX || f {
                [0; 4]
            } else {
                let [r, g, b] = data.pal[usize::from(e)].map(|c| to8(f32::from(c)));
                [r, g, b, 255]
            }
        })
        .collect()
}

/// The sky layer, 320×200 RGB, row-major.
pub fn sky(data: &Data) -> Vec<[u8; 3]> {
    let channel = |ch: usize| {
        smooth::fill_over_leaves(data, |p| f32::from(data.pal[usize::from(data.bg[p])][ch]))
    };
    let (r, g, b) = (channel(0), channel(1), channel(2));
    (0..WIDTH * HEIGHT)
        .map(|p| [to8(r[p]), to8(g[p]), to8(b[p])])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn data() -> &'static Data {
        static DATA: OnceLock<Data> = OnceLock::new();
        DATA.get_or_init(|| Data::new().unwrap())
    }

    #[test]
    fn the_layers_split_the_picture() {
        let data = data();
        let (leaves, sky) = (leaves(data), sky(data));
        let fringe = smooth::fringe(data);
        let (mut opaque, mut clear) = (0, 0);
        for (p, &e) in data.bg.iter().enumerate() {
            let own = data.pal[usize::from(e)].map(|c| to8(f32::from(c)));
            if e < LEAF_INDEX {
                assert_eq!(sky[p], own, "sky pixel {p}");
                assert_eq!(leaves[p][3], 0, "sky pixel {p}");
            } else if fringe[p] {
                assert_eq!(leaves[p][3], 0, "fringe pixel {p}");
                clear += 1;
            } else {
                assert_eq!(leaves[p], [own[0], own[1], own[2], 255], "leaf pixel {p}");
                opaque += 1;
            }
        }
        assert_eq!(clear, 975);
        assert!(opaque > 20_000, "{opaque}");
    }

    #[test]
    fn the_sky_under_the_leaves_is_sky_coloured() {
        let data = data();
        let sky = sky(data);
        let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
        for (p, &e) in data.bg.iter().enumerate() {
            if e < LEAF_INDEX {
                for ch in 0..3 {
                    lo[ch] = lo[ch].min(sky[p][ch]);
                    hi[ch] = hi[ch].max(sky[p][ch]);
                }
            }
        }
        for (p, &e) in data.bg.iter().enumerate() {
            if e >= LEAF_INDEX {
                for ch in 0..3 {
                    assert!(
                        (lo[ch]..=hi[ch]).contains(&sky[p][ch]),
                        "pixel {p} ch {ch}: {:?} outside the sky's {lo:?}..{hi:?}",
                        sky[p]
                    );
                }
            }
        }
    }

    /// A 4x art layer's 4×4 block means: linear premultiplied rgb and alpha.
    fn reduced(name: &str, alpha: bool) -> Vec<[f32; 4]> {
        let png = srr_picture::art::lookup(name).unwrap_or_else(|| panic!("{name}.png"));
        let img =
            srr_picture::validate_art(png, (WIDTH as u32, HEIGHT as u32), alpha, &[4]).unwrap();
        (0..WIDTH * HEIGHT)
            .map(|p| {
                let (x, y) = (p % WIDTH, p / WIDTH);
                let mut sum = [0.0f32; 4];
                for dy in 0..4 {
                    for dx in 0..4 {
                        let t = img.texels[(y * 4 + dy) * WIDTH * 4 + x * 4 + dx];
                        for c in 0..4 {
                            sum[c] += t[c] / 16.0;
                        }
                    }
                }
                sum
            })
            .collect()
    }

    /// The learned-art round (`scripts/art/sky_top.py`): the shipped sky's
    /// flat top is palette entry 1 exactly, as the night sky smooth continues
    /// above the picture in portrait (ruling MS-P1) is, so the join shows no
    /// seam. The source's rows 0-9 are all entry 1; the art's rows 0-35
    /// (texel rows 0-8, more than 1.25 texels from row 10's first cloud) are
    /// (8, 8, 28) in every column. The model alone left about (8, 8, 26).
    #[test]
    fn the_bundled_sky_top_rows_are_entry_1() {
        let data = data();
        let entry = data.pal[1].map(|c| to8(f32::from(c)));
        assert_eq!(entry, [8, 8, 28]);
        let sky = sky(data);
        assert!(sky[..10 * WIDTH].iter().all(|&p| p == entry));
        let png = srr_picture::art::lookup("hillback-sky").expect("hillback-sky.png");
        let img = srr_picture::validate_art(png, (WIDTH as u32, HEIGHT as u32), false, &[4])
            .expect("4x sky");
        for y in 0..36 {
            for x in 0..WIDTH * 4 {
                let t = img.texels[y * WIDTH * 4 + x];
                let px: [u8; 3] =
                    std::array::from_fn(|c| (srr_gpu::srgb::encode(t[c]) * 255.0).round() as u8);
                assert_eq!(px, entry, "art pixel ({x}, {y})");
            }
        }
    }

    /// The bundled layers (review round 4) are the picture once reduced to
    /// 1x: the leaves' coverage is the leaf mask but the fringe (all but 3 %
    /// of pixels within 0.25, measured 1.4 %; xBRZ rounds corners and lone
    /// pixels), and the
    /// sky, de-dithered, keeps the sky's colour on average (mean within 0.02
    /// of full scale over the sky pixels; it is smoothed, so single pixels
    /// move more). Measured 0.0123 for the learned sky of 2026-11-28
    /// (Real-ESRGAN animevideov3, which flattens the dither more than round
    /// 4's file did: 0.008 with 35 % of the dither's detail added back); the
    /// bound is unchanged.
    #[test]
    fn the_bundled_layers_reduced_to_one_x_are_the_picture() {
        let data = data();
        let (leaves, sky) = (leaves(data), sky(data));
        let (al, sk) = (
            reduced("hillback-leaves", true),
            reduced("hillback-sky", false),
        );
        let n = WIDTH * HEIGHT;
        let off = (0..n)
            .filter(|&p| (al[p][3] - f32::from(leaves[p][3]) / 255.0).abs() > 0.25)
            .count();
        let (mut sum, mut count) = (0.0f64, 0usize);
        for p in (0..n).filter(|&p| data.bg[p] < LEAF_INDEX) {
            for c in 0..3 {
                let want = f32::from(sky[p][c]) / 255.0;
                sum += f64::from((srr_gpu::srgb::encode(sk[p][c]) - want).abs());
            }
            count += 3;
        }
        let mean = sum / count as f64;
        eprintln!("leaves: {off} of {n} pixels' coverage off by > 0.25; sky mean {mean:.4}");
        assert!(off * 100 <= n * 3, "{off}");
        assert!(mean <= 0.02, "{mean}");
    }
}
