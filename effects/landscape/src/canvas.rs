//! Smooth's canvas (spec §4.2, §4.5, ruling A4): the panorama widened by
//! [`EXTEND`] rows of star-field sky above and, below, the painted ice rows to
//! continue the ground from (ruling AK-M2): `landscape_smooth` samples them in
//! perspective toward the viewer.
//!
//! This canvas is the source for both parts: U2A samples it too, at its pan
//! of 320, instead of building its own. It spans the whole panorama: its star
//! statistics are the panorama's sky ([`STAR_COUNTS`]), and the star field is
//! in panorama columns, so it pans with the band.
//!
//! The CPU keeps only what the GPU composes it from: the 1× star indices and
//! the ground rows' gains ([`Canvas`]). `LandscapeGpu` decodes the band
//! through `srr-picture` and draws the canvas in one pass, `canvas.wgsl`'s
//! `fs_canvas`; `srr-picture`'s mip pass builds its chain. The canvas is 1×
//! (640 × 950: every texel an original, star-field or gained ground pixel)
//! unless the band is replacement art, when it is [`ART_SCALE`]× (1280 ×
//! 1900). Either is drawn filtered (`picture_sample`) at every magnification.

use srr_gpu::srgb;

use crate::panorama::{BAND_ROWS, PALETTE_ENTRIES, Panorama, WIDTH};
use crate::stars::{self, Sky};

/// The rows of sky above the band, and of ground below it.
pub const EXTEND: usize = 400;
/// The canvas's rows at 1×: sky, band, ground.
pub const HEIGHT: usize = BAND_ROWS + 2 * EXTEND;
/// The canvas's scale on the GPU when the band is replacement art (`hoi`):
/// it is composed at 1280 × 1900 from the art's 2× level. Without art the
/// canvas's scale is 1.
pub const ART_SCALE: u32 = 2;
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
/// The first band row of the ice plain the ground continues: rows 122–149
/// are ice across the middle columns (rock reaches lower only at the
/// panorama's ends).
pub const GROUND_TOP: usize = 122;
/// The columns whose mean is a ground row's brightness: the ice, clear of
/// the rock at both ends.
const GROUND_LEVEL_COLUMNS: std::ops::Range<usize> = 64..576;

/// The band row canvas ground row `g` (0 just below the band) holds: rows
/// 149 down to [`GROUND_TOP`], then back up, mirror-repeating, so the band's
/// last row continues without a seam and so does every turn.
pub fn ground_source_row(g: usize) -> usize {
    let period = BAND_ROWS - GROUND_TOP;
    let t = g % (2 * period);
    if t < period {
        BAND_ROWS - 1 - t
    } else {
        GROUND_TOP + (t - period)
    }
}

/// [`ground_source_row`] on a canvas `scale` times the panorama: the band
/// row, in the scaled band's rows, that scaled ground row `g` holds. At 1 it
/// is [`ground_source_row`]; at 2 (replacement art) rows 299 (= 2·150 − 1)
/// down to 244 (= 2·[`GROUND_TOP`]), then back up, mirror-repeating.
/// `fs_canvas`'s `landscape_ground_row` is the same function.
pub fn ground_source_row_at(g: usize, scale: u32) -> usize {
    let s = scale as usize;
    let (last, top) = (s * BAND_ROWS - 1, s * GROUND_TOP);
    let period = last + 1 - top;
    let t = g % (2 * period);
    if t < period {
        last - t
    } else {
        top + (t - period)
    }
}

/// Each band row's mean linear colour over [`GROUND_LEVEL_COLUMNS`].
fn row_levels(p: &Panorama, lin: &[[f32; 4]; PALETTE_ENTRIES]) -> Vec<[f32; 3]> {
    let n = GROUND_LEVEL_COLUMNS.len() as f32;
    (0..BAND_ROWS)
        .map(|y| {
            let mut s = [0.0f32; 3];
            for x in GROUND_LEVEL_COLUMNS {
                let t = lin[usize::from(p.at(x, y))];
                for k in 0..3 {
                    s[k] += t[k] / n;
                }
            }
            s
        })
        .collect()
}

