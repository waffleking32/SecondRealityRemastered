//! The smooth text's glyph coverage (spec §4.4, ruling CS3): each font's glyphs as
//! [`srr_text::Glyph`] coverage bitmaps, which `srr_text::build` turns into the
//! distance-field atlas. No distance-field code lives here.
//!
//! - CRED: rows 0–29 of each glyph (the 30 authored rows, ruling CR2), coverage v/9, one font
//!   pixel 1 × 0.6 units (a 400-line row of the 320 × 240-unit screen).
//! - ENDSCRL: rows 0–20 (the inked rows of the 25 scanned), coverage v/3, one font pixel
//!   1 × 1.2 units (a 400-line row of the 640 × 480-unit screen).
//!
//! In both, a character of width 0 or the blank has no ink and is left out, as are repeats.

use crate::cred::Credits;
use crate::endscrl::Scroller;
use crate::image::{CRED_FONT_WIDTH, ENDSCRL_FONT_WIDTH};
use crate::strip::{BLANK, Metrics};

/// CRED's authored glyph rows: rows 0–29 (row 30 is empty, 31–39 hold strays).
pub const CRED_ROWS: usize = 30;
/// CRED's largest font value: 9, the ramp's white.
pub const CRED_FULL: u8 = 9;
/// One CRED font pixel in units.
pub const CRED_PIXEL: [f32; 2] = [1.0, 0.6];

/// ENDSCRL's inked glyph rows: rows 0–20.
pub const ENDSCRL_ROWS: usize = 21;
/// ENDSCRL's largest font value: 3, grey 60.
pub const ENDSCRL_FULL: u8 = 3;
/// One ENDSCRL font pixel in units.
pub const ENDSCRL_PIXEL: [f32; 2] = [1.0, 1.2];

/// The glyphs of `chars` (in order, repeats and inkless characters left out): `rows` rows of
/// each run at `fonap`, value v as coverage `v/full`.
fn font(
    raster: &[u8],
    stride: usize,
    metrics: &Metrics,
    chars: &[u8],
    rows: usize,
    full: u8,
    pixel: [f32; 2],
) -> srr_text::Font {
    let mut seen = [false; 256];
    let glyphs = chars
        .iter()
        .filter(|&&ch| {
            ch != BLANK
                && metrics.of(ch).1 > 0
                && !std::mem::replace(&mut seen[usize::from(ch)], true)
        })
        .map(|&ch| {
            let (column, width) = metrics.of(ch);
            let coverage = (0..rows)
                .flat_map(|row| (0..width).map(move |b| (row, b)))
                .map(|(row, b)| {
                    let v = raster[row * stride + column + b].min(full);
                    f32::from(v) / f32::from(full)
                })
                .collect();
            srr_text::Glyph {
                ch,
                width,
                rows,
                coverage,
            }
        })
        .collect();
    srr_text::Font { pixel, glyphs }
}

/// CRED's glyphs for `chars`: `fonaw` × 30 rows of v/9, pixel (1, 0.6).
pub fn cred_font(credits: &Credits, chars: &[u8]) -> srr_text::Font {
    font(
        &credits.font,
        CRED_FONT_WIDTH,
        &credits.metrics,
        chars,
        CRED_ROWS,
        CRED_FULL,
        CRED_PIXEL,
    )
}

/// ENDSCRL's glyphs for `chars`: `fonaw` × 21 rows of v/3, pixel (1, 1.2).
pub fn endscrl_font(scroller: &Scroller, chars: &[u8]) -> srr_text::Font {
    font(
        &scroller.raster,
        ENDSCRL_FONT_WIDTH,
        &scroller.metrics,
        chars,
        ENDSCRL_ROWS,
        ENDSCRL_FULL,
        ENDSCRL_PIXEL,
    )
}

/// The characters CRED's captions can use: `fonaorder`'s 47, as [`Credits::new`] read them.
pub fn cred_chars(credits: &Credits) -> &[u8] {
    &credits.order
}

