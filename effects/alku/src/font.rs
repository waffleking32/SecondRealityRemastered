//! The font strip (spec §4.3): `FONA.UH`'s 76 ink runs in `FONT_ORDER`.
//!
//! Adapted from the port's `Strip` (`SecondRealityRust`,
//! `bins/secondreality/src/parts/alku.rs`: `FONT_ORDER`, `Strip::scan`, `Strip::ink`,
//! `cell_char`), which follows `ALKU/MAIN.C:173-181` and `:214-235` and the release's image
//! (whose conversion stops at row 29).

use anyhow::{Context, ensure};
use sr_assets::font::Font;

/// `FONA.UH`: the 1500 × 30 font strip (`ALKU/INCLUDE.ASM:17`).
pub const FONA_UH: &[u8] = include_bytes!("../../../assets/ALKU/FONA.UH");

/// The strip's size.
const STRIP_WIDTH: usize = 1500;
/// The strip's rows, every one of which a glyph spans.
pub const ROWS: usize = 30;
/// The release converts the 2-bit strip to 0x40/0x80/0xC0 in its first 29 rows (image
/// `0x1857`); row 29 keeps its raw 1/2/3. The cards draw these 29 rows.
pub const CONVERTED_ROWS: usize = 29;
/// `MAIN.C:40`'s `fonaorder`: the strip's 76 ink runs in order. `\x8f` names runs 65, 66
/// and 74; the last wins, so it is the Dolby logo's left half.
pub const FONT_ORDER: &[u8] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXabcdefghijklmnopqrstuvwxyz0123456789!?,.:\x8f\x8f()+-*='\x8f\x99";
/// `MAIN.C:235`: `fonaw[32]=16`.
pub const BLANK_WIDTH: usize = 16;
/// The pen advances a glyph's width and this many pixels.
pub const ADVANCE_GAP: usize = 2;
/// A character with no run.
const NO_RUN: u8 = u8::MAX;

/// The strip as the part indexes it: per character its run and width.
pub struct Strip {
    font: Font,
    /// `fonap[ch]`'s run index, or [`NO_RUN`].
    run_of: [u8; 256],
    /// `fonaw[ch]`.
    width: [u8; 256],
}

impl std::fmt::Debug for Strip {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Strip")
            .field("runs", &self.runs())
            .finish_non_exhaustive()
    }
}

/// The form `Font::glyph` takes for run `index`: `'A' + index`.
fn run_char(index: usize) -> char {
    char::from_u32(sr_assets::font::FIRST as u32 + index as u32)
        .expect("a run index is a character")
}

impl Strip {
    /// Decode `FONA.UH` and scan it (`MAIN.C:214-235`).
    pub fn load() -> anyhow::Result<Strip> {
        let image = sr_assets::load_any(FONA_UH).context("decoding ALKU/FONA.UH")?;
        ensure!(
            (usize::from(image.width()), usize::from(image.height())) == (STRIP_WIDTH, ROWS),
            "FONA.UH is {}x{}, not 1500x30",
            image.width(),
            image.height()
        );
        let font = Font::from_image(image);
        let runs = (0..)
            .take_while(|&i| font.glyph(run_char(i)).is_some())
            .count();
        ensure!(
            runs == FONT_ORDER.len(),
            "FONA.UH has {runs} ink runs, not {}",
            FONT_ORDER.len()
        );
        let mut run_of = [NO_RUN; 256];
        let mut width = [0u8; 256];
        for (index, &ch) in FONT_ORDER.iter().enumerate() {
            let glyph = font.glyph(run_char(index)).expect("counted above");
            width[usize::from(ch)] = (glyph.len() / ROWS) as u8;
            run_of[usize::from(ch)] = index as u8;
        }
        width[usize::from(b' ')] = BLANK_WIDTH as u8;
        Ok(Strip {
            font,
            run_of,
            width,
        })
    }

    /// The strip's ink runs: 76, one per [`FONT_ORDER`] entry ([`Strip::load`]
    /// checks).
    pub fn runs(&self) -> usize {
        FONT_ORDER.len()
    }

    /// Run `index`: [`ROWS`] rows of its own width, the strip's raw 2-bit values.
    pub fn run(&self, index: usize) -> Option<&[u8]> {
        self.font.glyph(run_char(index))
    }

    /// The glyph `ch` draws, as [`Strip::run`]; `None` for the blank and every character
    /// outside the order.
    pub fn glyph(&self, ch: u8) -> Option<&[u8]> {
        match self.run_of[usize::from(ch)] {
            NO_RUN => None,
            run => self.run(usize::from(run)),
        }
    }

