//! JPLOGO's jelly (spec §3.3, §4.5): the spring, the entry, the classic
//! `doit` replay with its palimpsest guard over rows −160..399, and the smooth
//! state.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/`
//! `jplogo.rs` (`wrap16`, `spring_tables`, `interpolate_800`, `entry_scrolls`,
//! `zoom_row`, `Jplogo::draw_doit_frame`, `Jplogo::frame`'s counter, and the
//! tests `the_spring_tables_are_the_sources_own_first_frames`,
//! `the_entry_walks_eighty_three_start_rows_from_399_to_zero`).
//!
//! The port draws into a 320×400 surface. Here the replay keeps, for every
//! screen row in [−160, 400), what the row shows: black, or the strip row `b`
//! zoomed to width `a` ([`Row`]). Rows −160..−1 are rows the original never
//! had (ruling JL4); they march by the same rules, with their own
//! `lasty`/`lasts`, so a 9:16 output shows the picture's top where it flies
//! above row 0. Rows 0–399 are the port's.

use crate::picture::{HEIGHT, Picture, STRIP_WIDTH, WIDTH};
use crate::sin1024::SIN1024;

/// The first replayed screen row.
pub const ROW_MIN: i32 = -160;
/// Rows −160..399.
pub const ROWS: usize = (HEIGHT as i32 - ROW_MIN) as usize;
/// A black row's table entry.
pub const BLACK: [i16; 2] = [-1, 0];

/// `while(!dis_exit() && frame<700)` (`JP.C:72`).
pub const FRAME_CAP: i64 = 700;
/// `if(frame>511) c=400; else { y1=...; y2=...; }` (`:78-83`).
pub const FREEZE_AFTER: i64 = 511;
/// `JP.C:211-219`'s step count.
pub const ENTRY_STEPS: usize = 83;
/// The tick `doit`'s counter reads 1 on (tick 84 is `:221`'s extra wait).
pub const DOIT_FIRST_TICK: i64 = ENTRY_STEPS as i64 + 2;
/// The picture's width at rest (`JP.C:210`'s draw at scale 184).
pub const REST_WIDTH: i32 = 184;

/// The window `linezoom` writes (`ZOOM.INC`): columns [32, 288).
const WINDOW: std::ops::Range<i32> = 32..288;

/// What one screen row shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Black,
    /// Strip row `b` zoomed to width `a` (even, before `zoom_row`'s clamps).
    Drawn {
        b: i16,
        a: i16,
    },
}

impl Row {
    /// A table entry: `(b, a)`, or [`BLACK`] `(−1, 0)`.
    pub fn of(entry: [i16; 2]) -> Row {
        if entry[0] < 0 {
            Row::Black
        } else {
            Row::Drawn {
                b: entry[0],
                a: entry[1],
            }
        }
    }
}

/// A 16-bit C `int` assigned from `x`.
fn wrap16(x: i32) -> i32 {
    i32::from(x as i16)
}

/// `JP.C:117-163`: the two 200-entry spring tables, in 1/16 rows, in the
/// source's 16-bit `int` arithmetic.
pub fn spring_tables() -> ([i16; 200], [i16; 200]) {
    let mut fy1 = [0i16; 200];
    let mut fy2 = [0i16; 200];
    let mut y1 = 0i32;
    let mut y1a = 500i32;
    let mut y2 = 399 * 16;
    let mut y2a = 500i32;
    let mut mika = 1i32;
    let mut halt = false;
    // `for(a=0;a<200;a++)` at `:114-115` leaves `a` at 200, which `la=a`
    // (`:140`) reads on the first pass.
    let mut a = 200i32;
    for frame in 0..200 {
        if !halt {
            y1 = wrap16(y1 + y1a);
            y2 = wrap16(y2 + y2a);

            y2a = wrap16(y2a + 16);
            if y2 > 400 * 16 {
                y2 = wrap16(y2 - y2a);
                y2a = wrap16(-y2a * mika / 8);
                if mika < 4 {
                    mika += 3;
                }
            }

            y1a = wrap16(y1a + 16);

            let la = a;
            a = wrap16((y2 - y1) - 400 * 16);
            if (a & 0x8000) ^ (la & 0x8000) != 0 {
                y1a = wrap16(y1a * 7 / 8);
            }
            y1a = wrap16(y1a + a / 8);
            y2a = wrap16(y2a - a / 8);
        }

        if frame > 90 {
            if y2 >= 399 * 16 {
                y2 = 400 * 16;
                halt = true;
            } else {
                y2a = 8;
            }
            y1 = wrap16(y2 - 400 * 16);
        }

        fy1[frame] = y1 as i16;
        fy2[frame] = y2 as i16;
    }
    (fy1, fy2)
}