/// The characters ENDSCRL's text draws, in first-use order.
pub fn endscrl_chars(scroller: &Scroller) -> Vec<u8> {
    let mut seen = [false; 256];
    scroller
        .lines
        .iter()
        .flat_map(|line| line.chars.iter().copied())
        .filter(|&ch| !std::mem::replace(&mut seen[usize::from(ch)], true))
        .collect()
}

/// CRED's atlas: every `fonaorder` glyph.
pub fn cred_atlas(credits: &Credits) -> srr_text::Atlas {
    srr_text::build(&cred_font(credits, cred_chars(credits)))
}

/// ENDSCRL's atlas: every inked glyph the text uses.
pub fn endscrl_atlas(scroller: &Scroller) -> srr_text::Atlas {
    srr_text::build(&endscrl_font(scroller, &endscrl_chars(scroller)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn credits() -> &'static Credits {
        static CREDITS: OnceLock<Credits> = OnceLock::new();
        CREDITS.get_or_init(|| Credits::new().unwrap())
    }

    fn scroller() -> &'static Scroller {
        static SCROLLER: OnceLock<Scroller> = OnceLock::new();
        SCROLLER.get_or_init(|| Scroller::new().unwrap())
    }

    fn near(got: f64, want: f64, tol: f64, what: &str) {
        assert!(
            (got - want).abs() <= tol,
            "{what}: {got}, want {want} ± {tol}"
        );
    }

    #[test]
    fn cred_masks_keep_the_ink() {
        assert_eq!(cred_chars(credits()).len(), 47);
        let font = cred_font(credits(), cred_chars(credits()));
        assert_eq!(font.glyphs.len(), 47);
        let stats = srr_text::mask_stats(&font);
        near(stats.area_ratio, 1.0091, 0.002, "Σ area / Σ c");
        assert!(
            stats.min_ratio >= 0.93 && stats.max_ratio <= 1.06,
            "per glyph {}–{}",
            stats.min_ratio,
            stats.max_ratio
        );
        near(stats.worst_cell, 0.842, 0.01, "worst cell");
    }

    #[test]
    fn endscrl_masks_keep_the_ink() {
        let font = endscrl_font(scroller(), &endscrl_chars(scroller()));
        assert_eq!(font.glyphs.len(), 70);
        let stats = srr_text::mask_stats(&font);
        near(stats.area_ratio, 1.0028, 0.002, "Σ area / Σ c");
        assert!(
            stats.min_ratio >= 0.97 && stats.max_ratio <= 1.05,
            "per glyph {}–{}",
            stats.min_ratio,
            stats.max_ratio
        );
        near(stats.worst_cell, 0.9375, 0.01, "worst cell");
    }

    /// The field at the centre of a full-ink font pixel is inside the ink, but for a few
    /// junctions. Round 3's traced outlines (ruling R3-T1) put a staircase's line through
    /// the middle of its steps, so where a diagonal leaves a flat the line takes part of
    /// the corner pixel (ENDSCRL's N and M at their top serifs: +0.46 and +0.28 units of
    /// a 1.2-unit pixel), and the foot of a diagonal cut by CRED's last row takes a fillet
    /// through its last full pixel (K, R, Y, /: up to +0.13). Measured: 8 pixels of CRED's
    /// and 6 of ENDSCRL's within 0.05 of the edge or past it, the worst +0.46. The bound
    /// is 8 per font and +0.5 units (under half of ENDSCRL's pixel). Returns the pixels
    /// checked.
    fn full_ink_field(atlas: &srr_text::Atlas, font: &srr_text::Font, full: f32) -> usize {
        let pad = srr_text::pad(font.pixel);
        let mut checked = 0;
        let mut marginal = Vec::new();
        for glyph in &font.glyphs {
            let cell = atlas.cells[usize::from(glyph.ch)].expect("a cell");
            let [cx, cy, w, h] = cell.rect;
            assert_eq!(
                (w as usize, h as usize),
                (
                    (glyph.width + 2 * pad[0]) * srr_text::UPSAMPLE,
                    (glyph.rows + 2 * pad[1]) * srr_text::UPSAMPLE
                )
            );
            for gy in 0..glyph.rows {
                for gx in 0..glyph.width {
                    if glyph.coverage[gy * glyph.width + gx] < full {
                        continue;
                    }
                    // The pixel's centre: its 8 × 8 samples' middle four.
                    let half = srr_text::UPSAMPLE / 2;
                    let tx = cx as usize + (gx + pad[0]) * srr_text::UPSAMPLE + half;
                    let ty = cy as usize + (gy + pad[1]) * srr_text::UPSAMPLE + half;
                    let d = srr_gpu::f16::f16_to_f32(atlas.texels[ty * atlas.width as usize + tx]);
                    assert!(d < 0.5, "{:#04x} ({gx}, {gy}): field {d}", glyph.ch);
                    if d >= -0.05 {
                        marginal.push((glyph.ch, gx, gy, d));
                    }
                    checked += 1;
                }
            }
        }
        assert!(marginal.len() <= 8, "near the edge: {marginal:?}");
        checked
    }

    #[test]
    fn the_atlases_hold_every_glyph_once() {
        let cred = cred_font(credits(), cred_chars(credits()));
        let atlas = srr_text::build(&cred);
        assert_eq!(atlas.cells.iter().flatten().count(), 47);
        assert_eq!(srr_text::pad(cred.pixel), [3, 5]);
        assert!(atlas.width <= 4096 && atlas.height <= 4096, "{atlas:?}");
        assert!(full_ink_field(&atlas, &cred, 1.0) > 100);
        assert!(atlas.cells[usize::from(BLANK)].is_none());
        // Every texel within the field's ±2.
        assert!(
            atlas
                .texels
                .iter()
                .all(|&t| srr_gpu::f16::f16_to_f32(t).abs() <= 2.0)
        );

        let chars = endscrl_chars(scroller());
        assert_eq!(chars.len(), 74, "the text's distinct characters");
        let endscrl = endscrl_font(scroller(), &chars);
        let atlas = srr_text::build(&endscrl);
        assert_eq!(atlas.cells.iter().flatten().count(), 70);
        assert_eq!(srr_text::pad(endscrl.pixel), [3, 3]);
        assert!(atlas.width <= 4096 && atlas.height <= 4096, "{atlas:?}");
        assert!(full_ink_field(&atlas, &endscrl, 1.0) > 100);
        for absent in [BLANK, b'"', b'%', b'\t'] {
            assert!(atlas.cells[usize::from(absent)].is_none(), "{absent:#x}");
        }
        assert!(
            atlas
                .texels
                .iter()
                .all(|&t| srr_gpu::f16::f16_to_f32(t).abs() <= 2.0)
        );
    }

    #[test]
    fn the_coverage_is_the_fonts_values() {
        let font = cred_font(credits(), b"AA ");
        assert_eq!(font.glyphs.len(), 1, "repeats and the blank left out");
        let a = &font.glyphs[0];
        let (column, width) = credits().metrics.of(b'A');
        assert_eq!((a.ch, a.width, a.rows), (b'A', width, 30));
        for row in 0..30 {
            for b in 0..width {
                let v = credits().font[row * CRED_FONT_WIDTH + column + b];
                assert!(v <= 9);
                assert_eq!(a.coverage[row * width + b], f32::from(v) / 9.0);
            }
        }
        let max = |f: &srr_text::Font| {
            f.glyphs
                .iter()
                .flat_map(|g| g.coverage.iter().copied())
                .fold(0.0f32, f32::max)
        };
        assert_eq!(max(&cred_font(credits(), cred_chars(credits()))), 1.0);
        assert_eq!(
            max(&endscrl_font(scroller(), &endscrl_chars(scroller()))),
            1.0
        );
    }
}
