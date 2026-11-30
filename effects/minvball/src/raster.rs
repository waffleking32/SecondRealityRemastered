//! Classic's index raster (spec §4.3).
//!
//! Original mode adapts the port's `drawdots`
//! (`SecondRealityRust/bins/secondreality/src/parts/minvball.rs`); extended
//! mode is the same erase-then-draw sequence in 2-D cells clipped to a grid.

use srr_core::Framing;

use crate::replay::{
    DEPTH, DOTS, Dot, LAST_FRAME, Replay, SHADOW, VIDEO_BYTES, bgpic, depth_entry, drawdots,
    project_xz, project_y,
};

/// A rectangle of reference cells (320×200 screen cells, a row 1.2 units tall).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub x0: i32,
    pub row0: i32,
    pub width: u32,
    pub height: u32,
}

/// The reference frame in units: 320 × 240, a row 1.2 units tall.
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;
const ROW_UNITS: f64 = 1.2;
/// Centred on (160, row 100), the horizon.
const CENTRE_X: f64 = 160.0;
const CENTRE_ROW: f64 = 100.0;
/// Edges within this of a whole cell count as whole.
const EPS: f64 = 1e-9;

impl Grid {
    /// The original 320×200 screen.
    pub const ORIGINAL: Grid = Grid {
        x0: 0,
        row0: 0,
        width: 320,
        height: 200,
    };

    /// The smallest whole-cell rectangle covering `framing` under
    /// `fit_inside(320, 240)`, centred on (160, row 100).
    pub fn for_framing(framing: &Framing) -> Grid {
        let (w, h) = framing.fit_inside(REF_W, REF_H);
        let (half_x, half_rows) = (w / 2.0, h / 2.0 / ROW_UNITS);
        let x0 = (CENTRE_X - half_x + EPS).floor() as i32;
        let x1 = (CENTRE_X + half_x - EPS).ceil() as i32;
        let row0 = (CENTRE_ROW - half_rows + EPS).floor() as i32;
        let row1 = (CENTRE_ROW + half_rows - EPS).ceil() as i32;
        Grid {
            x0,
            row0,
            width: (x1 - x0) as u32,
            height: (row1 - row0) as u32,
        }
    }

    /// The middle `max_side × max_side` cells at most: a grid texture may be
    /// no larger, and the shader repeats the edge cells beyond it (the floor
    /// is the same along a row). Only frames wider or taller than about 50:1
    /// lose cells.
    pub fn within(self, max_side: u32) -> Grid {
        let cut = |start: i32, len: u32| {
            let kept = len.min(max_side);
            (start + ((len - kept) / 2) as i32, kept)
        };
        let (x0, width) = cut(self.x0, self.width);
        let (row0, height) = cut(self.row0, self.height);
        Grid {
            x0,
            row0,
            width,
            height,
        }
    }

    fn len(&self) -> usize {
        self.width as usize * self.height as usize
    }
}

/// The floor (spec §4.2): black above row 100, `64 + row − 100` to row 199,
/// and 163 (6-bit 15) below.
pub fn background(row: i32) -> u8 {
    match row {
        ..100 => 0,
        100..=199 => (64 + row - 100) as u8,
        _ => 163,
    }
}

/// The background of `grid`.
fn backdrop(grid: &Grid) -> Vec<u8> {
    let mut idx = vec![0u8; grid.len()];
    for (j, row) in idx.chunks_mut(grid.width as usize).enumerate() {
        row.fill(background(grid.row0 + j as i32));
    }
    idx
}

/// Classic's `width × height` index cells for frame `f` (0..=2450) in `grid`.
/// `f == 0` is the background. In [`Grid::ORIGINAL`] this is the port's frame
/// byte for byte; any other grid is the extended mode.
///
/// # Panics
///
/// If `f > 2450`. Callers showing tick `T` clamp `F = min(T − 129, 2450)`.
pub fn classic(replay: &Replay, f: usize, grid: &Grid) -> Vec<u8> {
    assert!(f <= LAST_FRAME, "frame {f} is past the run");
    if f == 0 {
        backdrop(grid)
    } else if *grid == Grid::ORIGINAL {
        original(replay, f)
    } else {
        extended(replay, f, grid)
    }
}

