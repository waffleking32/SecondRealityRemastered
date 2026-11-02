//! A frame is a union of whole passes (spec §4.2), and the CPU classic
//! composer (§4.4), the exact oracle of the port's frames. Adapted from the
//! port's `bins/secondreality/src/parts/ddstars.rs` (`advance`, `blit`,
//! `risetext`, the ring's units): every event of pass `s` is ORed into unit
//! `(37 + s) & 63`, from 1200 on into `+ 17` as well, and never cleared; frame
//! `t` shows unit `u(t - 1)` on top and `u(t - 1) + 32` mirrored below.

use crate::grid::{Grid, in_original};
use crate::stars::{FIRST_PASS, Kind, Lives, events, kind};
use crate::tables::text_planes;
use crate::text::{CLEAR_SCANLINE, band, classic_rows, clears_298};

/// The ring's period.
const RING: i32 = 64;
/// The screen classic reproduces.
const WIDTH: usize = 320;
const HEIGHT: usize = 400;

/// The four families of passes a frame shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// Unit `u(t - 1)`'s own passes, on top.
    Top,
    /// Its `staradd2` second writes (`u + 17`), on top.
    TopEcho,
    /// Unit `u(t - 1) + 32`'s own passes, mirrored below.
    Bottom,
    /// Its second writes, mirrored below.
    BottomEcho,
}

impl Family {
    pub const ALL: [Family; 4] = [
        Family::Top,
        Family::TopEcho,
        Family::Bottom,
        Family::BottomEcho,
    ];

    /// The newest member is pass `t - delay`.
    pub fn delay(self) -> i32 {
        match self {
            Family::Top => 1,
            Family::TopEcho => 18,
            Family::Bottom => 33,
            Family::BottomEcho => 50,
        }
    }

    /// Only `staradd2` passes write the `+ 17` unit.
    pub fn echo(self) -> bool {
        matches!(self, Family::TopEcho | Family::BottomEcho)
    }

    pub fn bottom(self) -> bool {
        matches!(self, Family::Bottom | Family::BottomEcho)
    }
}

/// Every pass frame `t` shows, with its family: `s = t - delay - 64k >= -100`
/// for the passes that exist (`Two` only for the echoes). Empty for `t < 1`:
/// frame 0 shows the never-written page.
pub fn members(t: i64) -> Vec<(i32, Family)> {
    let mut out = Vec::new();
    if t < 1 {
        return out;
    }
    for family in Family::ALL {
        let mut s = t as i32 - family.delay();
        while s >= FIRST_PASS {
            match kind(s) {
                Some(Kind::Two) => out.push((s, family)),
                Some(Kind::One) if !family.echo() => out.push((s, family)),
                _ => {}
            }
            s -= RING;
        }
    }
    out
}

/// The 400-line scanline of a 200-line row: `2ρ` on top, `398 - 2ρ` below.
pub fn scanline(row: i32, family: Family) -> i32 {
    if family.bottom() {
        398 - 2 * row
    } else {
        2 * row
    }
}

/// classic's star cells at whole tick `t` on `grid`: the indices 0-3,
/// row-major. Tile (0, 0) is drawn everywhere; the others only outside the
/// original region, so that region is always the original's.
pub fn classic(lives: &Lives, t: i64, grid: &Grid, tiles: (i32, i32)) -> Vec<u8> {
    let mut cells = vec![0u8; grid.cols as usize * grid.rows as usize];
    let (ta, tb) = tiles;
    for (s, family) in members(t) {
        for a in -ta..=ta {
            for b in 0..=tb {
                let origin = (a, b) == (0, 0);
                for e in events(lives, s, (a, b), true) {
                    let q = scanline(e.row, family);
                    if !origin && in_original(e.col, q) {
                        continue;
                    }
                    if let Some(at) = grid.cell(e.col, q) {
                        cells[at] |= e.planes;
                    }
                }
            }
        }
    }
    cells
}

