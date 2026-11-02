//! Smooth's canvas (spec §4.2): the panorama in linear light, widened by
//! [`EXTEND`] rows of star-field sky above and blurred ground below.
//!
//! The canvas is U2A's (`.superpowers/drafts/2026-11-02-remastered-u2a.md`
//! Task 6), widened to the whole panorama: its star statistics are the
//! panorama's sky ([`STAR_COUNTS`]), and the star field is in panorama
//! columns, so it pans with the band. The mip chain is LNS&ZOOM's
//! (`effects/lnszoom/src/textures.rs`, `mip_chain`).

use srr_gpu::srgb;

use crate::panorama::{BAND_ROWS, PALETTE_ENTRIES, Panorama, WIDTH};

/// The rows of sky above the band, and of ground below it.
pub const EXTEND: usize = 400;
/// The canvas's rows: sky, band, ground.
pub const HEIGHT: usize = BAND_ROWS + 2 * EXTEND;
/// The sky's index, (0, 0, 3).
pub const SKY: u8 = 47;
/// The band rows the sky histogram counts: 0–64, above every rock in the
/// 622 clear columns.
pub const SKY_ROWS: usize = 65;
/// The star indices 1–11 and how often each occurs in the panorama's sky:
/// rows 0–64 of the columns whose rows 0–64 are all sky or star.
pub const STAR_COUNTS: [(u8, u32); 11] = [
    (1, 446),
    (2, 203),
    (3, 118),
    (4, 42),
    (5, 28),
    (6, 22),
    (7, 15),
    (8, 19),
    (9, 25),
    (10, 23),
    (11, 18),
];
/// The cells [`STAR_COUNTS`] is out of: 622 columns × 65 rows.
pub const SKY_CELLS: u32 = 40_430;
/// The band rows whose mean, per column, is the ground.
const GROUND_ROWS: std::ops::Range<usize> = 140..150;
/// The ground's box blur reaches this many columns each way (9 in all).
const GROUND_BLUR_RADIUS: i32 = 4;

/// Smooth's canvas: `width` × `height` texels, row-major, linear RGBA.
/// Rows `EXTEND..EXTEND + 150` are the band.
#[derive(Clone, PartialEq)]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub texels: Vec<[f32; 4]>,
}

impl std::fmt::Debug for Canvas {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Canvas")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish_non_exhaustive()
    }
}

impl Canvas {
    /// Every mip level, level 0 first, down to 1 × 1: a 2 × 2 box in linear
    /// light, which on an odd size averages the edge into the last texel.
    pub fn mips(&self) -> Vec<Vec<[f32; 4]>> {
        mip_chain(&self.texels, self.width as usize, self.height as usize)
    }
}

/// The palette's 64 entries in linear light: v/63, sRGB-decoded; alpha 1.
pub fn linear_palette(p: &Panorama) -> [[f32; 4]; PALETTE_ENTRIES] {
    std::array::from_fn(|e| {
        let [r, g, b] = p.palette[e].map(|v| srgb::decode(f32::from(v) / 63.0));
        [r, g, b, 1.0]
    })
}

/// [`STAR_COUNTS`] recomputed from the panorama, with the cells counted.
pub fn sky_histogram(p: &Panorama) -> ([(u8, u32); 11], u32) {
    let is_sky = |i: u8| i == SKY || (1..=11).contains(&i);
    let mut counts: [(u8, u32); 11] = std::array::from_fn(|k| (k as u8 + 1, 0));
    let mut cells = 0;
    for x in 0..WIDTH {
        if !(0..SKY_ROWS).all(|y| is_sky(p.at(x, y))) {
            continue;
        }
        cells += SKY_ROWS as u32;
        for y in 0..SKY_ROWS {
            let i = p.at(x, y);
            if i != SKY {
                counts[usize::from(i) - 1].1 += 1;
            }
        }
    }
    (counts, cells)
}

