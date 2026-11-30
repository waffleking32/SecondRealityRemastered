//! Classic's index raster (spec §4.2, §4.3).
//!
//! Original mode is the port's `Coman::render` + `docol` + `docopy` +
//! `compose` (`SecondRealityRust/bins/secondreality/src/parts/coman.rs`),
//! rendered from a zeroed buffer: per column the march into a column array,
//! then the copy shifted by `startrise`. Extended grids (ruling SF6) march
//! the extra columns the same way and the extra rows below by a second,
//! lower-starting march.

use srr_core::Framing;

use crate::march::{FIRST_RAY_DIR, WRAPPED, dirs, march, wflip};
use crate::replay::Shot;
use crate::tables::Waves;

/// The reference frame in units: 320 × 240, a row 1.2 units tall.
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;
const ROW_UNITS: f64 = 1.2;
/// A cell is one original column: 2 units wide.
const CELL_W: f64 = 2.0;
/// Centred on (160, row 100).
const CENTRE_X: f64 = 160.0;
const CENTRE_ROW: f64 = 100.0;
/// Edges within this of a whole cell count as whole.
const EPS: f64 = 1e-9;

/// The original march's start row (`b = ... + 199*160`).
const FIRST_ROW: usize = 199;
/// `docopy`: vbuf row R shows on screen row `R + 10 + startrise`.
const COPY_OFFSET: i32 = 10;
/// The picture's top row at `sr = 0` (`docopy`'s copy destination row 70);
/// `sr = 130` puts it at the bottom edge.
const TOP_ROW: i32 = 70;
const SINK_ROWS: i32 = 130;
/// `horizony = 70`, less one: the slope row of `firstraydir`.
const HORIZON: i32 = 69;
/// The ray slope a row: `2560/65536` height units a step.
const SLOPE: i32 = 2560;
/// The column x of cell a is `a − 80`.
const CENTRE_COLUMN: i32 = 80;
/// `docopy` copies vbuf rows 60..199. The march never paints above row 60
/// (its top is 72), so reading rows `0..=R_max` is the same copy.
pub const COPY_FIRST_ROW: usize = 60;

/// The original screen's cells: 160 columns by 200 rows.
const ORIGINAL_COLS: i32 = 160;
const ORIGINAL_ROWS: i32 = 200;
/// The entry a wrapped cell outside the original region takes: smooth's
/// `min((v + 256)/2, 127)` (ruling SF7).
const CLAMPED: u8 = 127;

/// A rectangle of reference cells: columns `a0..a0 + cols` (2 units wide)
/// by rows `row0..row0 + rows` of the 200-line screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub a0: i32,
    pub row0: i32,
    pub cols: u32,
    pub rows: u32,
}

impl Grid {
    /// The original 320×200 screen: 160 columns of 2 pixels by 200 rows.
    pub const ORIGINAL: Grid = Grid {
        a0: 0,
        row0: 0,
        cols: 160,
        rows: 200,
    };

    /// The smallest whole-cell rectangle covering `framing` under
    /// `fit_inside(320, 240)`, centred on (160, row 100).
    pub fn for_framing(framing: &Framing) -> Grid {
        let (w, h) = framing.fit_inside(REF_W, REF_H);
        let (half_x, half_rows) = (w / 2.0, h / 2.0 / ROW_UNITS);
        let a0 = ((CENTRE_X - half_x) / CELL_W + EPS).floor() as i32;
        let a1 = ((CENTRE_X + half_x) / CELL_W - EPS).ceil() as i32;
        let row0 = (CENTRE_ROW - half_rows + EPS).floor() as i32;
        let row1 = (CENTRE_ROW + half_rows - EPS).ceil() as i32;
        Grid {
            a0,
            row0,
            cols: (a1 - a0) as u32,
            rows: (row1 - row0) as u32,
        }
    }