/// `JP.C:164-171`: the 4× interpolation to 800 entries, in thirds (so each
/// spring step is held for two entries). For `a >= 796` the source reads one
/// past each array (`framey2[0]`, `framey1t[0]`); `doit` never reads those.
pub fn interpolate_800(fy1: &[i16; 200], fy2: &[i16; 200]) -> ([i32; 800], [i32; 800]) {
    let mut t1 = [0i32; 800];
    let mut t2 = [0i32; 800];
    for a in 0..800 {
        let b = a / 4;
        let c = (a & 3) as i32;
        let d = 3 - c;
        let next1 = if b + 1 < 200 {
            i32::from(fy1[b + 1])
        } else {
            i32::from(fy2[0])
        };
        t1[a] = (i32::from(fy1[b]) * d + next1 * c) / 3;
        let next2 = if b + 1 < 200 {
            i32::from(fy2[b + 1])
        } else {
            t1[0]
        };
        t2[a] = (i32::from(fy2[b]) * d + next2 * c) / 3;
    }
    (t1, t2)
}

/// `JP.C:211-219`: the 83 start-address rows the entry loop walks.
pub fn entry_scrolls() -> Vec<u16> {
    let mut y = 400 * 64i32;
    let mut a = 64i32;
    let mut scrolls = Vec::with_capacity(ENTRY_STEPS);
    while y > 0 {
        y -= a;
        a += 6;
        if y < 0 {
            y = 0;
        }
        scrolls.push((y / 64) as u16);
    }
    scrolls
}

/// The row `y` of a `doit` state `(y1, y2)` (`JP.C:85-103`): `None` outside
/// `[y1, y2)`, else its source row `b` and even width `a`, all C divisions.
fn doit_row(y1: i32, y2: i32, y: i32) -> Option<(i32, i32)> {
    if y < y1 || y >= y2 {
        return None;
    }
    let xsc = (400 - (y2 - y1)) / 8;
    let b = (y - y1) * 400 / (y2 - y1);
    let a = 184 + (i32::from(SIN1024[(b * 32 / 25) as usize]) * xsc + 32) / 64;
    Some((b, a & !1))
}

/// One pixel of `linezoom(row, strip_row, a)` (`zoom_row`): `a` clamped with
/// an unsigned compare to 318 and rounded down to even, 0 black, else into
/// 140–244; source byte `((x − le)·185 + c/2)/c` for `x` in `[le, ri]`;
/// index 0 outside that and outside the window 32–287.
pub fn zoom_byte(strip_row: &[u8], a: i32, x: i32) -> u8 {
    if !WINDOW.contains(&x) {
        return 0;
    }
    let index = i32::from((a as u16).min(318)) & !1;
    if index == 0 {
        return 0;
    }
    let a = index.clamp(140, 244);
    let le = 160 - a / 2;
    let ri = 160 + a / 2;
    let c = ri - le + 1;
    if x < le || x > ri {
        0
    } else {
        strip_row[(((x - le) * 185 + c / 2) / c) as usize]
    }
}

/// `⌊s·k⌋`: the classic entry's display offset scaled to the output (ruling
/// JL3).
pub fn scaled_offset(s: i32, k: f64) -> i32 {
    (f64::from(s) * k).floor() as i32
}

