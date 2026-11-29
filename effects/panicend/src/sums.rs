//! Smooth's per-column prefix sums and the glow's mean colour (spec §4.3).
//!
//! PANICEND's own: the port has no counterpart (classic's squeeze is
//! `copyline`'s row picking, `replay.rs`).

use srr_gpu::srgb;
use srr_picture::ArtImage;
use techno::troll::{HEIGHT, Picture, WIDTH};

use crate::timeline::PAINTED;

/// The painted columns' count, 233: the prefix-sum texture's width.
pub const COLUMNS: usize = PAINTED.1 + 1 - PAINTED.0;
/// Row boundaries 0..=400: the texture's height.
pub const BOUNDARIES: usize = HEIGHT + 1;

/// `COLUMNS × BOUNDARIES` entries, row-major (boundary j, painted column
/// x − 44): the running sums over rows `0..j` of the non-zero texels'
/// 6-bit RGB, and their count, `(S.r, S.g, S.b, N)`.
pub fn prefix_sums(picture: &Picture) -> Vec<[f32; 4]> {
    let mut sums = vec![[0.0f32; 4]; COLUMNS * BOUNDARIES];
    for y in 0..HEIGHT {
        for c in 0..COLUMNS {
            let mut s = sums[y * COLUMNS + c];
            let index = picture.pixels[y * WIDTH + PAINTED.0 + c];
            if index != 0 {
                let rgb = picture.palette[usize::from(index)];
                for k in 0..3 {
                    s[k] += f32::from(rgb[k]);
                }
                s[3] += 1.0;
            }
            sums[(y + 1) * COLUMNS + c] = s;
        }
    }
    sums
}

/// The glow's colour: the plain average of `palette[index]` (6-bit) over
/// every texel of columns 44–276 and rows 0–399, index-0 texels counted as
/// (0, 0, 0).
pub fn mean_colour(picture: &Picture) -> [f32; 3] {
    let mut total = [0u64; 3];
    for y in 0..HEIGHT {
        for x in PAINTED.0..=PAINTED.1 {
            let index = picture.pixels[y * WIDTH + x];
            if index != 0 {
                let rgb = picture.palette[usize::from(index)];
                for k in 0..3 {
                    total[k] += u64::from(rgb[k]);
                }
            }
        }
    }
    let n = (COLUMNS * HEIGHT) as f64;
    total.map(|s| (s as f64 / n) as f32)
}

/// The squeeze's sums when the troll is replacement art: the same running
/// sums over the art's own texels, so the squeezed picture is the art, not
/// the original pixels. `k` texels a picture pixel: `COLUMNS·k` columns (the
/// art's texels of the painted columns 44–276), `HEIGHT·k + 1` boundaries,
/// each texel's 6-bit display value (`63·encode(linear)`) and a count of 1.
pub struct ArtSums {
    /// The art's texels per picture pixel.
    pub scale: usize,
    /// `columns() × boundaries()` entries, row-major, as [`prefix_sums`].
    pub sums: Vec<[f32; 4]>,
    /// The glow's colour from the art, as [`mean_colour`]: the average 6-bit
    /// display value over the painted columns' texels.
    pub mean: [f32; 3],
}

impl ArtSums {
    /// The sums of `art`, a whole multiple of the 320×400 troll.
    pub fn new(art: &ArtImage) -> ArtSums {
        let k = art.scale as usize;
        assert_eq!(
            art.picture(),
            (WIDTH as u32, HEIGHT as u32),
            "the troll's art"
        );
        let (columns, rows, width) = (COLUMNS * k, HEIGHT * k, art.width as usize);
        let mut sums = vec![[0.0f32; 4]; columns * (rows + 1)];
        let mut total = [0f64; 3];
        // Running sums in f64, stored as f32.
        let mut run = vec![[0f64; 4]; columns];
        for y in 0..rows {
            for (c, s) in run.iter_mut().enumerate() {
                let t = art.texels[y * width + PAINTED.0 * k + c];
                for ch in 0..3 {
                    let v = 63.0 * f64::from(srgb::encode(t[ch].clamp(0.0, 1.0)));
                    s[ch] += v;
                    total[ch] += v;
                }
                s[3] += 1.0;
                sums[(y + 1) * columns + c] = s.map(|v| v as f32);
            }
        }
        let n = (columns * rows) as f64;
        ArtSums {
            scale: k,
            sums,
            mean: total.map(|t| (t / n) as f32),
        }
    }

