//! The seven texts and their level masks (spec §4.3).
//!
//! Adapted from the port (`SecondRealityRust`, `bins/secondreality/src/parts/alku.rs`):
//! the cards are its `CARDS`, drawn by `prt`/`prtc`; the batches are `draw_batch`'s strings,
//! written into `tbuf` by `text_into_tbuf` and shown by `fmaketext`'s XOR, at screen line
//! `TEXT_BASE_ROW + ty` and two pixels right.

use landscape::panorama::SHIPPED_PALETTE_ENTRIES;

use crate::font::{ADVANCE_GAP, CONVERTED_ROWS, Strip};

/// The original screen.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 400;
/// The band's first screen line; the band is lines 50–349, two lines per row.
pub const BAND_TOP_LINE: usize = 50;
/// A screen line's height in reference units (spec §4.1): line l is at
/// v = 0.6·(l − 50).
pub const LINE_UNITS: f32 = 0.6;
/// The text colours T₁, T₂, T₃ per channel, 6-bit: the release's grey palette
/// entries 1–3 ([`SHIPPED_PALETTE_ENTRIES`]).
pub const TEXT_LEVELS: [i32; 3] = {
    let e = SHIPPED_PALETTE_ENTRIES;
    [e[0].1[0] as i32, e[1].1[0] as i32, e[2].1[0] as i32]
};
/// Every string is centred on this column.
pub const CENTRE: u16 = 160;

/// One of the seven texts: a title card (0–2) or a batch of credits (0–3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Block {
    Card(u8),
    Batch(u8),
}

impl Block {
    /// The seven, in the order they are shown.
    pub const ALL: [Block; 7] = [
        Block::Card(0),
        Block::Card(1),
        Block::Card(2),
        Block::Batch(0),
        Block::Batch(1),
        Block::Batch(2),
        Block::Batch(3),
    ];

    /// The block's index into [`LINES`] and `Data`'s arrays: cards 0–2, batches 3–6.
    pub fn index(self) -> usize {
        match self {
            Block::Card(n) => {
                assert!(n < 3, "card {n}");
                usize::from(n)
            }
            Block::Batch(n) => {
                assert!(n < 4, "batch {n}");
                3 + usize::from(n)
            }
        }
    }
}

/// `fmaketext`: tbuf row `ty` is screen line `TEXT_BASE_ROW + ty` (`MAIN.C:361`).
pub const TEXT_BASE_ROW: u16 = 100;

/// Each block's lines: (x, screen line, string), the string centred on x.
pub const LINES: [&[(u16, u16, &[u8])]; 7] = [
    // `CARDS`, `MAIN.C:61-63`, `:68-69`, `:74-76`.
    &[
        (CENTRE, 120, b"A"),
        (CENTRE, 160, b"Future Crew"),
        (CENTRE, 200, b"Production"),
    ],
    &[
        (CENTRE, 160, b"First Presented"),
        (CENTRE, 200, b"at Assembly 93"),
    ],
    &[
        (CENTRE, 120, b"in"),
        (CENTRE, 160, b"\x8f"),
        (CENTRE, 179, b"\x99"),
    ],
    // `draw_batch`'s cases 0–3 (`MAIN.C:89-136`), line = 100 + ty.
    &[
        (CENTRE, TEXT_BASE_ROW + 50, b"Graphics"),
        (CENTRE, TEXT_BASE_ROW + 90, b"Marvel"),
        (CENTRE, TEXT_BASE_ROW + 130, b"Pixel"),
    ],
    &[
        (CENTRE, TEXT_BASE_ROW + 50, b"Music"),
        (CENTRE, TEXT_BASE_ROW + 90, b"Purple Motion"),
        (CENTRE, TEXT_BASE_ROW + 130, b"Skaven"),
    ],
    &[
        (CENTRE, TEXT_BASE_ROW + 30, b"Code"),
        (CENTRE, TEXT_BASE_ROW + 70, b"Psi"),
        (CENTRE, TEXT_BASE_ROW + 110, b"Trug"),
        (CENTRE, TEXT_BASE_ROW + 148, b"Wildfire"),
    ],
    &[
        (CENTRE, TEXT_BASE_ROW + 50, b"Additional Design"),
        (CENTRE, TEXT_BASE_ROW + 90, b"Abyss"),
        (CENTRE, TEXT_BASE_ROW + 130, b"Gore"),
    ],
];

