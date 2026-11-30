//! The screen's cells and the tiles (spec §4.3). The reference frame is the
//! 4:3 frame, 320 × 240 units, fitted inside the output and centred: column
//! `c` spans `[c, c + 1)` and scanline `q` spans `[0.6q, 0.6q + 0.6)`.

use srr_core::Framing;

pub(crate) const REF_W: f64 = 320.0;
pub(crate) const REF_H: f64 = 240.0;
/// A scanline's height in reference units (400 scanlines in 240).
pub const SCANLINE: f64 = 0.6;
/// The comparison tolerance of the grid's edges.
const EPSILON: f64 = 1e-9;
/// `D` at `z = 255`: `150 + 4 * 255`, the farthest star's divisor.
const FAR_D: f64 = 1170.0;
/// The tile period in x and y.
const PERIOD: f64 = 1024.0;
/// The tiles' bound, so the `i32` products stay below 2^31.
const MAX_TILES: i32 = 8;

/// The cells (1 column × 1 scanline) covering the output: columns
/// `c0 … c0 + cols - 1`, scanlines `q0 … q0 + rows - 1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub c0: i32,
    pub q0: i32,
    pub cols: u32,
    pub rows: u32,
}

/// The output's extent in reference units: (left, top, right, bottom).
pub(crate) fn extent(frame: &Framing) -> (f64, f64, f64, f64) {
    let (w, h) = frame.fit_inside(REF_W, REF_H);
    let (cx, cy) = (REF_W / 2.0, REF_H / 2.0);
    (cx - w / 2.0, cy - h / 2.0, cx + w / 2.0, cy + h / 2.0)
}

impl Grid {
    /// The original 320 × 400.
    pub const ORIGINAL: Grid = Grid {
        c0: 0,
        q0: 0,
        cols: 320,
        rows: 400,
    };

    pub fn for_framing(frame: &Framing) -> Grid {
        let (left, top, right, bottom) = extent(frame);
        let c0 = (left + EPSILON).floor() as i32;
        let c1 = (right - EPSILON).ceil() as i32;
        let q0 = (top / SCANLINE + EPSILON).floor() as i32;
        let q1 = (bottom / SCANLINE - EPSILON).ceil() as i32;
        Grid {
            c0,
            q0,
            cols: (c1 - c0).max(0) as u32,
            rows: (q1 - q0).max(0) as u32,
        }
    }

    /// The middle `max_side × max_side` cells at most: a grid texture may be
    /// no larger, and `fs_composite` shows cells outside the grid black. Only
    /// frames taller than about 1:30 or wider than about 68:1 lose cells.
    pub fn within(self, max_side: u32) -> Grid {
        let cut = |start: i32, len: u32| {
            let kept = len.min(max_side);
            (start + ((len - kept) / 2) as i32, kept)
        };
        let (c0, cols) = cut(self.c0, self.cols);
        let (q0, rows) = cut(self.q0, self.rows);
        Grid { c0, q0, cols, rows }
    }

    /// The cell's index, row-major, if the grid holds it.
    pub fn cell(&self, col: i32, q: i32) -> Option<usize> {
        let (c, r) = (col - self.c0, q - self.q0);
        (c >= 0 && r >= 0 && (c as u32) < self.cols && (r as u32) < self.rows)
            .then(|| r as usize * self.cols as usize + c as usize)
    }
}

/// `(A, B)`: star `(x, y)` is also drawn at `(x + 1024a, y - 1024b)` for
/// `a ∈ [-A, A]` and `b ∈ [0, B]`, enough for the farthest star to cover the
/// output; clamped to 0..=8.
pub fn tiles(frame: &Framing) -> (i32, i32) {
    let (left, top, right, _) = extent(frame);
    let hw = (right - left) / 2.0;
    let rho_top = top / SCANLINE / 2.0;
    let count = |reach: f64| (((reach - PERIOD / 2.0) / PERIOD).ceil() as i32).clamp(0, MAX_TILES);
    (
        count(hw * FAR_D / 288.0),
        count((100.0 - rho_top) * FAR_D / 216.0),
    )
}

/// The original region: columns 0-319 and scanlines 0-399.
pub fn in_original(col: i32, q: i32) -> bool {
    (0..320).contains(&col) && (0..400).contains(&q)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn framing(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    #[test]
    fn grids_and_tiles() {
        assert_eq!(
            Grid::for_framing(&framing(320, 180)),
            Grid {
                c0: -54,
                q0: 0,
                cols: 428,
                rows: 400
            }
        );
        assert_eq!(
            Grid::for_framing(&framing(180, 320)),
            Grid {
                c0: 0,
                q0: -275,
                cols: 320,
                rows: 950
            }
        );
        assert_eq!(Grid::for_framing(&framing(320, 240)), Grid::ORIGINAL);
        assert_eq!(Grid::for_framing(&framing(1600, 1200)), Grid::ORIGINAL);
        for (w, h) in [(320, 180), (180, 320), (320, 240), (1600, 1200)] {
            assert_eq!(tiles(&framing(w, h)), (1, 1), "{w}x{h}");
        }
        let tall = Grid::for_framing(&framing(180, 320));
        assert_eq!(tall.within(950), tall);
        assert_eq!(
            tall.within(900),
            Grid {
                c0: 0,
                q0: -250,
                cols: 320,
                rows: 900
            }
        );
        assert_eq!(tall.within(100).c0, 110);
        // Very wide or tall outputs clamp at 8.
        assert_eq!(tiles(&framing(100_000, 10)).0, 8);
        assert_eq!(tiles(&framing(10, 100_000)).1, 8);

        assert!(in_original(0, 0) && in_original(319, 399));
        assert!(!in_original(-1, 0) && !in_original(320, 0));
        assert!(!in_original(0, -1) && !in_original(0, 400));
    }
}
