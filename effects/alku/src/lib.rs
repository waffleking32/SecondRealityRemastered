//! ALKU remastered: the opening titles over the night landscape. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-alku-design.md`.
//!
//! [`font`]: `FONA.UH`'s strip. [`text`]: the seven texts, their level masks and glyph
//! placements. [`Data`]: everything decoded and derived, built once. [`timeline`]: the
//! state at a time, constants only. [`reference`]: the CPU classic frame, the port's oracle.
//! [`pass`]: the GPU pass. The whole part, as an `Effect`: [`Alku`].

pub mod effect;
pub mod font;
pub mod pass;
pub mod reference;
pub mod text;
pub mod timeline;

pub use effect::Alku;

use font::Strip;
use text::{Block, Glyph};

/// The decoded assets and everything derived from them (spec §4.3.1), built once by
/// [`Data::load`] and taken by reference by the reference frame and the GPU pass.
pub struct Data {
    pub strip: Strip,
    /// The seven level masks, in [`Block::ALL`] order.
    pub masks: [Vec<u8>; 7],
    /// The seven blocks' glyph placements, in [`Block::ALL`] order.
    pub glyphs: [Vec<Glyph>; 7],
    /// The distance fields of every character the blocks use ([`text::chars`]).
    ///
    /// Measured: 37 cells in 4,088 × 938 `R16Float` texels (7.7 MB).
    pub atlas: srr_text::Atlas,
    pub panorama: landscape::Panorama,
    pub canvas: landscape::Canvas,
}

impl std::fmt::Debug for Data {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Data")
            .field("strip", &self.strip)
            .field("atlas", &self.atlas)
            .finish_non_exhaustive()
    }
}

impl Data {
    /// Decode `FONA.UH` and `HOI.U`, and build the masks, the atlas and the canvas.
    pub fn load() -> anyhow::Result<Data> {
        let strip = Strip::load()?;
        let masks = Block::ALL.map(|block| text::mask(&strip, block));
        let glyphs = Block::ALL.map(|block| text::glyphs(&strip, block));
        let atlas = srr_text::build(&font::sdf_font(&strip, &text::chars(&strip)));
        let panorama = landscape::Panorama::decode()?;
        let canvas = landscape::canvas::build(&panorama);
        Ok(Data {
            strip,
            masks,
            glyphs,
            atlas,
            panorama,
            canvas,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_distance_fields_keep_the_glyphs() {
        let strip = Strip::load().unwrap();
        let chars = text::chars(&strip);
        let stats = srr_text::mask_stats(&font::sdf_font(&strip, &chars));
        eprintln!("{} chars: {stats:?}", chars.len());
        assert!((stats.area_ratio - 0.986).abs() <= 0.005, "{stats:?}");
        assert!(
            stats.min_ratio >= 0.96 && stats.max_ratio <= 1.01,
            "{stats:?}"
        );
        assert_eq!(stats.cells, 26_825);
        assert_eq!(stats.cells_within_third, stats.cells, "{stats:?}");
    }

    #[test]
    fn data_holds_every_block() {
        let data = Data::load().unwrap();
        let atlas = &data.atlas;
        eprintln!(
            "atlas {} × {} ({} bytes)",
            atlas.width,
            atlas.height,
            atlas.texels.len() * 2
        );
        for (i, block) in Block::ALL.into_iter().enumerate() {
            assert_eq!(data.masks[i], text::mask(&data.strip, block));
            assert!(!data.glyphs[i].is_empty());
            for g in &data.glyphs[i] {
                assert!(atlas.cells[usize::from(g.ch)].is_some(), "{:#04x}", g.ch);
            }
        }
        assert_eq!(
            atlas.cells.iter().flatten().count(),
            text::chars(&data.strip).len()
        );
    }
}