/// Original mode: the port's `drawdots` replayed for one frame from the
/// background, with frame `f`'s balls and rot and frame `f − 1`'s
/// `old1`/`old2`, without the integration (the stored `y` is already
/// post-integration), on a 64 KB buffer; the first 64,000 bytes.
fn original(replay: &Replay, f: usize) -> Vec<u8> {
    let (prev, now) = (replay.frame(f - 1), replay.frame(f));
    let mut dots: Box<[Dot; DOTS]> = now.dots.clone();
    for (dot, old) in dots.iter_mut().zip(prev.dots.iter()) {
        dot.old1 = old.old1;
        dot.old2 = old.old2;
    }
    let bg = bgpic();
    let mut video = bg.clone();
    drawdots(&mut dots, &bg, &mut video, now.rot, now.grav, false);
    video.truncate(VIDEO_BYTES);
    video
}

/// A ball's cells: `(sx, shadow row, ball row, depth entry)`.
fn place(dot: &Dot, rot: i32) -> (i32, i32, i32, usize) {
    let (sx, shadow, bp) = project_xz(dot.x, dot.z, rot);
    let row = project_y(dot.y, bp);
    (
        i32::from(sx),
        i32::from(shadow),
        i32::from(row),
        depth_entry(bp),
    )
}

/// Extended mode (spec §4.3 steps 1–4): per ball in array order, restore the
/// background under its frame-`f − 1` shadow, draw its shadow, restore under
/// its frame-`f − 1` sprite box, draw its sprite; every ball, frozen or not
/// (ruling M1). Frame 1 erases nothing.
fn extended(replay: &Replay, f: usize, grid: &Grid) -> Vec<u8> {
    let (prev, now) = (replay.frame(f - 1), replay.frame(f));
    let mut idx = backdrop(grid);
    let mut put = |c: i32, r: i32, v: Option<u8>| {
        let (i, j) = (c - grid.x0, r - grid.row0);
        if (0..grid.width as i32).contains(&i) && (0..grid.height as i32).contains(&j) {
            idx[j as usize * grid.width as usize + i as usize] = v.unwrap_or(background(r));
        }
    };
    let erase = f > 1;
    for (p, d) in prev.dots.iter().zip(now.dots.iter()) {
        let (sx, shadow, row, entry) = place(d, now.rot);
        let old = place(p, prev.rot);
        // 1, 2: the shadow.
        if erase {
            put(old.0, old.1, None);
            put(old.0 + 1, old.1, None);
        }
        put(sx, shadow, Some(SHADOW));
        put(sx + 1, shadow, Some(SHADOW));
        // 3: the old sprite box.
        if erase {
            for dr in 0..3 {
                for dc in 0..4 {
                    put(old.0 + dc, old.2 + dr, None);
                }
            }
        }
        // 4: the sprite, the depth tables' bytes (`ASM.ASM:166-177`).
        let [t1, t2, t3] = [DEPTH[0][entry], DEPTH[1][entry], DEPTH[2][entry]];
        put(sx + 1, row, Some(t1 as u8));
        put(sx + 2, row, Some((t1 >> 8) as u8));
        for dc in 0..4 {
            put(sx + dc, row + 1, Some((t2 >> (8 * dc)) as u8));
        }
        put(sx + 1, row + 2, Some(t3 as u8));
        put(sx + 2, row + 2, Some((t3 >> 8) as u8));
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::LAST_FRAME;
    use sha2::{Digest, Sha256};
    use srr_core::Framing;
    use std::sync::OnceLock;

    fn replay() -> &'static Replay {
        static R: OnceLock<Replay> = OnceLock::new();
        R.get_or_init(Replay::new)
    }

    /// The frame shown at tick `t`: the background before 130.
    fn frame_at(t: usize) -> usize {
        t.saturating_sub(129).min(LAST_FRAME)
    }

    fn grid(w: u32, h: u32) -> Grid {
        Grid::for_framing(&Framing {
            width: w,
            height: h,
        })
    }

    #[test]
    fn classic_frames_hash_to_the_ports() {
        for (t, want) in [
            (
                0,
                "cef95dca8762dee5f4f80a6617d25cba514a120585c66d745b8f860c77740397",
            ),
            (
                130,
                "e434b26055a9a7c439d9e7e023016506d0d28ddb7c34a52da03c30b12422e722",
            ),
            (
                532,
                "09d55ab55386cb1bf4f6075b4a46a5819f2e55b71d5210038559d321f28a81b9",
            ),
            (
                1432,
                "73ce876db8cce2091f2af7ea3ad5dbdb6a33b5c9420a4e7a0c1f60a05ac31688",
            ),
            (
                2032,
                "a488fefb08bfa3753b54ea253ed30e4c51b20607a787f784647553ef630b82f6",
            ),
            (
                2200,
                "9ca8028dc496f0b83b1b1f9650b1c5c8e1fe179f0295c88f2d6da2e2e337ef49",
            ),
            (
                2579,
                "714054c989f8ad09479763245f0844b8cb76d9dd6bf37e0ec3d81755cc0ae622",
            ),
        ] {
            let idx = classic(replay(), frame_at(t), &Grid::ORIGINAL);
            assert_eq!(idx.len(), 64_000);
            let hex: String = Sha256::digest(&idx)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            assert_eq!(hex, want, "tick {t}");
        }
    }

    #[test]
    fn grids_cover_the_output() {
        let g = grid(320, 180);
        assert_eq!((g.x0, g.row0, g.width, g.height), (-54, 0, 428, 200));
        let g = grid(180, 320);
        assert_eq!((g.x0, g.row0, g.width, g.height), (0, -138, 320, 476));
        assert_eq!(grid(1600, 1200), Grid::ORIGINAL);
        assert_eq!(grid(320, 240), Grid::ORIGINAL);
        assert_eq!((Grid::ORIGINAL.x0, Grid::ORIGINAL.width), (0, 320));
    }

    #[test]
    fn the_background_is_the_floor() {
        assert_eq!(
            [background(-5), background(99), background(100)],
            [0, 0, 64]
        );
        assert_eq!(
            [
                background(150),
                background(199),
                background(200),
                background(400)
            ],
            [114, 163, 163, 163]
        );
        for g in [Grid::ORIGINAL, grid(320, 180), grid(180, 320)] {
            let idx = classic(replay(), 0, &g);
            assert_eq!(idx.len(), (g.width * g.height) as usize);
            for (j, row) in idx.chunks(g.width as usize).enumerate() {
                assert!(row.iter().all(|&v| v == background(g.row0 + j as i32)));
            }
        }
    }

    /// The cells of the original 320×200 region of an extended frame.
    fn core(idx: &[u8], g: &Grid) -> Vec<u8> {
        (0..200)
            .flat_map(|r| {
                let at = ((r - g.row0) * g.width as i32 - g.x0) as usize;
                idx[at..at + 320].to_vec()
            })
            .collect()
    }

    /// An extended grid's core equals the original mode only at the measured
    /// ticks 532, 832 and 1432, not at every frame before the scatter: the
    /// extended mode also draws a ball entering from above whose cells fall
    /// inside the core while its sprite box starts above row 0 (ruling M1:
    /// every ball is drawn wherever its cells fall), and it erases each ball's
    /// projected frame-`f − 1` cells instead of the original's stale `old2`
    /// and garbage `old1` restores, which it does not reproduce. From the
    /// scatter on the frozen balls differ too: exactly 29 core cells at tick
    /// 2032 and 111 at tick 2200 (F 2071, 26 frozen balls), in both shapes.
    #[test]
    fn extended_mode_equals_the_original_before_the_scatter() {
        let (wide, tall) = (grid(320, 180), grid(180, 320));
        for t in [532, 832, 1432] {
            let f = frame_at(t);
            let original = classic(replay(), f, &Grid::ORIGINAL);
            for g in [wide, tall] {
                let idx = classic(replay(), f, &g);
                assert_eq!(core(&idx, &g), original, "tick {t}, {g:?}");
            }
            let idx = classic(replay(), f, &wide);
            for (j, row) in idx.chunks(wide.width as usize).enumerate() {
                let bg = background(j as i32);
                assert!(
                    row[..54].iter().chain(&row[374..]).all(|&v| v == bg),
                    "tick {t} row {j}"
                );
            }
        }
        for (t, want) in [(2032, 29), (2200, 111)] {
            let f = frame_at(t);
            let original = classic(replay(), f, &Grid::ORIGINAL);
            for g in [wide, tall] {
                let idx = classic(replay(), f, &g);
                let differ = core(&idx, &g)
                    .iter()
                    .zip(&original)
                    .filter(|(a, b)| a != b)
                    .count();
                assert_eq!(differ, want, "tick {t}, {g:?}");
            }
        }
    }

    #[test]
    fn frame_one_erases_nothing() {
        // Frame 1: the clump's one shadow at (160, row 158) and no ball on
        // screen; the extended frame's core is the original frame. Index 87 is
        // also the floor's row 123.
        let g = grid(320, 180);
        let idx = classic(replay(), 1, &g);
        assert_eq!(core(&idx, &g), classic(replay(), 1, &Grid::ORIGINAL));
        let w = g.width as usize;
        let shadows: Vec<(i32, i32)> = (0..idx.len())
            .filter(|&i| idx[i] == 87 && i / w != 123)
            .map(|i| ((i % w) as i32 + g.x0, (i / w) as i32 + g.row0))
            .collect();
        assert_eq!(shadows, [(160, 158), (161, 158)]);
    }
}
