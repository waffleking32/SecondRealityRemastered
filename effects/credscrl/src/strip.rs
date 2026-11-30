//! The glyph-run scan both parts' `init` runs over their font raster (spec §4.1).
//!
//! Adapted from the port (`SecondRealityRust`, `bins/secondreality/src/parts/cred.rs`:
//! `scan_metrics`, `scan_rows`; `parts/endscrl.rs`: `Strip::scan`), which follow
//! `CREDITS/MAIN.C:250-271` and the shipped `ENDSCRL.EXE`'s `init` (`0x16e1-0x17ae`,
//! `ENDSCRL/MAIN.C:103-124` at the image's bounds). The two sources run the same loop with
//! their own stride, row count and blank, so one function serves both.

/// `fonap` and `fonaw` (`MAIN.C:33-34` in both parts): per character, the column its ink run
/// starts at and the run's width. A character the order does not name keeps (0, 0), as the
/// static tables do.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Metrics {
    pub fonap: [usize; 256],
    pub fonaw: [usize; 256],
}

use crate::cred::FONT_ROWS;
use crate::image::{CRED_FONT_WIDTH, ENDSCRL_FONT_ROWS, ENDSCRL_FONT_WIDTH};

/// The blank's character: `fonap[32]`, `fonaw[32]`.
pub const BLANK: u8 = b' ';

/// The gap `prt` leaves after each glyph (`CREDITS/MAIN.C:232`, `ENDSCRL/MAIN.C:73`'s width
/// sum): the pen advances `fonaw[ch] + 2`.
pub const ADVANCE_GAP: usize = 2;

/// What a part's scan reads: its raster's stride in columns, the rows it looks at, and the
/// blank's `(fonap[32], fonaw[32])`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scan {
    pub stride: usize,
    pub rows: usize,
    pub blank: (usize, usize),
}

/// CRED's scan: the 1,500-column raster (`mov dx,05dch`), its `FONAY` 32 rows (the image links
/// 40) and the blank `fonap[32] = 1500-32`, `fonaw[32] = 8` (`MAIN.C:270-271`).
pub const CRED_SCAN: Scan = Scan {
    stride: CRED_FONT_WIDTH,
    rows: FONT_ROWS,
    blank: (1468, 8),
};

/// ENDSCRL's scan: the release's 1,550-column raster (`mov dx,060eh`), its 25 scanned rows
/// (`cmp word [bp-4],19h`) and the blank (1530, 16) (`mov word [43a8h],05fah`,
/// `mov word [45a8h],10h`).
pub const ENDSCRL_SCAN: Scan = Scan {
    stride: ENDSCRL_FONT_WIDTH,
    rows: ENDSCRL_FONT_ROWS,
    blank: (1530, 16),
};

/// The scan (`for(x=0;x<1500 && *fonaorder;)`) of `raster` as `how` says: while columns and
/// `order` characters remain, blank columns are skipped and the next run of inked ones becomes
/// the next character's. A column is inked when any of its first `rows` rows is non-zero. The
/// blank is written last, so it wins over any run the order gives it.
///
/// The loop is the sources' own: a character reached with columns left but no ink after them
/// gets (`stride`, 0). The port's CRED `scan_rows` breaks there instead and leaves (0, 0); the
/// shipped rasters have a run for every character, so the two agree on them.
pub fn scan(raster: &[u8], how: Scan, order: &[u8]) -> Metrics {
    let Scan {
        stride,
        rows,
        blank,
    } = how;
    assert!(
        raster.len() >= stride * rows,
        "a {stride} x {rows} scan of a {}-byte raster",
        raster.len()
    );
    let inked = |x: usize| (0..rows).any(|y| raster[y * stride + x] != 0);
    let mut metrics = Metrics {
        fonap: [0; 256],
        fonaw: [0; 256],
    };
    let mut x = 0;
    let mut next = order.iter();
    while x < stride {
        let Some(&ch) = next.next() else {
            break;
        };
        while x < stride && !inked(x) {
            x += 1;
        }
        let start = x;
        while x < stride && inked(x) {
            x += 1;
        }
        metrics.fonap[usize::from(ch)] = start;
        metrics.fonaw[usize::from(ch)] = x - start;
    }
    metrics.fonap[usize::from(BLANK)] = blank.0;
    metrics.fonaw[usize::from(BLANK)] = blank.1;
    metrics
}

impl Metrics {
    /// `(fonap[ch], fonaw[ch])`.
    pub fn of(&self, ch: u8) -> (usize, usize) {
        (self.fonap[usize::from(ch)], self.fonaw[usize::from(ch)])
    }