/// The smooth state at real time t: the jelly's top and bottom rows and the
/// entry's display offset s (rows, before the output scale k).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smooth {
    pub y1: f64,
    pub y2: f64,
    pub s: f64,
}

/// JPLOGO's tables and the classic replay, built once.
#[derive(Clone)]
pub struct Jelly {
    fy1: [i16; 200],
    fy2: [i16; 200],
    scrolls: Vec<u16>,
    /// Counter n's rows −160..399 at `[(n − 1)·ROWS ..]`, n 1..=700.
    tables: Vec<[i16; 2]>,
}

impl std::fmt::Debug for Jelly {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Jelly").finish_non_exhaustive()
    }
}

impl Default for Jelly {
    fn default() -> Jelly {
        Jelly::new()
    }
}

impl Jelly {
    /// The tables and the `doit` replay with the palimpsest guard.
    pub fn new() -> Jelly {
        Jelly::build(true)
    }

    fn build(guard: bool) -> Jelly {
        let (fy1, fy2) = spring_tables();
        let (t1, t2) = interpolate_800(&fy1, &fy2);
        let tables = replay(&t1, &t2, guard);
        Jelly {
            fy1,
            fy2,
            scrolls: entry_scrolls(),
            tables,
        }
    }

    /// The classic entry's display offset s at whole tick `tick` (400 at 0,
    /// the 83 scrolls at 1–83, 0 at 84); `None` for doit ticks.
    pub fn entry_s(&self, tick: i64) -> Option<i32> {
        match tick {
            ..=0 => Some(HEIGHT as i32),
            1..=83 => Some(i32::from(self.scrolls[(tick - 1) as usize])),
            84 => Some(0),
            _ => None,
        }
    }

    /// [`Jelly::entry_s`] scaled to the output: `⌊s·k⌋`. The shader maps any
    /// output row r to memory row `r + ⌊s·k⌋` at width 184, black outside
    /// 0–399 (spec §4.5).
    pub fn entry_offset(&self, tick: i64, k: f64) -> Option<i32> {
        self.entry_s(tick).map(|s| scaled_offset(s, k))
    }

    /// `doit`'s counter at a doit tick: `min(T − 84, 700)`.
    pub fn counter(tick: i64) -> i64 {
        (tick - (DOIT_FIRST_TICK - 1)).clamp(1, FRAME_CAP)
    }

    /// The row table at a doit tick (T ≥ 85): rows −160..399, `(b, a)` or
    /// [`BLACK`].
    ///
    /// # Panics
    /// On an entry tick (T ≤ 84), which has no table.
    pub fn classic_rows(&self, tick: i64) -> &[[i16; 2]] {
        assert!(
            tick >= DOIT_FIRST_TICK,
            "tick {tick} is an entry tick: no row table"
        );
        let n = Jelly::counter(tick) as usize;
        &self.tables[(n - 1) * ROWS..n * ROWS]
    }

    /// The classic 320×400 index screen at whole tick `tick`, k = 1: the
    /// port's `.idx` dump.
    pub fn classic_indices(&self, strip: &Picture, tick: i64) -> Vec<u8> {
        let strip_row = |m: usize| &strip.pixels[m * STRIP_WIDTH..(m + 1) * STRIP_WIDTH];
        let mut out = vec![0u8; WIDTH * HEIGHT];
        let rows = self.entry_s(tick).map_or_else(
            || {
                self.classic_rows(tick)[(-ROW_MIN) as usize..]
                    .iter()
                    .map(|&e| Row::of(e))
                    .collect::<Vec<_>>()
            },
            |s| {
                (0..HEIGHT as i32)
                    .map(|r| {
                        let m = r + s;
                        if m < HEIGHT as i32 {
                            Row::Drawn {
                                b: m as i16,
                                a: REST_WIDTH as i16,
                            }
                        } else {
                            Row::Black
                        }
                    })
                    .collect()
            },
        );
        for (row, line) in rows.iter().zip(out.as_chunks_mut::<WIDTH>().0) {
            if let Row::Drawn { b, a } = *row {
                let src = strip_row(b as usize);
                for (x, px) in line.iter_mut().enumerate() {
                    *px = zoom_byte(src, i32::from(a), x as i32);
                }
            }
        }
        out
    }

