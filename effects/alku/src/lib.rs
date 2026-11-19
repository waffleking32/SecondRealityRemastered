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
        // Round 3's traced outlines (ruling R3-T1): the weight is the coverage's within a
        // quarter of a percent overall and a few percent per glyph (v, all diagonals, is
        // the heaviest at +6%). Where a diagonal meets a serif the line takes a corner
        // pixel off (M, v, the Dolby logo: a few source cells flip whole), so the
        // old "every cell within a third" no longer holds: 99.1% do.
        assert!((stats.area_ratio - 0.998).abs() <= 0.005, "{stats:?}");
        assert!(
            stats.min_ratio >= 0.97 && stats.max_ratio <= 1.07,
            "{stats:?}"
        );
        assert_eq!(stats.cells, 26_825);
        assert!(
            stats.cells_within_third * 1000 >= stats.cells * 985,
            "{stats:?}"
        );
    }

    /// The edge's crossing (field 0) between `a` (outside) and `b` (inside), in units.
    fn crossing(atlas: &srr_text::Atlas, ch: u8, a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
        let f = |t: f32| {
            let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            (atlas.field_at(ch, p).unwrap(), p)
        };
        assert!(
            f(0.0).0 > 0.0 && f(1.0).0 < 0.0,
            "{ch:#04x}: no edge from {a:?} to {b:?}"
        );
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if f(mid).0 > 0.0 { lo = mid } else { hi = mid }
        }
        f(0.5 * (lo + hi)).1
    }

    /// Round 3 (ruling R3-T1): at 12 output pixels per unit (ALKU at 3840 × 2160) the left
    /// edge of F's stem, sampled once per output row, is a straight line to within 1/50 of
    /// a font pixel, at the stem's own column; the old Catmull–Rom field waved here.
    #[test]
    fn a_stem_is_straight() {
        let data = Data::load().unwrap();
        // F's stem is columns 2–4 of rows 1–12; rows 3–10 are clear of the serifs.
        let xs: Vec<f32> = (0..)
            .map(|k| 3.0 * 0.6 + k as f32 / 12.0)
            .take_while(|&y| y <= 10.0 * 0.6)
            .map(|y| crossing(&data.atlas, b'F', [0.5, y], [3.5, y])[0])
            .collect();
        assert!(xs.len() > 40);
        let (lo, hi) = xs
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), &x| (l.min(x), h.max(x)));
        assert!(hi - lo < 0.02, "the stem's edge spans {lo}–{hi}");
        assert!((lo - 2.0).abs() < 0.02, "the stem's edge is at {lo}, not 2");
    }

    /// Round 3 (ruling R3-T1): the outer edge of o, walked round at 2° steps from its
    /// middle, only ever turns one way: no wobble, no notch, no stair-step.
    #[test]
    fn a_bowl_turns_one_way() {
        let data = Data::load().unwrap();
        let strip = &data.strip;
        let (w, rows) = (strip.width(b'o'), font::CONVERTED_ROWS);
        // The ink's bounding box, in units.
        let inked: Vec<(usize, usize)> = (0..rows)
            .flat_map(|r| (0..w).map(move |c| (c, r)))
            .filter(|&(c, r)| strip.ink(b'o', c, r) > 0)
            .collect();
        let (r0, r1) = (
            inked.iter().map(|p| p.1).min().unwrap(),
            inked.iter().map(|p| p.1).max().unwrap(),
        );
        let centre = [w as f32 / 2.0, (r0 + r1 + 1) as f32 / 2.0 * 0.6];
        let reach = w as f32;
        let points: Vec<[f32; 2]> = (0..180)
            .map(|k| {
                let a = (k as f32 * 2.0).to_radians();
                let (dx, dy) = (a.cos(), a.sin());
                // From outside, inwards to the first ink: the outer edge.
                let mut t = reach;
                while data
                    .atlas
                    .field_at(b'o', [centre[0] + dx * t, centre[1] + dy * t])
                    .unwrap()
                    > 0.0
                {
                    t -= 0.05;
                }
                crossing(
                    &data.atlas,
                    b'o',
                    [centre[0] + dx * (t + 0.05), centre[1] + dy * (t + 0.05)],
                    [centre[0] + dx * t, centre[1] + dy * t],
                )
            })
            .collect();
        let n = points.len();
        let turns: Vec<f32> = (0..n)
            .map(|i| {
                let (a, b, c) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
                (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
            })
            .collect();
        // A flat stretch may read as a hair either way: 1e-4 units² is a deviation of
        // about 1/1000 of a font pixel over a step.
        let against: Vec<(usize, f32)> = turns
            .iter()
            .copied()
            .enumerate()
            .filter(|&(_, t)| t < -1e-4)
            .collect();
        assert!(against.is_empty(), "the bowl turns back at {against:?}");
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