    /// `fonaw[ch]`: the run's width, 16 for the blank, 0 for a character with no run.
    pub fn width(&self, ch: u8) -> usize {
        usize::from(self.width[usize::from(ch)])
    }

    /// The pen's advance over `text`: each glyph's width and [`ADVANCE_GAP`].
    pub fn text_width(&self, text: &[u8]) -> usize {
        text.iter().map(|&ch| self.width(ch) + ADVANCE_GAP).sum()
    }

    /// The video byte the routine draws (`MAIN.C:173-181`): 0x40/0x80/0xC0 for the strip's
    /// 1/2/3 in rows 0–28, the raw value in row 29, 0 off the glyph.
    pub fn byte(&self, ch: u8, column: usize, row: usize) -> u8 {
        let Some(glyph) = self.glyph(ch) else {
            return 0;
        };
        let width = self.width(ch);
        if column >= width || row >= ROWS {
            return 0;
        }
        let raw = glyph[row * width + column];
        if row >= CONVERTED_ROWS {
            return raw;
        }
        (raw & 3) << 6
    }

    /// The ink level 0–3 at (`column`, `row`). Row 29 keeps its raw value, as the release
    /// does: there it is not a level the screen shows (its byte's top bits are 0).
    pub fn ink(&self, ch: u8, column: usize, row: usize) -> u8 {
        let byte = self.byte(ch, column, row);
        if row >= CONVERTED_ROWS {
            byte
        } else {
            byte >> 6
        }
    }
}

/// The text palette's brightness per level, T_k/63 (spec §4.7 step 1).
pub const COVERAGE: [f32; 4] = {
    let t = crate::reference::TEXT_LEVELS;
    [
        0.0,
        t[0] as f32 / 63.0,
        t[1] as f32 / 63.0,
        t[2] as f32 / 63.0,
    ]
};
/// One font pixel in reference units: 1 wide, a 400-line screen line (0.6) tall.
pub const PIXEL: [f32; 2] = [1.0, 0.6];

/// The coverage `srr_text` builds the distance fields from: per character of `chars` that
/// has a glyph, its width × [`CONVERTED_ROWS`] rows of [`COVERAGE`]. Repeats and characters
/// without ink are left out.
pub fn sdf_font(strip: &Strip, chars: &[u8]) -> srr_text::Font {
    let mut seen = [false; 256];
    let glyphs = chars
        .iter()
        .filter(|&&ch| {
            strip.glyph(ch).is_some() && !std::mem::replace(&mut seen[usize::from(ch)], true)
        })
        .map(|&ch| {
            let width = strip.width(ch);
            let coverage = (0..CONVERTED_ROWS)
                .flat_map(|row| (0..width).map(move |column| (column, row)))
                .map(|(column, row)| COVERAGE[usize::from(strip.ink(ch, column, row))])
                .collect();
            srr_text::Glyph {
                ch,
                width,
                rows: CONVERTED_ROWS,
                coverage,
            }
        })
        .collect();
    srr_text::Font {
        pixel: PIXEL,
        glyphs,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strip_has_76_runs_and_the_releases_row_29() {
        let strip = Strip::load().unwrap();
        assert_eq!(strip.runs(), 76);
        let width = |i: usize| strip.run(i).unwrap().len() / ROWS;
        assert_eq!(width(0), 20);
        assert_eq!(width(74), 215);
        assert_eq!(width(75), 215);
        for i in 0..76 {
            let run = strip.run(i).unwrap();
            let w = width(i);
            let row29 = run[29 * w..30 * w].iter().filter(|&&v| v != 0).count();
            if i == 74 {
                assert_eq!(row29, 119, "run 74's row 29");
            } else {
                assert_eq!(row29, 0, "run {i}'s row 29");
            }
        }
        // The last run per character wins: \x8f is run 74, \x99 run 75.
        assert_eq!(strip.glyph(0x8f), strip.run(74));
        assert_eq!(strip.glyph(0x99), strip.run(75));
        assert_eq!(strip.width(b' '), 16);
        assert_eq!(strip.glyph(b' '), None);
        // Row 29 keeps the raw value; the rows above are levels.
        let run = strip.run(74).unwrap();
        let col = (0..215).find(|&c| run[29 * 215 + c] != 0).unwrap();
        assert_eq!(strip.ink(0x8f, col, 29), run[29 * 215 + col]);
        assert_eq!(strip.byte(0x8f, col, 29) >> 6, 0);
        for row in 0..CONVERTED_ROWS {
            for c in 0..215 {
                assert_eq!(strip.ink(0x8f, c, row), run[row * 215 + c] & 3);
            }
        }
    }
}