    /// At most `max_side` cells a side, as a grid texture must be: the middle
    /// columns and the bottom rows. `fs_classic` repeats the edge cells
    /// beyond. The rows cut from the top lie far above the picture, black as
    /// the top row kept, and the bottom edge, which anchors the rise, stays.
    /// Only frames taller than about 1:60 or wider than about 136:1 lose
    /// cells.
    pub fn within(self, max_side: u32) -> Grid {
        let cols = self.cols.min(max_side);
        let rows = self.rows.min(max_side);
        Grid {
            a0: self.a0 + ((self.cols - cols) / 2) as i32,
            row0: self.row0 + (self.rows - rows) as i32,
            cols,
            rows,
        }
    }

    /// The bottom edge in 200-line rows.
    pub fn bottom(&self) -> i32 {
        self.row0 + self.rows as i32
    }
}

/// The rise's shift in rows, anchored to the bottom edge (ruling SF2):
/// `sr·(bottom − 70)/130`, integer.
pub fn shift(sr: i32, bottom: i32) -> i32 {
    sr * (bottom - TOP_ROW) / SINK_ROWS
}

/// `docol`'s `& 0xFFFE` on a cursor or a direction.
fn even(v: i32) -> u16 {
    (v as u16) & 0xFFFE
}

/// Classic's cells for `shot` over `grid`: `cols × rows` palette indices,
/// row-major. Cell (a, s) is `col[a][s − 10 − shift]` when that vbuf row is
/// in `0..=R_max`, else 0; a wrapped cell outside the original 160 × 200
/// region is 127 instead (ruling SF7).
pub fn classic(waves: &Waves, shot: &Shot, grid: &Grid) -> Vec<u8> {
    let bottom = grid.bottom();
    // The vbuf rows the grid's last row needs at shift 0.
    let r_max = (bottom - COPY_OFFSET - 1).max(FIRST_ROW as i32) as usize;
    let lower_dir = wflip((-(r_max as i32 - HORIZON) * SLOPE) as u32);
    let shift = shift(shot.sr, bottom);
    let (cols, rows) = (grid.cols as usize, grid.rows as usize);
    let (si, di) = (even(shot.xw), even(shot.yw));
    let mut out = vec![0u8; cols * rows];
    let mut col = vec![0u8; r_max + 1];
    for i in 0..cols {
        let (xa, ya) = dirs(shot.r, grid.a0 + i as i32 - CENTRE_COLUMN);
        let (xs, ys) = (even(xa), even(ya));
        col.fill(0);
        march(&mut col, waves, si, di, xs, ys, FIRST_ROW, FIRST_RAY_DIR, 0);
        debug_assert!(
            col[..COPY_FIRST_ROW].iter().all(|&c| c & !WRAPPED == 0),
            "shot {} column {i} paints above row {COPY_FIRST_ROW}",
            shot.k
        );
        if r_max > FIRST_ROW {
            march(
                &mut col,
                waves,
                si,
                di,
                xs,
                ys,
                r_max,
                lower_dir,
                FIRST_ROW + 1,
            );
        }
        let a = grid.a0 + i as i32;
        for j in 0..rows {
            let vr = grid.row0 + j as i32 - COPY_OFFSET - shift;
            if (0..=r_max as i32).contains(&vr) {
                let c = col[vr as usize];
                let s = grid.row0 + j as i32;
                let inside = (0..ORIGINAL_COLS).contains(&a) && (0..ORIGINAL_ROWS).contains(&s);
                // Ruling SF7: the crest wraps inside the original region
                // (SF3) and clamps to the last entry outside it, as smooth.
                out[j * cols + i] = if c & WRAPPED == 0 {
                    c
                } else if inside {
                    c & !WRAPPED
                } else {
                    CLAMPED
                };
            }
        }
    }
    out
}