/// The lowbias32 integer finaliser (C. Wellons): a fixed 32-bit mix.
pub fn lowbias32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// The sky's index at panorama column `col`, canvas row `row` (0 is the
/// top): a star when `lowbias32(col | row << 16) % SKY_CELLS` falls below
/// the cumulative [`STAR_COUNTS`], else [`SKY`].
pub fn sky_index(col: usize, row: usize) -> u8 {
    let h = lowbias32(col as u32 | (row as u32) << 16) % SKY_CELLS;
    let mut below = 0;
    for &(index, n) in &STAR_COUNTS {
        below += n;
        if h < below {
            return index;
        }
    }
    SKY
}

/// The canvas: the band in linear light, the star-field sky above, and the
/// ground below (the mean of band rows 140–149 per column, box-blurred over
/// 9 columns clamped at 0 and 639, the same in every row).
pub fn build(p: &Panorama) -> Canvas {
    let lin = linear_palette(p);
    let mut texels = Vec::with_capacity(WIDTH * HEIGHT);
    for row in 0..EXTEND {
        texels.extend((0..WIDTH).map(|x| lin[usize::from(sky_index(x, row))]));
    }
    texels.extend(p.pixels.iter().map(|&i| lin[usize::from(i)]));

    let n = GROUND_ROWS.len() as f32;
    let mean: Vec<[f32; 3]> = (0..WIDTH)
        .map(|x| {
            let mut s = [0.0f32; 3];
            for y in GROUND_ROWS {
                let t = lin[usize::from(p.at(x, y))];
                for k in 0..3 {
                    s[k] += t[k] / n;
                }
            }
            s
        })
        .collect();
    let taps = (2 * GROUND_BLUR_RADIUS + 1) as f32;
    let ground: Vec<[f32; 4]> = (0..WIDTH as i32)
        .map(|x| {
            let mut s = [0.0f32, 0.0, 0.0, 1.0];
            for d in -GROUND_BLUR_RADIUS..=GROUND_BLUR_RADIUS {
                let m = mean[(x + d).clamp(0, WIDTH as i32 - 1) as usize];
                for k in 0..3 {
                    s[k] += m[k] / taps;
                }
            }
            s
        })
        .collect();
    for _ in 0..EXTEND {
        texels.extend_from_slice(&ground);
    }

    Canvas {
        width: WIDTH as u32,
        height: HEIGHT as u32,
        texels,
    }
}

/// The source indices one axis's destination texel `i` averages: `2i` and
/// `2i + 1`, and on an odd size the last texel also takes the edge, `2i + 2`.
fn taps(i: usize, n: usize) -> std::ops::Range<usize> {
    if n == 1 {
        return 0..1;
    }
    let last = n / 2 - 1;
    let end = if i == last && n % 2 == 1 {
        2 * i + 3
    } else {
        2 * i + 2
    };
    2 * i..end
}