    /// The sums texture's width.
    pub fn columns(&self) -> usize {
        COLUMNS * self.scale
    }

    /// The sums texture's height.
    pub fn boundaries(&self) -> usize {
        HEIGHT * self.scale + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use techno::troll::decode;

    #[test]
    fn the_prefix_sums_are_sums() {
        let p = decode().unwrap();
        let sums = prefix_sums(&p);
        assert_eq!(sums.len(), 233 * 401);
        for x in [44usize, 160, 276] {
            for j in [0usize, 137, 400] {
                let mut want = [0u32; 4];
                for y in 0..j {
                    let index = p.pixels[y * WIDTH + x];
                    if index != 0 {
                        let rgb = p.palette[usize::from(index)];
                        for k in 0..3 {
                            want[k] += u32::from(rgb[k]);
                        }
                        want[3] += 1;
                    }
                }
                let got = sums[j * COLUMNS + (x - PAINTED.0)];
                assert_eq!(got, want.map(|v| v as f32), "column {x}, boundary {j}");
            }
        }
        let n = (0..HEIGHT)
            .filter(|&y| p.pixels[y * WIDTH + 44] != 0)
            .count();
        assert!(n > 0);
        assert_eq!(sums[400 * COLUMNS][3], n as f32, "N at (44, 400)");
    }

    /// Art that is the troll itself (2x, nearest) has the picture's sums at
    /// every second boundary of every second column, doubled, and the
    /// picture's mean colour.
    #[test]
    fn the_arts_sums_are_the_pictures_for_the_picture_itself() {
        let p = decode().unwrap();
        let png = srr_picture::art::nearest_png(320, 400, &techno::troll::painted_rgba(&p), 2);
        let art = srr_picture::validate_art(&png, (320, 400), false, &[2]).unwrap();
        let a = ArtSums::new(&art);
        assert_eq!((a.columns(), a.boundaries()), (466, 801));
        assert_eq!(a.sums.len(), 466 * 801);
        let want = prefix_sums(&p);
        for x in [0usize, 116, 232] {
            for j in [0usize, 137, 400] {
                let ours = a.sums[2 * j * 466 + 2 * x];
                let theirs = want[j * COLUMNS + x];
                for c in 0..3 {
                    // 6-bit to 8-bit rounding: at most 0.125 a texel.
                    let tol = 0.125 * 2.0 * theirs[3] + 1e-2;
                    assert!(
                        (ours[c] - 2.0 * theirs[c]).abs() <= tol,
                        "column {x}, boundary {j}, channel {c}: {} vs {}",
                        ours[c],
                        2.0 * theirs[c]
                    );
                }
                assert_eq!(ours[3], 2.0 * theirs[3]);
            }
        }
        let m = mean_colour(&p);
        for c in 0..3 {
            assert!((a.mean[c] - m[c]).abs() < 0.13, "{:?} vs {m:?}", a.mean);
        }
    }

    #[test]
    fn the_mean_colour_is_the_average_of_every_painted_texel() {
        let p = decode().unwrap();
        let mut want = [0f64; 3];
        let mut count = 0f64;
        for y in 0..HEIGHT {
            for x in 44..=276 {
                let rgb = p.palette[usize::from(p.pixels[y * WIDTH + x])];
                for k in 0..3 {
                    want[k] += f64::from(rgb[k]);
                }
                count += 1.0;
            }
        }
        assert_eq!(count, 233.0 * 400.0);
        assert_eq!(p.palette[0], [0, 0, 0], "index 0 is black either way");
        let got = mean_colour(&p);
        for k in 0..3 {
            let w = want[k] / count;
            assert!(
                (f64::from(got[k]) - w).abs() < 1e-5,
                "channel {k}: {} vs {w}",
                got[k]
            );
            assert!(w > 0.0 && w < 63.0);
        }
    }
}