/// The 320-pixel frame: each cell doubled horizontally (the port's
/// `compose` of `docopy`'s plane pairs).
pub fn to_320(cells: &[u8], grid: &Grid) -> Vec<u8> {
    assert_eq!(cells.len(), grid.cols as usize * grid.rows as usize);
    cells.iter().flat_map(|&c| [c, c]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::{RISE_FIRST, Shot, replay, shown, tick};
    use crate::tables::Waves;
    use sha2::{Digest, Sha256};
    use srr_core::Framing;
    use std::sync::OnceLock;

    fn waves() -> &'static Waves {
        static W: OnceLock<Waves> = OnceLock::new();
        W.get_or_init(Waves::load)
    }

    fn shots() -> &'static [Shot] {
        static S: OnceLock<Vec<Shot>> = OnceLock::new();
        S.get_or_init(replay)
    }

    fn grid(width: u32, height: u32) -> Grid {
        Grid::for_framing(&Framing { width, height })
    }

    fn cells(k: usize, grid: &Grid) -> Vec<u8> {
        classic(waves(), &shots()[k], grid)
    }

    /// The cells of the original 160 × 200 region of `grid`.
    fn original_region(cells: &[u8], grid: &Grid) -> Vec<u8> {
        let mut out = Vec::with_capacity(160 * 200);
        for s in 0..200 {
            let row = (s - grid.row0) as usize * grid.cols as usize;
            let a = (-grid.a0) as usize;
            out.extend_from_slice(&cells[row + a..row + a + 160]);
        }
        out
    }

    #[test]
    fn classic_frames_hash_to_the_ports() {
        for (t, want) in [
            (
                0,
                "4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74",
            ),
            (
                1948,
                "4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74",
            ),
            (
                48,
                "190c8f8a6cfc444256143540674c33e7edf7974b9f97921c4cc6c240f4178e8c",
            ),
            (
                164,
                "0a134ddc32c3d2aa4764ae459df84e6f0908223d3aa5ffd35723f92ceb796125",
            ),
            (
                500,
                "1fbea10758f6d376946eb3dd6b57a03a248cda0ddb07dfbddf82545ce2658827",
            ),
            (
                1046,
                "09aa67b31b9c94375f0de5063cc571b171090b275b2253ba2da51e0100b1a9cb",
            ),
            (
                1838,
                "d35e9ae7719b1a8478730a8e2faf837a1205d942c672a8023d1cc082933c3617",
            ),
            (
                1947,
                "9039d2859d76780c663044e88f0ab02a2432710286b8817bb21dab2f952d3cd7",
            ),
        ] {
            let g = Grid::ORIGINAL;
            let c = match shown(t) {
                Some(k) => cells(k, &g),
                None => vec![0; 160 * 200],
            };
            let frame = to_320(&c, &g);
            assert_eq!(frame.len(), 64_000);
            let hex: String = Sha256::digest(&frame)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(hex, want, "tick {t}");
        }
    }

    #[test]
    fn the_crest_wraps_to_black() {
        let count = |k: usize| {
            let frame = to_320(&cells(k, &Grid::ORIGINAL), &Grid::ORIGINAL);
            frame.iter().filter(|&&i| i == 1 || i == 2).count()
        };
        assert_eq!(shown(1046), Some(521));
        assert_eq!(count(521), 96);
        assert_eq!(count(500), 0);
    }

    #[test]
    fn the_wrap_stays_inside_the_original_region() {
        // Ruling SF7: outside the original 160 × 200 cells the crest clamps
        // to entry 127 instead of wrapping to the dark entries.
        for g in [grid(180, 320), grid(320, 180)] {
            let mut clamped = 0;
            for k in [507, 520, 521, 522, 523] {
                let c = cells(k, &g);
                for (n, &index) in c.iter().enumerate() {
                    let a = g.a0 + (n % g.cols as usize) as i32;
                    let s = g.row0 + (n / g.cols as usize) as i32;
                    let inside = (0..160).contains(&a) && (0..200).contains(&s);
                    if !inside {
                        assert!(
                            !(1..=13).contains(&index),
                            "{g:?} picture {k} cell ({a}, {s}): {index}"
                        );
                        clamped += usize::from(index == 127);
                    }
                }
            }
            assert!(clamped > 0 || g == grid(320, 180), "{g:?}");
        }
    }

    #[test]
    fn the_march_never_paints_above_row_60() {
        // Every shot, every column of the widest grid (x −107..=106).
        let wide = grid(320, 180);
        let mut top = FIRST_ROW;
        let mut col = vec![0u8; FIRST_ROW + 1];
        for shot in shots() {
            let (si, di) = (even(shot.xw), even(shot.yw));
            for a in wide.a0..wide.a0 + wide.cols as i32 {
                let (xa, ya) = dirs(shot.r, a - CENTRE_COLUMN);
                col.fill(0);
                march(
                    &mut col,
                    waves(),
                    si,
                    di,
                    even(xa),
                    even(ya),
                    FIRST_ROW,
                    FIRST_RAY_DIR,
                    0,
                );
                if let Some(r) = col.iter().position(|&c| c & !WRAPPED != 0) {
                    top = top.min(r);
                }
            }
        }
        assert!(top >= COPY_FIRST_ROW, "top painted row {top}");
        // Spec §1: the highest painted row is 72, in the extra columns too.
        assert_eq!(top, 72);
    }

    #[test]
    fn grids_cover_the_output() {
        let g = |a0, row0, cols, rows| Grid {
            a0,
            row0,
            cols,
            rows,
        };
        assert_eq!(grid(320, 180), g(-27, 0, 214, 200));
        assert_eq!(grid(180, 320), g(0, -138, 160, 476));
        assert_eq!(grid(1600, 1200), Grid::ORIGINAL);
        assert_eq!(grid(320, 240), Grid::ORIGINAL);
        assert_eq!(Grid::ORIGINAL.bottom(), 200);
        assert_eq!(grid(180, 320).bottom(), 338);
        let tall = grid(180, 320);
        assert_eq!(tall.within(476), tall);
        assert_eq!(tall.within(400), g(0, -62, 160, 400));
        assert_eq!(tall.within(100), g(30, 238, 100, 100));
        assert_eq!(tall.within(100).bottom(), tall.bottom());
        assert_eq!(
            (shift(130, 200), shift(130, 338), shift(1, 338)),
            (130, 268, 2)
        );
    }

    #[test]
    fn extended_grids_keep_the_original_region() {
        for (g, ticks) in [
            (grid(320, 180), &[500, 1046, 1900][..]),
            (grid(180, 320), &[500, 1046][..]),
        ] {
            for &t in ticks {
                let k = shown(t).unwrap();
                let original = cells(k, &Grid::ORIGINAL);
                let extended = cells(k, &g);
                assert_eq!(extended.len(), g.cols as usize * g.rows as usize);
                assert!(original_region(&extended, &g) == original, "{g:?} tick {t}");
            }
        }
    }

    #[test]
    fn recomposed_rise_and_sink() {
        let any = |k: usize, g: &Grid| cells(k, g).iter().any(|&c| c != 0);
        let first_ink = |g: &Grid| (0..).find(|&k| any(k, g)).unwrap();
        let black_from = |g: &Grid| (RISE_FIRST..).find(|&k| !any(k, g)).unwrap();
        let (original, wide, tall) = (Grid::ORIGINAL, grid(320, 180), grid(180, 320));
        // Picture k is first shown at tick(k + 1).
        let on = |k: usize| (k, tick(k + 1));
        assert_eq!(on(first_ink(&tall)), (19, 42));
        assert_eq!(on(first_ink(&original)), (22, 48));
        assert_eq!(on(black_from(&original)), (972, 1948));
        assert_eq!(on(black_from(&wide)), (973, 1950));
        assert_eq!(on(black_from(&tall)), (977, 1958));
        let c = cells(shown(500).unwrap(), &tall);
        for s in 101..=337 {
            let row = (s - tall.row0) as usize * tall.cols as usize;
            assert!(
                c[row..row + tall.cols as usize].iter().all(|&i| i != 0),
                "row {s}"
            );
        }
    }
}