/// The port's displayed 320 × 400 indexed frame at tick `t` (its `.idx`): the
/// stars, the scanline-298 clear while `A` is 1 or 2, and the text on odd
/// scanlines (`4 | p0 | p1 << 1`).
pub fn classic_screen(lives: &Lives, t: i64) -> Vec<u8> {
    let mut screen = classic(lives, t, &Grid::ORIGINAL, (0, 0));
    let Some((src0, a)) = band(t as f64) else {
        return screen;
    };
    let a = a as i64;
    if clears_298(a) {
        let q = CLEAR_SCANLINE as usize;
        screen[q * WIDTH..(q + 1) * WIDTH].fill(0);
    }
    let [p0, p1] = text_planes();
    for (q, m) in classic_rows(a) {
        let row = (src0 + m) * WIDTH / 8;
        let line = &mut screen[q as usize * WIDTH..(q as usize + 1) * WIDTH];
        for (x, pixel) in line.iter_mut().enumerate() {
            let bit = 0x80u8 >> (x & 7);
            let b0 = u8::from(p0[row + x / 8] & bit != 0);
            let b1 = u8::from(p1[row + x / 8] & bit != 0);
            *pixel = 4 | b0 | b1 << 1;
        }
    }
    debug_assert_eq!(screen.len(), WIDTH * HEIGHT);
    screen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grid::tiles;
    use crate::stars::LAST_PASS;
    use sha2::{Digest, Sha256};
    use srr_core::Framing;
    use std::sync::OnceLock;

    fn lives() -> &'static Lives {
        static LIVES: OnceLock<Lives> = OnceLock::new();
        LIVES.get_or_init(|| Lives::replay(LAST_PASS))
    }

    #[test]
    fn members_at_the_end() {
        let m = members(5169);
        let count = |f: Family| m.iter().filter(|(_, g)| *g == f).count();
        assert_eq!(
            [
                count(Family::Top),
                count(Family::TopEcho),
                count(Family::Bottom),
                count(Family::BottomEcho)
            ],
            [79, 62, 77, 62]
        );
        assert!(members(0).is_empty());
        assert!(members(-5).is_empty());
        let mut one = members(1);
        one.sort();
        let mut want = vec![
            (0, Family::Top),
            (-64, Family::Top),
            (-32, Family::Bottom),
            (-96, Family::Bottom),
        ];
        want.sort();
        assert_eq!(one, want);
        assert_eq!(
            [
                Family::Top,
                Family::TopEcho,
                Family::Bottom,
                Family::BottomEcho
            ]
            .map(Family::delay),
            [1, 18, 33, 50]
        );
        assert!(Family::TopEcho.echo() && Family::BottomEcho.echo());
        assert!(!Family::Top.echo() && !Family::Bottom.echo());
        assert_eq!(scanline(0, Family::Top), 0);
        assert_eq!(scanline(99, Family::TopEcho), 198);
        assert_eq!(scanline(99, Family::Bottom), 200);
        assert_eq!(scanline(0, Family::BottomEcho), 398);
    }

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn classic_screens_hash_to_the_ports() {
        // The port's `--part ddstars` `ddstars_TTTTTT.idx` frames (spec §5).
        let want = [
            (
                0,
                "eec19bc6af0b3b6dfb97a08782c65f4bb3c3203e789a015d2008b0d689ad08be",
            ),
            (
                1,
                "dcfdda0ecd4a8b8dc6036d09920a1a0f4b4bab9be7942788a8c4b9d530fae2a9",
            ),
            (
                600,
                "6d7e3131c72dc5828bb0c756c688a60035e8bbaba8249a95f74f7427e1b64811",
            ),
            (
                1199,
                "df73389fe06f8ae6e6533d8c2ce0a60cf113bbe46ac7df29a677943b4dac101e",
            ),
            (
                1459,
                "643c2f72c6050890e3d6976192431e4764beebc67e27afc081ad6c7df88e7aa9",
            ),
            (
                1469,
                "ec1bddc672c0bd4a38ec64b5471f993c2deb04205d0e42df83aff0609019c6be",
            ),
            (
                1486,
                "8f33895cccceae1e22371f5997ff652d64eaf1593a419bfb8350e494e32498cb",
            ),
            (
                1500,
                "77a119d89be11e8f8f0e188ea9ce1c3ea7ec6b62062dae6f781e1c36e654fad1",
            ),
            (
                1600,
                "b2a216bd7f838dae43bdd4f90eb31c3bae610efbee0c9d0cb56c169cb262fa1a",
            ),
            (
                2696,
                "62443cd170496733cf49f4c7a981135f583ff270646d767daa4638d772ca2905",
            ),
            (
                2697,
                "98d1e0e8c612a639cda8d89476b4f421f1a51aa6bd86325bc9fd654d6c078ace",
            ),
            (
                2900,
                "2ce63e41346bef88de81f784cf839515c0cadfe5106a4010dd95a54c9ee22e5c",
            ),
            (
                3999,
                "587f9a909926d19b7c6e7437e7770eff11c8a186bda81d4e0224acb804d47a0e",
            ),
            (
                4698,
                "b36d9a64fdcea21fb37314ee78999b3e43067fb25f906b133a04dda43f02ab07",
            ),
            (
                5169,
                "ef432dc2fc0a375a4739af3f8cda34a05be4d48f9a4956d77f18469fa9e84831",
            ),
        ];
        for (t, hash) in want {
            let screen = classic_screen(lives(), t);
            assert_eq!(screen.len(), 320 * 400);
            assert_eq!(hex(&screen), hash, "tick {t}");
        }
        let stars = |t: i64| {
            let s = classic_screen(lives(), t);
            let lit = s.iter().filter(|&&v| (1..=3).contains(&v)).count();
            let three = s.iter().filter(|&&v| v == 3).count();
            (lit, three)
        };
        assert_eq!(stars(1), (50, 12));
        assert_eq!(stars(5169), (39_256, 13_735));
    }

    /// The star cells of `classic_screen`: odd scanlines (the text) zeroed.
    fn star_cells(t: i64) -> Vec<u8> {
        let mut s = classic_screen(lives(), t);
        for q in (1..400).step_by(2) {
            s[q * 320..(q + 1) * 320].fill(0);
        }
        s
    }

    #[test]
    fn extended_grids_keep_the_original_region() {
        for (w, h) in [(320, 180), (180, 320)] {
            let frame = Framing {
                width: w,
                height: h,
            };
            let grid = Grid::for_framing(&frame);
            for t in [600, 2900] {
                let cells = classic(lives(), t, &grid, tiles(&frame));
                assert_eq!(cells.len(), (grid.cols * grid.rows) as usize);
                let want = star_cells(t);
                for q in 0..400 {
                    for c in 0..320 {
                        let at = ((q - grid.q0) * grid.cols as i32 + (c - grid.c0)) as usize;
                        assert_eq!(
                            cells[at],
                            want[(q * 320 + c) as usize],
                            "{w}x{h} tick {t} col {c} scanline {q}"
                        );
                    }
                }
                // Odd scanlines never hold stars, inside or out.
                for q in grid.q0..grid.q0 + grid.rows as i32 {
                    if q.rem_euclid(2) == 1 {
                        let row = ((q - grid.q0) as u32 * grid.cols) as usize;
                        assert!(cells[row..row + grid.cols as usize].iter().all(|&v| v == 0));
                    }
                }
                assert!(cells.iter().all(|&v| v <= 3));
            }
        }
        // The original grid with tile (0, 0) is the screen's stars.
        let cells = classic(lives(), 2900, &Grid::ORIGINAL, (0, 0));
        assert_eq!(cells, star_cells(2900));
    }

    #[test]
    fn tiling_fills_the_recomposed_area() {
        let frame = Framing {
            width: 180,
            height: 320,
        };
        let grid = Grid::for_framing(&frame);
        let cells = classic(lives(), 2900, &grid, tiles(&frame));
        let share = |q0: i32, q1: i32| {
            let (mut lit, mut all) = (0usize, 0usize);
            for q in (q0..=q1).filter(|q| q.rem_euclid(2) == 0) {
                let row = ((q - grid.q0) as u32 * grid.cols) as usize;
                let line = &cells[row..row + grid.cols as usize];
                lit += line.iter().filter(|&&v| v != 0).count();
                all += line.len();
            }
            lit as f64 / all as f64
        };
        let (far, mid) = (share(-274, -200), share(60, 198));
        assert!((far / mid - 1.0).abs() <= 0.15, "far {far:.3} mid {mid:.3}");
    }

    #[test]
    fn frame_zero_is_black_everywhere() {
        let frame = Framing {
            width: 320,
            height: 180,
        };
        let grid = Grid::for_framing(&frame);
        assert!(
            classic(lives(), 0, &grid, tiles(&frame))
                .iter()
                .all(|&v| v == 0)
        );
    }
}