/// The release's `prt` draws 29 rows (image `0x1d49`).
const PRT_ROWS: usize = CONVERTED_ROWS;
/// `text_into_tbuf` writes 32 rows per glyph (`MAIN.C:335`, `:428`); the strip's 30 hold
/// ink, rows 30 and 31 write zero.
const TBUF_GLYPH_ROWS: usize = 32;
/// `MAIN.C:45` `tbuf[186][352]`.
const TBUF_ROWS: usize = 186;
const TBUF_STRIDE: usize = 352;
/// `fmaketext` shows tbuf rows 1..=183 (`MAIN.C:352`).
const TEXT_ROWS: std::ops::Range<usize> = 1..184;
/// `fmaketext` shows tbuf column x − 2 at screen column x.
const BATCH_SHIFT: i32 = 2;

/// A glyph placed on the original screen: its ink origin (the glyph's top-left) at column
/// `x`, line `line`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    pub ch: u8,
    pub x: i32,
    pub line: i32,
}

/// The pen's start for a line: `prtc`'s `x − ⌊w/2⌋`, plus the batches' two-pixel shift.
fn left(strip: &Strip, block: Block, x: u16, text: &[u8]) -> i32 {
    let base = i32::from(x) - (strip.text_width(text) / 2) as i32;
    match block {
        Block::Card(_) => base,
        Block::Batch(_) => base + BATCH_SHIFT,
    }
}

/// The glyphs `block` draws, in drawing order; the blank and characters without ink are
/// left out.
pub fn glyphs(strip: &Strip, block: Block) -> Vec<Glyph> {
    let mut out = Vec::new();
    for &(x, line, text) in LINES[block.index()] {
        let mut pen = left(strip, block, x, text);
        for &ch in text {
            if strip.glyph(ch).is_some() {
                out.push(Glyph {
                    ch,
                    x: pen,
                    line: i32::from(line),
                });
            }
            pen += (strip.width(ch) + ADVANCE_GAP) as i32;
        }
    }
    out
}

/// Every character with ink the seven blocks use, ascending.
pub fn chars(strip: &Strip) -> Vec<u8> {
    let mut used = [false; 256];
    for lines in LINES {
        for &(_, _, text) in lines {
            for &ch in text {
                used[usize::from(ch)] |= strip.glyph(ch).is_some();
            }
        }
    }
    (0..=255u8).filter(|&ch| used[usize::from(ch)]).collect()
}

