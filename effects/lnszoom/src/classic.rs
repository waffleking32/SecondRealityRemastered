//! Classic's 320×200 index frame at a whole tick: the port's frame, the
//! oracle the hash tests check (spec §4.2–§4.5).
//!
//! Adapted from the port's `bins/secondreality/src/parts/lnszoom.rs`
//! (`frame`): the wipe in closed form, the lens as one clean `draw_lens`
//! over `back` (spec §4.3: equal to the port's frame at all 715 lens
//! frames) and the rotozoomer's integer walk ([`crate::rotozoom::Walk`]). [`classic_grid`]
//! extends the frame over a recomposed output (§4.7): no bars, and inside the
//! 320×200 frame exactly the original.

use srr_core::Framing;

use crate::data::{HEIGHT, MEMORY, PICTURE_BYTES, WIDTH, data};
use crate::lens::draw_lens;
use crate::rotozoom::Walk;
use crate::textures::{PAINTED_X, PAINTED_Y};
use crate::timeline::{Phase, phase_at};
use crate::wipe::classic_span;

/// The reference frame: 320 × 240 square units, a row 1.2 units tall.
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;
const ROW: f64 = REF_H / HEIGHT as f64;
/// The tolerance of the cover's edges, so an exact edge adds no cell.
const EPSILON: f64 = 1e-9;

/// The original pixels covering an output: columns `x0 … x0 + w − 1`, rows
/// `y0 … y0 + h − 1`, row-major.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub x0: i32,
    pub y0: i32,
    pub w: u32,
    pub h: u32,
}

impl Grid {
    /// The middle `max_side × max_side` cells at most: a grid texture may be
    /// no larger, and the shader shows black outside the grid. Only frames
    /// wider or taller than about 50:1 lose cells.
    pub fn within(self, max_side: u32) -> Grid {
        let cut = |start: i32, len: u32| {
            let kept = len.min(max_side);
            (start + ((len - kept) / 2) as i32, kept)
        };
        let (x0, w) = cut(self.x0, self.w);
        let (y0, h) = cut(self.y0, self.h);
        Grid { x0, y0, w, h }
    }
}

/// The whole original pixels covering `fit_inside(320, 240)` centred on
/// (160, 120): pixel (X, Y) is the cell [X, X + 1) × [1.2Y, 1.2Y + 1.2), and
/// every cell the extent touches by more than 1e-9 units is in the grid
/// (the left and top edges floored, the right and bottom ones ceiled). 16:9
/// is x −54, 428 wide; 9:16 is y −138, 476 tall.
pub fn grid_for(frame: &Framing) -> Grid {
    let (w, h) = frame.fit_inside(REF_W, REF_H);
    let (left, right) = (REF_W / 2.0 - w / 2.0, REF_W / 2.0 + w / 2.0);
    let (top, bottom) = (REF_H / 2.0 - h / 2.0, REF_H / 2.0 + h / 2.0);
    let x0 = (left + EPSILON).floor() as i32;
    let x1 = (right - EPSILON).ceil() as i32;
    let y0 = (top / ROW + EPSILON).floor() as i32;
    let y1 = (bottom / ROW - EPSILON).ceil() as i32;
    Grid {
        x0,
        y0,
        w: (x1 - x0).max(0) as u32,
        h: (y1 - y0).max(0) as u32,
    }
}