/// The per-channel gain of each of the [`EXTEND`] ground rows (1×): band row
/// 149's mean over the ice columns, in linear light, over the mean of the row
/// [`ground_source_row`] puts there (1 where that mean is 0). The painting
/// darkens toward its last row, and the ground keeps that level instead of
/// brightening again where the rows turn. `gains[0]` is 1: ground row 0 is
/// band row 149.
pub fn ground_gains(p: &Panorama) -> Vec<[f32; 3]> {
    let levels = row_levels(p, &linear_palette(p));
    let edge = levels[BAND_ROWS - 1];
    (0..EXTEND)
        .map(|g| {
            let y = ground_source_row(g);
            std::array::from_fn(|k| {
                if levels[y][k] > 0.0 {
                    edge[k] / levels[y][k]
                } else {
                    1.0
                }
            })
        })
        .collect()
}

/// Smooth's canvas, as the CPU keeps it (ruling A4): the 1× star indices of
/// the sky, the ground rows' gains, and the stars found in the sky and the
/// band (review round 3). `LandscapeGpu` composes the canvas from the sky and
/// the band without their stars and draws the stars on their own.
#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    /// [`EXTEND`] rows of [`WIDTH`] star indices, row-major, from [`sky_index`].
    pub sky: Vec<u8>,
    /// [`EXTEND`] ground rows' gains, from [`ground_gains`].
    pub gains: Vec<[f32; 3]>,
    /// The stars of the sky and the band, and both without them
    /// ([`stars::find`]).
    pub smooth: Sky,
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

/// The canvas's CPU half: the star-field sky above the band (1×), the
/// ground's per-row gains, and the stars, found through `p`'s palette.
pub fn build(p: &Panorama) -> Canvas {
    build_graded(p, p)
}

/// [`build`] for a re-graded panorama `p` (PAM's): the gains are `p`'s, the
/// stars are found through `detect`'s palette (HOI's), whose pixels are the
/// same, so both landscapes have the same stars.
pub fn build_graded(p: &Panorama, detect: &Panorama) -> Canvas {
    assert!(p.pixels == detect.pixels, "a re-grade keeps the pixels");
    let sky: Vec<u8> = (0..EXTEND)
        .flat_map(|row| (0..WIDTH).map(move |x| sky_index(x, row)))
        .collect();
    let smooth = stars::find(&sky, detect);
    Canvas {
        sky,
        gains: ground_gains(p),
        smooth,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panorama::{Panorama, WIDTH};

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
    fn the_ground_gains_start_at_one() {
        let p = Panorama::decode().unwrap();
        let gains = ground_gains(&p);
        assert_eq!(gains.len(), EXTEND);
        assert_eq!(gains.len(), 400);
        for k in 0..3 {
            assert!((gains[0][k] - 1.0).abs() <= 1e-6, "{:?}", gains[0]);
        }
        let c = build(&p);
        assert_eq!(c.gains, gains);
        assert_eq!(c.sky.len(), WIDTH * EXTEND);
        assert_eq!(c.sky[5 * WIDTH + 50], sky_index(50, 5));
    }

    #[test]
    fn the_scaled_ground_row_is_the_1x_row() {
        assert_eq!(
            (0..60).map(ground_source_row).collect::<Vec<_>>(),
            (122..150)
                .rev()
                .chain(122..150)
                .chain((146..150).rev())
                .collect::<Vec<_>>()
        );
        // At scale 1 it is the 1× function.
        for g in 0..EXTEND {
            assert_eq!(ground_source_row_at(g, 1), ground_source_row(g), "{g}");
        }
        // At the art's scale each 2× row halves to the 1× row.
        assert_eq!(ART_SCALE, 2);
        for g in 0..EXTEND {
            assert_eq!(
                ground_source_row_at(2 * g, 2) / 2,
                ground_source_row(g),
                "{g}"
            );
        }
        // Mirror-periodic: 299 down to 244 and back, period 112.
        assert_eq!(ground_source_row_at(0, 2), 299);
        assert_eq!(ground_source_row_at(55, 2), 244);
        assert_eq!(ground_source_row_at(56, 2), 244);
        assert_eq!(ground_source_row_at(111, 2), 299);
        assert_eq!(ground_source_row_at(112, 2), 299);
        for g2 in 0..2 * EXTEND {
            assert_eq!(
                ground_source_row_at(g2, 2),
                ground_source_row_at(g2 + 112, 2)
            );
            if g2 < 56 {
                assert_eq!(
                    ground_source_row_at(55 - g2, 2),
                    ground_source_row_at(56 + g2, 2)
                );
            }
        }
    }
}