/// `block`'s level mask: [`WIDTH`] × [`HEIGHT`] bytes, row-major, each 0–3, the port's
/// `.idx >> 6` wherever the block is on screen.
///
/// - Cards OR each glyph's bytes into the screen over [`PRT_ROWS`] rows (`prt`).
/// - Batches overwrite 32 rows of `tbuf` per glyph, flat-addressed with its 352-byte stride
///   (`text_into_tbuf`), and the screen shows tbuf (row y, column x − 2) at line 100 + y,
///   column x, for rows 1–183 (`fmaketext`).
pub fn mask(strip: &Strip, block: Block) -> Vec<u8> {
    let mut screen = vec![0u8; WIDTH * HEIGHT];
    match block {
        Block::Card(_) => {
            for &(x, y, text) in LINES[block.index()] {
                let mut pen = left(strip, block, x, text);
                for &ch in text {
                    let width = strip.width(ch);
                    for column in 0..width {
                        let sx = pen + column as i32;
                        if !(0..WIDTH as i32).contains(&sx) {
                            continue;
                        }
                        for row in 0..PRT_ROWS {
                            let line = usize::from(y) + row;
                            if line < HEIGHT {
                                screen[line * WIDTH + sx as usize] |= strip.byte(ch, column, row);
                            }
                        }
                    }
                    pen += (width + ADVANCE_GAP) as i32;
                }
            }
        }
        Block::Batch(_) => {
            let mut tbuf = vec![0u8; TBUF_ROWS * TBUF_STRIDE];
            for &(x, line, text) in LINES[block.index()] {
                let ty = usize::from(line - TEXT_BASE_ROW);
                let half = strip.text_width(text) / 2;
                let mut pen = usize::from(x);
                for &ch in text {
                    let width = strip.width(ch);
                    for column in 0..width {
                        for row in 0..TBUF_GLYPH_ROWS {
                            let at =
                                ((ty + row) * TBUF_STRIDE + pen + column) as isize - half as isize;
                            if let Some(slot) =
                                usize::try_from(at).ok().and_then(|a| tbuf.get_mut(a))
                            {
                                *slot = strip.byte(ch, column, row);
                            }
                        }
                    }
                    pen += width + ADVANCE_GAP;
                }
            }
            for y in TEXT_ROWS {
                let line = usize::from(TEXT_BASE_ROW) + y;
                for x in 0..WIDTH {
                    let at = (y * TBUF_STRIDE) as isize + x as isize - BATCH_SHIFT as isize;
                    let byte = usize::try_from(at).ok().and_then(|a| tbuf.get(a)).copied();
                    screen[line * WIDTH + x] = byte.unwrap_or(0);
                }
            }
        }
    }
    screen.iter_mut().for_each(|b| *b >>= 6);
    screen
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// A mask's block, level 1/2/3 counts, lines, columns and SHA-256.
    type Expected = (Block, [usize; 3], [usize; 2], [usize; 2], &'static str);

    const MASKS: [Expected; 7] = [
        (
            Block::Card(0),
            [230, 243, 1122],
            [120, 213],
            [74, 244],
            "a64805385d0beb25e8dbb56d2561024f56d2252669a7f329ebeebaf0e3ee4ce7",
        ),
        (
            Block::Card(1),
            [353, 385, 1334],
            [160, 217],
            [52, 266],
            "3f5dfffa51f22253494e3d5c32714516ffd21c57e8499db1f39ef6b3b22ed9a8",
        ),
        (
            Block::Card(2),
            [462, 327, 3382],
            [121, 199],
            [52, 266],
            "e594e03530f1592510525cedb50939b44818f82b8deed61ea3ed38ecdea270c8",
        ),
        (
            Block::Batch(0),
            [212, 243, 1023],
            [150, 243],
            [105, 216],
            "d6e4028f061022ae77a8dbd499300155c242c7f9fac9d5cbc45fdd24b5d64f6f",
        ),
        (
            Block::Batch(1),
            [269, 289, 1317],
            [150, 243],
            [70, 252],
            "bdd93cf7358c391a06ac6cbd80e8891c4ba5fb79d7f46636be0bb76cb0cc8ffe",
        ),
        (
            Block::Batch(2),
            [221, 230, 1048],
            [130, 261],
            [108, 214],
            "7e7be043241516955e285b322f4c1ca3f9155af3e36b23497247d6f229ab4353",
        ),
        (
            Block::Batch(3),
            [343, 359, 1366],
            [150, 243],
            [42, 279],
            "eddb217b30974a85e87385e9cc53e1de8cd1db22555b7137c7637852aa50583a",
        ),
    ];

    #[test]
    fn the_masks_are_the_ports() {
        let strip = Strip::load().unwrap();
        for (block, levels, lines, columns, sha) in MASKS {
            let mask = mask(&strip, block);
            assert_eq!(mask.len(), WIDTH * HEIGHT);
            let count = |k: u8| mask.iter().filter(|&&v| v == k).count();
            assert_eq!([count(1), count(2), count(3)], levels, "{block:?}'s levels");
            let inked: Vec<(usize, usize)> = (0..WIDTH * HEIGHT)
                .filter(|&i| mask[i] != 0)
                .map(|i| (i % WIDTH, i / WIDTH))
                .collect();
            let span = |f: fn(&(usize, usize)) -> usize| {
                [
                    inked.iter().map(f).min().unwrap(),
                    inked.iter().map(f).max().unwrap(),
                ]
            };
            assert_eq!(span(|p| p.1), lines, "{block:?}'s lines");
            assert_eq!(span(|p| p.0), columns, "{block:?}'s columns");
            let hex: String = Sha256::digest(&mask)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(hex, sha, "{block:?}'s SHA-256");
        }
    }

    #[test]
    fn the_glyphs_are_the_masks_placements() {
        let strip = Strip::load().unwrap();
        for block in Block::ALL {
            let mask = mask(&strip, block);
            let mut drawn = vec![0u8; WIDTH * HEIGHT];
            let rows = match block {
                Block::Card(_) => PRT_ROWS,
                Block::Batch(_) => crate::font::ROWS,
            };
            for g in glyphs(&strip, block) {
                for row in 0..rows {
                    for column in 0..strip.width(g.ch) {
                        let (x, y) = (g.x + column as i32, g.line + row as i32);
                        assert!((0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y));
                        drawn[y as usize * WIDTH + x as usize] |=
                            strip.byte(g.ch, column, row) >> 6;
                    }
                }
            }
            assert_eq!(drawn, mask, "{block:?}");
        }
    }
}