/// Every mip level of the `w` × `h` linear image, level 0 first, down to 1 × 1.
fn mip_chain(rgba_linear: &[[f32; 4]], w: usize, h: usize) -> Vec<Vec<[f32; 4]>> {
    assert_eq!(rgba_linear.len(), w * h);
    let mut levels = vec![rgba_linear.to_vec()];
    let (mut w, mut h) = (w, h);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let src = levels.last().expect("level 0");
        let mut dst = Vec::with_capacity(nw * nh);
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = [0.0f32; 4];
                let mut count = 0.0f32;
                for sy in taps(y, h) {
                    for sx in taps(x, w) {
                        let t = src[sy * w + sx];
                        for c in 0..4 {
                            sum[c] += t[c];
                        }
                        count += 1.0;
                    }
                }
                dst.push(sum.map(|v| v / count));
            }
        }
        levels.push(dst);
        (w, h) = (nw, nh);
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panorama::{BAND_ROWS, Panorama, WIDTH};

    #[test]
    fn the_star_counts_are_the_pictures() {
        let p = Panorama::decode().unwrap();
        let (counts, cells) = sky_histogram(&p);
        assert_eq!(cells, SKY_CELLS);
        assert_eq!(cells, 622 * 65);
        assert_eq!(counts, STAR_COUNTS);
        let stars: u32 = STAR_COUNTS.iter().map(|&(_, n)| n).sum();
        assert_eq!(stars, 959);
    }

    #[test]
    fn the_canvas_extends_the_painted_edge() {
        let p = Panorama::decode().unwrap();
        let c = build(&p);
        let (w, h) = (c.width as usize, c.height as usize);
        assert_eq!((w, h), (WIDTH, BAND_ROWS + 2 * EXTEND));
        assert_eq!(c.texels.len(), w * h);
        let lin = linear_palette(&p);

        // The band is the decoded picture.
        for y in 0..BAND_ROWS {
            for x in 0..w {
                let i = usize::from(p.pixels[y * WIDTH + x]);
                assert_eq!(c.texels[(EXTEND + y) * w + x], lin[i], "band ({x}, {y})");
            }
        }

        // Above: sky, and stars at the picture's rate, each a star colour.
        let stars_lin = &lin[1..=11];
        let mut stars = 0usize;
        for t in &c.texels[..EXTEND * w] {
            if *t != lin[usize::from(SKY)] {
                assert!(stars_lin.contains(t), "{t:?} is not a star colour");
                stars += 1;
            }
        }
        let share = stars as f64 / (EXTEND * w) as f64;
        let want = 959.0 / 40_430.0;
        assert!(
            (share - want).abs() <= 0.004,
            "star share {share} vs {want}"
        );

        // Below: no black, and every row the same.
        let below = &c.texels[(EXTEND + BAND_ROWS) * w..];
        assert_eq!(below.len(), EXTEND * w);
        let first = &below[..w];
        assert!(first.iter().all(|t| t[..3].iter().any(|&v| v > 0.0)));
        for row in below.chunks_exact(w) {
            assert_eq!(row, first);
        }
    }

    #[test]
    fn the_ground_is_the_blurred_mean_of_the_last_ten_rows() {
        let p = Panorama::decode().unwrap();
        let c = build(&p);
        let lin = linear_palette(&p);
        let w = WIDTH;
        let mean = |x: usize| {
            let mut s = [0.0f32; 3];
            for y in 140..150 {
                let t = lin[usize::from(p.pixels[y * w + x])];
                for k in 0..3 {
                    s[k] += t[k] / 10.0;
                }
            }
            s
        };
        let row = &c.texels[(EXTEND + BAND_ROWS) * w..][..w];
        for x in [0usize, 3, 100, 320, 636, 639] {
            let mut want = [0.0f32; 3];
            for d in -4i32..=4 {
                let m = mean((x as i32 + d).clamp(0, 639) as usize);
                for k in 0..3 {
                    want[k] += m[k] / 9.0;
                }
            }
            for k in 0..3 {
                assert!((row[x][k] - want[k]).abs() < 1e-5, "column {x}");
            }
            assert_eq!(row[x][3], 1.0);
        }
    }

    #[test]
    fn the_mips_box_down_to_one_texel() {
        let p = Panorama::decode().unwrap();
        let c = build(&p);
        let mips = c.mips();
        assert_eq!(mips[0], c.texels);
        assert_eq!(mips.len(), 10); // 640 × 950 … 2 × 3, 1 × 1
        assert_eq!(mips[1].len(), 320 * 475);
        assert_eq!(mips.last().unwrap().len(), 1);
        let t = |x: usize, y: usize| c.texels[y * 640 + x];
        let got = mips[1][10 * 320 + 5];
        for (k, g) in got.iter().enumerate() {
            let want = (t(10, 20)[k] + t(11, 20)[k] + t(10, 21)[k] + t(11, 21)[k]) / 4.0;
            assert!((g - want).abs() < 1e-6);
        }
    }
}
