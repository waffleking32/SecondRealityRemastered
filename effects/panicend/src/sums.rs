//! Smooth's per-column prefix sums and the glow's mean colour (spec §4.3).
//!
//! PANICEND's own: the port has no counterpart (classic's squeeze is
//! `copyline`'s row picking, `replay.rs`).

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