/// Classic's `w × h` index cells at whole tick `tick`, row-major. The
/// rotozoomer walks on over every cell; the face phases show
/// [`classic_frame`] inside the picture, exactly the original, and outside
/// it the painted edge: the cell clamped to the painted bounds (x 47–282,
/// y 6–189), read from the wipe's frame (so the extension is revealed with
/// its edge) or, in the lens phase, from the picture without the ball;
/// black is 0 everywhere (spec §4.7).
pub fn classic_grid(tick: i64, grid: &Grid) -> Vec<u8> {
    let (w, h) = (grid.w as usize, grid.h as usize);
    let mut cells = vec![0u8; w * h];
    let xs = grid.x0..grid.x0 + grid.w as i32;
    let ys = grid.y0..grid.y0 + grid.h as i32;
    match phase_at(tick) {
        Phase::Black => {}
        Phase::Rot { k } => {
            let walk = Walk::new(k);
            for (row, y) in cells.chunks_exact_mut(w.max(1)).zip(ys) {
                let base = walk.row(i64::from(y.div_euclid(2)));
                for (cell, x) in row.iter_mut().zip(xs.clone()) {
                    *cell = walk.at(base, i64::from(x.div_euclid(2)));
                }
            }
        }
        phase @ (Phase::Wipe { .. } | Phase::Face | Phase::Lens { .. }) => {
            let frame = classic_frame(tick);
            // Outside the frame: the wipe's frame (its reveal) or, under the
            // lens, the picture without the ball.
            let edge = match phase {
                Phase::Lens { .. } => &data().picture,
                _ => &frame,
            };
            let (px, py) = (PAINTED_X, PAINTED_Y);
            for (row, y) in cells.chunks_exact_mut(w.max(1)).zip(ys) {
                for (cell, x) in row.iter_mut().zip(xs.clone()) {
                    let inside = (0..WIDTH as i32).contains(&x) && (0..HEIGHT as i32).contains(&y);
                    *cell = if inside {
                        frame[y as usize * WIDTH + x as usize]
                    } else {
                        let cx = x.clamp(px.0 as i32, px.1 as i32) as usize;
                        let cy = y.clamp(py.0 as i32, py.1 as i32) as usize;
                        edge[cy * WIDTH + cx]
                    };
                }
            }
        }
    }
    cells
}