    /// The pen's advance over `text`, `Σ (fonaw[ch] + 2)`: `prtc`'s width (`CREDITS/MAIN.C:240`)
    /// and ENDSCRL's `tstart` sum (`MAIN.C:72`).
    pub fn line_width(&self, text: &[u8]) -> usize {
        text.iter()
            .map(|&ch| self.fonaw[usize::from(ch)] + ADVANCE_GAP)
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image;

    fn cred(rows: usize) -> (image::CredImage, Metrics) {
        let image = image::cred().unwrap();
        let metrics = scan(&image.font, Scan { rows, ..CRED_SCAN }, &image.order);
        (image, metrics)
    }

    /// A scan of an 8-column test raster's first `rows` rows, the blank (6, 4).
    fn tiny(rows: usize) -> Scan {
        Scan {
            stride: 8,
            rows,
            blank: (6, 4),
        }
    }

    #[test]
    fn cred_metrics() {
        // Port `cred.rs` tests `the_metrics_are_the_runs_the_strip_itself_holds` and
        // `the_eight_rows_the_routine_never_reads_do_not_move_a_run`.
        let (image, metrics) = cred(CRED_SCAN.rows);
        assert_eq!(image.order.len(), 47);
        let widths: Vec<usize> = image.order.iter().map(|&ch| metrics.of(ch).1).collect();
        assert!(widths.iter().all(|w| *w > 0), "one run per character");
        assert_eq!(
            widths.iter().sum::<usize>(),
            447,
            "the strip's inked columns"
        );
        assert_eq!(
            (widths.iter().min(), widths.iter().max()),
            (Some(&2), Some(&11))
        );
        let (dash, dash_width) = metrics.of(b'-');
        assert_eq!(dash + dash_width - 1, 557, "the last inked column");
        assert_eq!(metrics.of(b'A'), (7, 11));
        assert_eq!(metrics.of(b'G'), (79, 11), "the seventh run");
        assert_eq!(metrics.of(b'I').1, 2);
        assert_eq!(metrics.of(b'"').1, 3);
        assert_eq!(metrics.of(BLANK), (1468, 8));
        assert_eq!(metrics.of(b'z'), (0, 0));
        // Every run starts on ink; the 40-row array scans the same as the 32 rows read.
        let Scan { stride, rows, .. } = CRED_SCAN;
        for &ch in &image.order {
            let x = metrics.of(ch).0;
            assert!((0..rows).any(|y| image.font[y * stride + x] != 0));
        }
        assert_eq!(cred(40).1, metrics);
    }

    #[test]
    fn endscrl_metrics() {
        // Port `endscrl.rs` test `the_strip_and_its_order_are_read_from_the_image`.
        let image = image::endscrl().unwrap();
        let metrics = scan(&image.raster, ENDSCRL_SCAN, &image.order);
        let Scan { stride, rows, .. } = ENDSCRL_SCAN;
        assert_eq!(metrics.of(b'A'), (1, 20), "the first run");
        assert_eq!(
            metrics.of(0x8f),
            (942, 3),
            "the second \\x8f overwrites the first"
        );
        assert_eq!(
            [b'Z', 0x84, 0x94, b'Y', b'/', b'&'].map(|ch| metrics.of(ch)),
            [
                (1012, 16),
                (1029, 13),
                (1043, 11),
                (1055, 17),
                (1073, 14),
                (1088, 13)
            ]
        );
        let widths: Vec<usize> = image.order.iter().map(|&ch| metrics.of(ch).1).collect();
        assert!(widths.iter().all(|w| *w > 0), "one run per character");
        assert_eq!(
            (widths.iter().min(), widths.iter().max()),
            (Some(&3), Some(&25))
        );
        assert_eq!(metrics.of(BLANK), (1530, 16));
        assert!(
            (0..rows).all(|y| image.raster[y * stride + 1530..][..16]
                .iter()
                .all(|v| *v == 0)),
            "the blank's columns hold no ink"
        );
        for absent in [b'"', b'%', b'\t', b'[', b'\n', b'\r', 0] {
            assert_eq!(metrics.of(absent), (0, 0), "{absent:#x}");
        }
    }

    #[test]
    fn the_caption_widths_are_prtcs() {
        // Port `cred.rs` test `the_credit_text_is_centred_by_the_strips_own_metrics`.
        let (image, metrics) = cred(CRED_SCAN.rows);
        let widths: Vec<usize> = image.captions[0]
            .iter()
            .map(|line| metrics.line_width(line))
            .collect();
        assert_eq!(widths, [205, 166, 170]);
        assert_eq!(160 - widths[0] / 2, 58, "`prtc`'s first column");
        let widest = image
            .captions
            .iter()
            .flatten()
            .max_by_key(|line| metrics.line_width(line))
            .unwrap();
        assert_eq!(metrics.line_width(widest), 244);
        assert_eq!(widest, b"MUSIC - PURPLE MOTION");
        assert_eq!(metrics.line_width(b""), 0, "an empty line");
    }

    #[test]
    fn the_scan_skips_blanks_takes_runs_and_writes_the_blank_last() {
        // Two rows of eight: runs at 1..3 and 5..6 (the second inked only in row 1).
        let raster = [0, 1, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0, 0];
        let metrics = scan(&raster, tiny(2), b"ab c");
        assert_eq!(metrics.of(b'a'), (1, 2));
        assert_eq!(metrics.of(b'b'), (5, 1));
        assert_eq!(
            metrics.of(BLANK),
            (6, 4),
            "the blank wins over the order's run"
        );
        assert_eq!(metrics.of(b'c'), (0, 0), "the stride ran out first");
        assert_eq!(metrics.of(b'd'), (0, 0), "not in the order");
        // Over row 0 alone the second run is gone: `b` reaches the stride with no ink.
        let metrics = scan(&raster, tiny(1), b"ab");
        assert_eq!(metrics.of(b'b'), (8, 0));
        // The order ends first.
        let metrics = scan(&raster, tiny(2), b"a");
        assert_eq!(metrics.of(b'b'), (0, 0));
    }
}