    /// The spring at counter f (real), through the 200-step tables at f/4
    /// (spec §4.5, ruling JL5), in rows; f is held after 511 as classic.
    fn spring_at(&self, f: f64) -> (f64, f64) {
        let p = (f.min(FREEZE_AFTER as f64) / 4.0).max(0.0);
        let i = (p.floor() as usize).min(198);
        let w = p - i as f64;
        let lerp = |t: &[i16; 200]| (f64::from(t[i]) * (1.0 - w) + f64::from(t[i + 1]) * w) / 16.0;
        (lerp(&self.fy1), lerp(&self.fy2))
    }

    /// The smooth state at real time `t` ticks (spec §4.5): the closed-form
    /// entry `s = max(0, (25600 − 64t − 3t(t − 1))/64)` with the picture at
    /// rest to 84, linear from (0, 400) to the counter-1 state over 84–85,
    /// then the spring at `(t − 84)/4`.
    pub fn smooth(&self, t: f64) -> Smooth {
        let rest = (0.0, f64::from(HEIGHT as i32));
        let t = t.max(0.0);
        let last_entry = (DOIT_FIRST_TICK - 1) as f64;
        if t <= last_entry {
            let s = ((25600.0 - 64.0 * t - 3.0 * t * (t - 1.0)) / 64.0).max(0.0);
            return Smooth {
                y1: rest.0,
                y2: rest.1,
                s,
            };
        }
        let (y1, y2) = if t < DOIT_FIRST_TICK as f64 {
            let w = t - last_entry;
            let (a1, a2) = self.spring_at(1.0);
            (rest.0 + (a1 - rest.0) * w, rest.1 + (a2 - rest.1) * w)
        } else {
            self.spring_at(t - last_entry)
        };
        Smooth { y1, y2, s: 0.0 }
    }
}