/// The port's 64,000-byte index frame at whole tick `tick`.
pub fn classic_frame(tick: i64) -> Vec<u8> {
    let d = data();
    match phase_at(tick) {
        Phase::Black => vec![0; PICTURE_BYTES],
        Phase::Rot { k } => {
            let walk = Walk::new(k);
            (0..HEIGHT as i64)
                .flat_map(|y| {
                    let base = walk.row(y / 2);
                    (0..WIDTH as i64).map(move |x| walk.at(base, x / 2))
                })
                .collect()
        }
        Phase::Face => d.picture.clone(),
        Phase::Wipe { n } => {
            let mut frame = vec![0; PICTURE_BYTES];
            for b in 0..HEIGHT {
                let (lo, hi) = classic_span(b as u32, n);
                let (lo, hi) = (lo.max(0), hi.min(WIDTH as i32 - 1));
                if lo <= hi {
                    let row = b * WIDTH;
                    let span = row + lo as usize..=row + hi as usize;
                    frame[span.clone()].copy_from_slice(&d.picture[span]);
                }
            }
            frame
        }
        Phase::Lens { f } => {
            let mut video = Box::new([0u8; MEMORY]);
            video.copy_from_slice(&d.back);
            let [x, y] = d.path1[f as usize];
            draw_lens(&mut video, &d.back, &d.tables, i32::from(x), i32::from(y));
            video[..PICTURE_BYTES].to_vec()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::data;
    use crate::palette::{classic_palette, to_rgb8};
    use sha2::{Digest, Sha256};
    use srr_core::Framing;

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn rgb(tick: i64) -> Vec<u8> {
        let pal = classic_palette(tick);
        classic_frame(tick)
            .iter()
            .flat_map(|&i| pal[usize::from(i)].map(to_rgb8))
            .collect()
    }

    /// Spec §5.1's `.idx` rows for the face phases.
    const IDX: [(i64, &str); 7] = [
        (
            20,
            "df14901d8ff237e7d1b5e7b2b6b3277cc9fc3847ff40b1127bdad1dafe498f3a",
        ),
        (
            300,
            "3e9096ad0f80064df39ddba41bb96a0dc643ffeb2ec23a126cd8413a34aab348",
        ),
        (
            500,
            "5ff55fbc38c9141d2cac0597774059efb0d79b6ab791cb97c3ad16333db43f61",
        ),
        (
            530,
            "944ab44ad9f2143af40e7d36532961274f8409d43e31bea6bd0190ef1bb76859",
        ),
        (
            1000,
            "597de43a185c4e04a6992bd5180148e5efe40850c8aa088ac57f93bc8235cc16",
        ),
        (
            1140,
            "5167a8fb47b2352a5d0672614e2dc9d6822f4a2fabe9533455f0844f4cc3c315",
        ),
        (
            1141,
            "3e9096ad0f80064df39ddba41bb96a0dc643ffeb2ec23a126cd8413a34aab348",
        ),
    ];
    const RGB: [(i64, &str); 2] = [
        (
            500,
            "726a1b80433c33ee894c768780646c909e5afbcbff02ac28d2bccc84971c61cc",
        ),
        (
            530,
            "304b3dd0047b21003b65a994b9697ecefd951e87699e4315c9f6876bf92895e0",
        ),
    ];
    /// Spec §5.1's rotozoomer rows.
    const ROT_IDX: [(i64, &str); 9] = [
        (
            1196,
            "18a95ad8f79a5c5fd69593764488a43c6ed3c7515f8789e271813fa417997908",
        ),
        (
            1500,
            "e474515006301f72b1465d797c2e6ebabb9c8892c8185f9321aa5e8b92820726",
        ),
        (
            1748,
            "f763ef1a6d7cb89bf38627afc1a12046d12cc4e71e06e6fdbea2f18d86e109d5",
        ),
        (
            1860,
            "11042d5abaddd88adf4c07df6834db16addd1abcbc2a4852445d67c0cc5a51d7",
        ),
        (
            2448,
            "73db1821a5b9a2fc904df49a98730e2dc1f04c1f42ac8220f66c0b0911a8e5bf",
        ),
        (
            3000,
            "72cac98a76fe034e7275464d96a3b4e5e7a99dc47faa84eb04ec31c78fb71dfa",
        ),
        (
            3056,
            "4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74",
        ),
        (
            3100,
            "5815021a06552328f672296742cb9ce8f1c5632b2b489f3de0b30854e1c51264",
        ),
        (
            3193,
            "539421148beadd36a7c614cecb009dee0e8416759756825c6719b5eaecdf8e5e",
        ),
    ];
    const ROT_RGB: [(i64, &str); 4] = [
        (
            1196,
            "20f3d62fced3ac8938933a1f3aca1dbe92b058808f88bdea2937ce5d788f9df8",
        ),
        (
            1198,
            "40351bd1402737c227e1329825e74b9ab4333cbc7ac2cd6d242feb6ab6dcad68",
        ),
        (
            3069,
            "65d2d41d33644f78533383a5ccec39f9edba9f19912e484ff1246fbedf67f841",
        ),
        (
            3193,
            "20f3d62fced3ac8938933a1f3aca1dbe92b058808f88bdea2937ce5d788f9df8",
        ),
    ];

    #[test]
    fn classic_matches_the_ports_hashes() {
        for (tick, want) in IDX {
            assert_eq!(hex(&classic_frame(tick)), want, ".idx at tick {tick}");
        }
        for (tick, want) in RGB {
            assert_eq!(hex(&rgb(tick)), want, ".rgb at tick {tick}");
        }
    }

    #[test]
    fn classic_matches_the_ports_rotozoomer_hashes() {
        for (tick, want) in ROT_IDX {
            assert_eq!(hex(&classic_frame(tick)), want, ".idx at tick {tick}");
        }
        for (tick, want) in ROT_RGB {
            assert_eq!(hex(&rgb(tick)), want, ".rgb at tick {tick}");
        }
        // Frames 1858-1861: the zoom through 0 shows one texel, index 0.
        for tick in 3054..=3057 {
            assert!(classic_frame(tick).iter().all(|&v| v == 0), "tick {tick}");
        }
    }

    fn framing(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    #[test]
    fn within_keeps_the_middle_cells() {
        let wide = grid_for(&framing(320, 180));
        assert_eq!(wide.within(428), wide);
        assert_eq!(
            wide.within(400),
            Grid {
                x0: -40,
                y0: 0,
                w: 400,
                h: 200
            }
        );
        assert_eq!(wide.within(100).h, 100);
        assert_eq!(wide.within(100).y0, 50);
    }

    #[test]
    fn the_grid_extends_the_frame() {
        let wide = grid_for(&framing(320, 180));
        let tall = grid_for(&framing(180, 320));
        assert_eq!(
            wide,
            Grid {
                x0: -54,
                y0: 0,
                w: 428,
                h: 200
            }
        );
        assert_eq!(
            tall,
            Grid {
                x0: 0,
                y0: -138,
                w: 320,
                h: 476
            }
        );
        assert_eq!(
            grid_for(&framing(1600, 1200)),
            Grid {
                x0: 0,
                y0: 0,
                w: 320,
                h: 200
            }
        );
        let inside = |x: i32, y: i32| (0..320).contains(&x) && (0..200).contains(&y);
        for grid in [wide, tall] {
            let cell = |cells: &[u8], x: i32, y: i32| {
                cells[(y - grid.y0) as usize * grid.w as usize + (x - grid.x0) as usize]
            };
            for tick in [1500, 2448] {
                let cells = classic_grid(tick, &grid);
                assert_eq!(cells.len(), (grid.w * grid.h) as usize);
                let frame = classic_frame(tick);
                for y in 0..200 {
                    for x in 0..320 {
                        assert_eq!(cell(&cells, x, y), frame[(y * 320 + x) as usize]);
                    }
                }
                // The walk goes on outside: not a constant band.
                let outside: Vec<u8> = (grid.y0..grid.y0 + grid.h as i32)
                    .flat_map(|y| (grid.x0..grid.x0 + grid.w as i32).map(move |x| (x, y)))
                    .filter(|&(x, y)| !inside(x, y))
                    .map(|(x, y)| cell(&cells, x, y))
                    .collect();
                assert!(outside.iter().any(|&v| v != outside[0]), "tick {tick}");
            }
            // 500 and 1139 hold lens pixels on the frame's border rows, so
            // the extension must clamp `back`, not the frame.
            for tick in [500, 1139] {
                let frame = classic_frame(tick);
                let border = (0..320).any(|x| frame[x] >= 64 || frame[199 * 320 + x] >= 64);
                assert!(border, "tick {tick} has lens pixels on the border");
            }
            // Outside the frame: the painted edge, the picture clamped to
            // x 47–282, y 6–189, not black.
            let painted = |x: i32, y: i32| (y.clamp(6, 189) * 320 + x.clamp(47, 282)) as usize;
            for tick in [300, 500, 1000, 1139] {
                let cells = classic_grid(tick, &grid);
                let mut lit = false;
                for y in grid.y0..grid.y0 + grid.h as i32 {
                    for x in grid.x0..grid.x0 + grid.w as i32 {
                        let v = cell(&cells, x, y);
                        if !inside(x, y) {
                            assert_eq!(v, data().picture[painted(x, y)], "tick {tick} ({x}, {y})");
                            lit |= v != 0;
                        }
                    }
                }
                assert!(lit, "tick {tick}: the extension is all black");
            }
            // The wipe reveals the extension with its edge: at tick 20 a
            // cell outside is the wipe's frame at its clamped cell.
            let frame = classic_frame(20);
            let cells = classic_grid(20, &grid);
            for y in grid.y0..grid.y0 + grid.h as i32 {
                for x in grid.x0..grid.x0 + grid.w as i32 {
                    if !inside(x, y) {
                        assert_eq!(cell(&cells, x, y), frame[painted(x, y)], "wipe ({x}, {y})");
                    }
                }
            }
            assert!(classic_grid(1195, &grid).iter().all(|&v| v == 0));
        }
    }

    #[test]
    fn the_lens_frames_are_clean_draws() {
        assert_eq!(classic_frame(1141), classic_frame(300));
        assert_eq!(classic_frame(300), data().picture);
        let lens = |tick| classic_frame(tick).iter().filter(|&&v| v >= 64).count();
        assert_eq!(lens(1000), 9_451);
        assert_eq!(lens(474), 44);
        assert_eq!(lens(1140), 79);
    }

    #[test]
    fn black_and_the_rotozoomer_are_64000_bytes() {
        assert!(classic_frame(-1).iter().all(|&v| v == 0));
        assert!(classic_frame(1195).iter().all(|&v| v == 0));
        assert_eq!(classic_frame(1195).len(), 64_000);
        assert_eq!(classic_frame(1196).len(), 64_000);
    }
}