/// `doit` over rows −160..399 for counters 1..=700 (`JP.C:67-105`, the
/// port's `Jplogo::frame` and `draw_doit_frame`). Rows 0–399 start as the
/// init draw at 184 (`:204-210`), the rows above as black; every row's
/// `lasty`/`lasts` start at −1. With `guard`, a row whose `(b, a)` equals
/// what it last drew is not redrawn, even if it was cleared since (the
/// palimpsest, `:96-99`).
fn replay(t1: &[i32; 800], t2: &[i32; 800], guard: bool) -> Vec<[i16; 2]> {
    let mut screen = [BLACK; ROWS];
    for (y, entry) in screen[(-ROW_MIN) as usize..].iter_mut().enumerate() {
        *entry = [y as i16, REST_WIDTH as i16];
    }
    let mut last = [[-1i32; 2]; ROWS];
    let (mut y1, mut y2) = (0, 0);
    let mut tables = Vec::with_capacity(FRAME_CAP as usize * ROWS);
    for frame in 1..=FRAME_CAP {
        if frame <= FREEZE_AFTER {
            y1 = t1[frame as usize] / 16;
            y2 = t2[frame as usize] / 16;
        }
        for (i, (entry, last)) in screen.iter_mut().zip(&mut last).enumerate() {
            match doit_row(y1, y2, ROW_MIN + i as i32) {
                None => *entry = BLACK,
                Some((b, a)) => {
                    if !guard || *last != [b, a] {
                        *entry = [b as i16, a as i16];
                        *last = [b, a];
                    }
                }
            }
        }
        tables.extend_from_slice(&screen);
    }
    tables
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture;
    use sha2::{Digest, Sha256};

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn states() -> Vec<(i64, i32, i32)> {
        let (fy1, fy2) = spring_tables();
        let (t1, t2) = interpolate_800(&fy1, &fy2);
        (1..=FREEZE_AFTER)
            .map(|n| (n, t1[n as usize] / 16, t2[n as usize] / 16))
            .collect()
    }

    #[test]
    fn the_spring_is_the_sources() {
        let (fy1, fy2) = spring_tables();
        assert_eq!(&fy1[..6], &[500, 885, 1172, 1323, 1317, 1153]);
        assert_eq!(&fy2[..6], &[6368, 6370, 6354, 6338, 6322, 6306]);
        assert!(fy1[95..].iter().all(|&v| v == 0), "framey1[95:]");
        assert!(fy2[95..].iter().all(|&v| v == 6400), "framey2[95:]");

        let s = states();
        let min_y1 = s.iter().min_by_key(|v| v.1).unwrap();
        assert_eq!(*min_y1, (91, -132, 303));
        let max_y1 = s.iter().rev().max_by_key(|v| v.1).unwrap();
        assert_eq!((max_y1.0, max_y1.1), (11, 82));
        let min_h = s.iter().min_by_key(|v| v.2 - v.1).unwrap();
        assert_eq!((min_h.0, min_h.2 - min_h.1), (13, 313));
        assert_eq!((min_h.1, min_h.2), (82, 395));
        let max_h = s.iter().rev().max_by_key(|v| v.2 - v.1).unwrap();
        assert_eq!((max_h.0, max_h.2 - max_h.1), (43, 440));
        assert_eq!((max_h.1, max_h.2), (-64, 376));
        let settled = (0..s.len())
            .find(|&i| s[i..].iter().all(|&(_, a, b)| (a, b) == (0, 400)))
            .map(|i| s[i].0);
        assert_eq!(settled, Some(379));

        let (t1, t2) = interpolate_800(&fy1, &fy2);
        assert_eq!([t1[1], t1[2], t1[3]].map(|v| v / 16), [39, 47, 55]);
        assert_eq!([t2[1], t2[2], t2[3]].map(|v| v / 16), [398, 398, 398]);
    }

    #[test]
    fn the_entry_walks_83_rows() {
        let scrolls = entry_scrolls();
        assert_eq!(scrolls.len(), ENTRY_STEPS);
        assert_eq!(&scrolls[..4], &[399, 397, 396, 395]);
        assert_eq!(&scrolls[79..], &[23, 15, 6, 0]);
        assert!(
            scrolls.windows(2).all(|w| w[0] > w[1]),
            "strictly decreasing"
        );
    }

    #[test]
    fn the_widths_stay_in_164_224() {
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for (_, y1, y2) in states() {
            for y in ROW_MIN..HEIGHT as i32 {
                if let Some((b, a)) = doit_row(y1, y2, y) {
                    assert!((0..400).contains(&b));
                    lo = lo.min(a);
                    hi = hi.max(a);
                }
            }
        }
        assert_eq!((lo, hi), (164, 224));
    }

    #[test]
    fn classic_frames_hash_to_the_ports() {
        let strip = picture::jplogo_strip().unwrap();
        let jelly = Jelly::new();
        // The port's `--part jplogo` `jplogo_000T.idx` dumps.
        for (tick, want) in [
            (
                0,
                "eec19bc6af0b3b6dfb97a08782c65f4bb3c3203e789a015d2008b0d689ad08be",
            ),
            (
                1,
                "1c4c76c02fc2cf5de3f1958ff774dc0b46355be03d947b910b68996e136d057d",
            ),
            (
                40,
                "cc4e3540cb0d7970dfe6111e5c9045f8c9b33538034c2bd04c1d158060832307",
            ),
            (
                84,
                "201e9833044ab30a3d299ca63e055b8e5259fbae66205f5b158c4eb0e3659a6b",
            ),
            (
                85,
                "761ea8d923bb1fd2f83c81532e14559a8fd7897453d763b5ba46a003fcd2aec3",
            ),
            (
                100,
                "4db7d5aae50691cb3b211a057c6b9fa2280332d5b69cd6e9ded4e69088c3402f",
            ),
            (
                150,
                "f610b10d8215994e590d4fc7f8e3f086f49b99e284cd455d23021a93c94eb609",
            ),
            (
                235,
                "4017c3d60fc4cfe4744be167df7aabb409a48947dd6bbb214c25c9322ed253ce",
            ),
            (
                300,
                "0c777a1e79c34e1adec476945fcad0ecd06922d03bfa45e8f0d9c5f7fcea48b9",
            ),
            (
                378,
                "2ce2acc5821580568cf1b9e35a28ac59a52775c924c5f8a6b8b79cad9af107e3",
            ),
            // The palimpsest.
            (
                435,
                "afff3551ed37573bb8771cb312280b9b620b3cc55e50e2c13e5fd5efb1b59615",
            ),
            (
                462,
                "954ee2eb0768812402041b5c886bf458e200a6daf7211bbbdd41de38bf3a1a75",
            ),
            // = 84.
            (
                635,
                "201e9833044ab30a3d299ca63e055b8e5259fbae66205f5b158c4eb0e3659a6b",
            ),
        ] {
            assert_eq!(
                sha(&jelly.classic_indices(&strip, tick)),
                want,
                "tick {tick}"
            );
        }
    }

    #[test]
    fn the_guard_is_a_palimpsest() {
        let strip = picture::jplogo_strip().unwrap();
        let guarded = Jelly::new();
        let always = Jelly::build(false);
        let differ = |tick: i64| {
            guarded
                .classic_indices(&strip, tick)
                .iter()
                .zip(always.classic_indices(&strip, tick))
                .filter(|(a, b)| **a != *b)
                .count()
        };
        assert_eq!(differ(435), 185);
        assert_eq!(differ(210), 925);
        for tick in (85..=108).chain(445..=784) {
            assert_eq!(differ(tick), 0, "tick {tick}");
        }
        let changed = (85..=784).filter(|&t| differ(t) != 0).collect::<Vec<_>>();
        assert_eq!(changed.len(), 84);
        assert_eq!((changed[0], *changed.last().unwrap()), (109, 444));
        assert_eq!((85..=784).map(differ).max(), Some(925));
    }

    #[test]
    fn the_extra_rows_fly_above() {
        let strip = picture::jplogo_strip().unwrap();
        let jelly = Jelly::new();
        assert_eq!(Jelly::counter(175), 91);
        let rows = jelly.classic_rows(175);
        let row = |r: i32| Row::of(rows[(r - ROW_MIN) as usize]);
        for r in -132..0 {
            assert!(matches!(row(r), Row::Drawn { .. }), "row {r}");
        }
        assert_eq!(row(-133), Row::Black);
        assert_eq!(row(-132), Row::Drawn { b: 0, a: 184 });
        assert!(
            jelly.classic_rows(463)[..(-ROW_MIN) as usize]
                .iter()
                .all(|&e| e == BLACK)
        );
        // Rows 0–399 of the table are the classic screen.
        for tick in DOIT_FIRST_TICK..=784 {
            let mut screen = vec![0u8; WIDTH * HEIGHT];
            for (line, &e) in screen
                .as_chunks_mut::<WIDTH>()
                .0
                .iter_mut()
                .zip(&jelly.classic_rows(tick)[(-ROW_MIN) as usize..])
            {
                if let Row::Drawn { b, a } = Row::of(e) {
                    let src = &strip.pixels[b as usize * STRIP_WIDTH..][..STRIP_WIDTH];
                    for (x, px) in line.iter_mut().enumerate() {
                        *px = zoom_byte(src, i32::from(a), x as i32);
                    }
                }
            }
            assert!(screen == jelly.classic_indices(&strip, tick), "tick {tick}");
        }
    }

    #[test]
    fn the_entry_offsets() {
        let jelly = Jelly::new();
        let scrolls = entry_scrolls();
        assert_eq!(jelly.entry_offset(0, 1.0), Some(400));
        assert_eq!(jelly.entry_offset(1, 1.0), Some(399));
        assert_eq!(jelly.entry_offset(83, 1.0), Some(0));
        assert_eq!(jelly.entry_offset(84, 1.0), Some(0));
        assert_eq!(
            jelly.entry_offset(40, 1.778),
            Some((f64::from(scrolls[39]) * 1.778).floor() as i32)
        );
        assert_eq!(jelly.entry_offset(0, 1.778), Some(711));
        assert_eq!(jelly.entry_offset(85, 1.0), None);
        assert_eq!(jelly.entry_offset(85, 1.778), None);
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn smooth_is_continuous() {
        let jelly = Jelly::new();
        let sm = |t| jelly.smooth(t);
        assert_eq!(sm(0.0).s, 400.0);
        assert_eq!(sm(1.0).s, 399.0);
        assert!(close(sm(82.0).s, 426.0 / 64.0), "{}", sm(82.0).s);
        assert_eq!(sm(83.0).s, 0.0);
        assert_eq!(
            sm(84.0),
            Smooth {
                y1: 0.0,
                y2: 400.0,
                s: 0.0
            }
        );
        let (a, b) = (sm(84.0), sm(85.0));
        let h = sm(84.5);
        assert!(close(h.y1, (a.y1 + b.y1) / 2.0) && close(h.y2, (a.y2 + b.y2) / 2.0));
        assert!(close(b.y1, (500.0 + 0.25 * 385.0) / 16.0), "{}", b.y1);
        assert!(close(b.y2, (6368.0 + 0.25 * 2.0) / 16.0), "{}", b.y2);
        // The spring at f/4 settles at f 380 (step 95), one tick after
        // classic's counter 379 (spring_tables' step 94 is (−22, 6378)).
        let s463 = sm(463.0);
        assert!(
            close(s463.y1, -22.0 * 0.25 / 16.0)
                && close(s463.y2, (6378.0 * 0.25 + 6400.0 * 0.75) / 16.0)
        );
        for t in [464.0, 500.0, 595.0, 784.0, 10_000.0] {
            assert_eq!(
                sm(t),
                Smooth {
                    y1: 0.0,
                    y2: 400.0,
                    s: 0.0
                },
                "t {t}"
            );
        }
        // No jumps: every 1/64 tick the state moves by less than a few rows.
        let mut prev = sm(0.0);
        for i in 1..=(785 * 64) {
            let cur = sm(f64::from(i) / 64.0);
            assert!((cur.s - prev.s).abs() < 2.0, "s at {i}");
            assert!((cur.y1 - prev.y1).abs() < 1.0, "y1 at {i}");
            assert!((cur.y2 - prev.y2).abs() < 1.0, "y2 at {i}");
            prev = cur;
        }
        // On a doit tick, classic is the smooth spring within one tick of
        // phase: within the range of smooth over [T − 1, T + 1], give or take
        // the interpolation's truncating /3 (under 1/16 row).
        let (fy1, fy2) = spring_tables();
        let (t1, t2) = interpolate_800(&fy1, &fy2);
        for tick in DOIT_FIRST_TICK..=600 {
            let n = Jelly::counter(tick).min(FREEZE_AFTER) as usize;
            let c1 = f64::from(t1[n]) / 16.0;
            let range = |f: fn(&Smooth) -> f64| {
                let v = (0..=32)
                    .map(|j| f(&sm(tick as f64 - 1.0 + f64::from(j) / 16.0)))
                    .collect::<Vec<_>>();
                (
                    v.iter().cloned().fold(f64::MAX, f64::min),
                    v.iter().cloned().fold(f64::MIN, f64::max),
                )
            };
            let (lo, hi) = range(|s| s.y1);
            let tol = 1.0 / 16.0;
            assert!(lo - tol <= c1 && c1 <= hi + tol, "y1 tick {tick}");
            let c2 = f64::from(t2[n]) / 16.0;
            let (lo, hi) = range(|s| s.y2);
            assert!(lo - tol <= c2 && c2 <= hi + tol, "y2 tick {tick}");
        }
    }
}
