//! The star model in closed form (spec §4.1). The original's per-tick state
//! (the 1,024-entry star table, its RNG and `starlimit`) reduces to formulas
//! of the slot and the pass, except the random `(x, y)` of each life, which
//! [`Lives::replay`] draws once. Adapted from the port's
//! `bins/secondreality/src/parts/ddstars.rs` (`Ddstars::initial_stars`,
//! `star_pass`, `project`); its stateful form is this module's test oracle.

use crate::tables::{Lcg, muldiv, planes};

/// `STARS2 equ 1024`: the table, and the entries `staradd2` walks.
pub const STARS: usize = 1024;
/// `STARS equ 512`: the entries `staradd` walks.
const STARS_ONE: usize = 512;
/// `init_stars`' 100 opening passes are passes -100 … -1.
pub const FIRST_PASS: i32 = -100;
/// The last pass a frame of the part (tick 5,169) shows.
pub const LAST_PASS: i32 = 5169;
/// `staradd` passes run to 899; `staradd2` from 1200 (`STARS.ASM:670-676`).
const LAST_ONE: i32 = 899;
const FIRST_TWO: i32 = 1200;
/// `starframe` 1500 sets `starlimit` to 1,024 before pass 1499's step.
const LIMIT_RESET: i32 = 1499;

/// A pass's routine: `staradd` (slots 0-511) or `staradd2` (0-1023).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    One,
    Two,
}

impl Kind {
    /// The entries the pass walks.
    pub fn entries(self) -> usize {
        match self {
            Kind::One => STARS_ONE,
            Kind::Two => STARS,
        }
    }
}

/// The pass `s`, if there is one.
pub fn kind(s: i32) -> Option<Kind> {
    match s {
        FIRST_PASS..=LAST_ONE => Some(Kind::One),
        FIRST_TWO.. => Some(Kind::Two),
        _ => None,
    }
}

/// The number of passes `<= s` that walk slot `i`.
pub fn walks(i: usize, s: i32) -> u32 {
    let one = if i < STARS_ONE && s >= FIRST_PASS {
        (s.min(LAST_ONE) - FIRST_PASS + 1) as u32
    } else {
        0
    };
    one + (s - FIRST_TWO + 1).max(0) as u32
}

/// `z` of the initial table: `(cx - 1) & 255` for `cx` 1024 … 1, four
/// descending sweeps.
pub fn z0(i: usize) -> u8 {
    ((STARS - 1 - i) & 255) as u8
}

/// The slot's depth after pass `s`: two less a walk, a byte.
pub fn depth(i: usize, s: i32) -> u8 {
    (u32::from(z0(i)).wrapping_sub(2 * walks(i, s)) & 255) as u8
}

/// Walk `w` respawns the slot (`sub bl,2; jc`: the byte wrapped), drawing
/// nothing: its depth before the walk is below 2.
pub fn respawns(i: usize, w: u32) -> bool {
    w >= 1 && (u32::from(z0(i)).wrapping_sub(2 * (w - 1)) & 255) < 2
}

/// The life the slot is in at walk `w`: 0 until the first respawn at walk
/// `z0 / 2 + 1`, then one more every 128 walks.
pub fn life(i: usize, w: u32) -> u32 {
    let first = u32::from(z0(i)) / 2 + 1;
    if w < first { 0 } else { (w - first) / 128 + 1 }
}

/// `starlimit` as pass `s` uses it (the gate `cmp bp,starlimit; jb`): `staradd`
/// lowers it by 1 from 512, `staradd2` by 4 from the 1,024 of `starframe` 1500.
pub fn limit(s: i32) -> u16 {
    match kind(s) {
        Some(Kind::One) => (411 - s).max(0) as u16,
        Some(Kind::Two) if s >= LIMIT_RESET => (1024 - 4 * (s - LIMIT_RESET + 1)).max(0) as u16,
        _ => 0,
    }
}

/// Every slot's lives' `(x, y)`: slot `i`'s are `xy[offset[i]..offset[i + 1]]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lives {
    pub offset: Vec<u32>,
    pub xy: Vec<[i16; 2]>,
}

impl Lives {
    /// The one replay: the initial table (`STARS.ASM:123-139`), then the
    /// respawns of passes -100 … `last`, in pass order and, within a pass, in
    /// slot order, each taking the next two RNG values.
    pub fn replay(last: i32) -> Lives {
        let mut rng = Lcg::new();
        let mut draw = || {
            (
                (rng.next() & 1023) as i16 - 512,
                (rng.next() & 1023) as i16 - 512,
            )
        };
        let mut slots: Vec<Vec<[i16; 2]>> = (0..STARS)
            .map(|_| {
                let (x, y) = draw();
                vec![[x, y]]
            })
            .collect();
        for s in FIRST_PASS..=last {
            let Some(k) = kind(s) else { continue };
            for (i, lives) in slots.iter_mut().enumerate().take(k.entries()) {
                if respawns(i, walks(i, s)) {
                    let (x, y) = draw();
                    lives.push([x, y]);
                }
            }
        }
        let mut offset = Vec::with_capacity(STARS + 1);
        let mut xy = Vec::new();
        for lives in &slots {
            offset.push(xy.len() as u32);
            xy.extend_from_slice(lives);
        }
        offset.push(xy.len() as u32);
        Lives { offset, xy }
    }

    /// The `(x, y)` of slot `i`'s life `l`. The replay must cover the pass
    /// the life is asked for: [`Lives::replay`]`(last)` holds the lives of
    /// passes up to `last` only, and a later life would read the next slot's
    /// (checked in debug builds).
    pub fn at(&self, i: usize, l: u32) -> [i16; 2] {
        debug_assert!(
            self.offset[i] + l < self.offset[i + 1],
            "slot {i} life {l}: the replay does not cover the pass"
        );
        self.xy[(self.offset[i] + l) as usize]
    }
}

/// One drawn star of a pass: its 200-line half-screen row, its column and its
/// index bits (1-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Event {
    pub row: i32,
    pub col: i32,
    pub planes: u8,
}

/// The slots pass `s` draws, with their depth and their life's `(x, y)`.
fn drawn(lives: &Lives, s: i32) -> impl Iterator<Item = (usize, u8, [i16; 2])> + '_ {
    let n = kind(s).map_or(0, Kind::entries);
    let gate = usize::from(limit(s));
    (0..n).filter_map(move |i| {
        let w = walks(i, s);
        if respawns(i, w) || n - i < gate {
            return None;
        }
        Some((i, depth(i, s), lives.at(i, life(i, w))))
    })
}

/// Pass `s`'s events, in slot order, for the tile `(a, b)` (`X = x + 1024a`,
/// `Y = y - 1024b`), through the integer projection (`STARS.ASM:294-313`,
/// `>>` the floor in `i32`). The original keeps rows 0-99 and columns 0-319;
/// `extended` keeps every row `<= 99`.
pub fn events(lives: &Lives, s: i32, tile: (i32, i32), extended: bool) -> Vec<Event> {
    drawn(lives, s)
        .filter_map(|(_, z, [x, y])| {
            let x = i32::from(x) + 1024 * tile.0;
            let y = i32::from(y) - 1024 * tile.1;
            project(z, x, y, extended).map(|(row, col)| Event {
                row,
                col,
                planes: planes(z),
            })
        })
        .collect()
}

/// The integer projection of `(x, y)` at depth `z` (`STARS.ASM:294-313`):
/// `(row, column)`, kept as [`events`] keeps them.
pub fn project(z: u8, x: i32, y: i32, extended: bool) -> Option<(i32, i32)> {
    let [mdy, mdx] = muldiv();
    let row = ((y * i32::from(mdy[usize::from(z)])) >> 14) + 100;
    let col = ((x * i32::from(mdx[usize::from(z)])) >> 14) + 160;
    let keep = row <= 99 && (extended || (row >= 0 && (0..=319).contains(&col)));
    keep.then_some((row, col))
}

/// Spec §4.7's head: slot `i`'s member at pass `s`, extrapolated `f` of a
/// pass along its ray (`z_c = z - 2f`), for the tile `(a, b)`. The top-half
/// position in reference units: `x = 160 + 288 X / D`, `y = 1.2 ρ - 0.3` with
/// `ρ = 100 + 216 Y / D` and `D = 150 + 4 z_c` (the bottom half mirrors it
/// about 119.7). `None` when pass `s` does not walk the slot or respawns it.
/// It ignores the gate (`limit`): smooth draws a gated member with opacity 0
/// (spec §4.7), which the caller applies.
pub fn smooth_position(
    lives: &Lives,
    i: usize,
    s: i32,
    f: f64,
    tile: (i32, i32),
) -> Option<[f64; 2]> {
    let k = kind(s)?;
    if i >= k.entries() {
        return None;
    }
    let w = walks(i, s);
    if respawns(i, w) {
        return None;
    }
    let [x, y] = lives.at(i, life(i, w));
    let x = f64::from(i32::from(x) + 1024 * tile.0);
    let y = f64::from(i32::from(y) - 1024 * tile.1);
    let d = 150.0 + 4.0 * (f64::from(depth(i, s)) - 2.0 * f);
    let rho = 100.0 + 216.0 * y / d;
    Some([160.0 + 288.0 * x / d, 1.2 * rho - 0.3])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::{Lcg, muldiv, planes};
    use std::sync::OnceLock;

    pub(crate) fn lives() -> &'static Lives {
        static LIVES: OnceLock<Lives> = OnceLock::new();
        LIVES.get_or_init(|| Lives::replay(LAST_PASS))
    }

    /// Every slot hidden (`y = 511` is below the horizon at every depth),
    /// except one slot whose every life is `(x, y)`, chosen so that it is at
    /// depth `z` in a gate-open pass; the events of that pass.
    fn planted(z: u8, x: i16, y: i16, extended: bool) -> Vec<Event> {
        let s = 2000;
        let i = (0..STARS)
            .find(|&i| depth(i, s) == z && !respawns(i, walks(i, s)))
            .expect("a slot at that depth");
        let per = 64u32;
        let offset = (0..=STARS as u32).map(|k| k * per).collect();
        let mut xy = vec![[0i16, 511]; STARS * per as usize];
        xy[i * per as usize..(i + 1) * per as usize].fill([x, y]);
        let lives = Lives { offset, xy };
        events(&lives, s, (0, 0), extended)
    }

    fn at(z: u8, x: i16, y: i16, extended: bool) -> Option<(i32, i32)> {
        let e = planted(z, x, y, extended);
        assert!(e.len() <= 1);
        e.first().map(|e| (e.row, e.col))
    }

    #[test]
    fn the_projection_bounds() {
        // Port test `the_projection_places_the_star_and_clips_at_the_sources_bounds`.
        assert_eq!(at(0, 0, -69, false), Some((0, 160)));
        assert_eq!(at(0, 0, -70, false), None, "row -1, 65,535 as a u16");
        assert_eq!(at(0, 0, 0, false), None, "row 100");
        assert_eq!(at(0, -83, -1, false), Some((98, 0)));
        assert_eq!(at(0, 83, -1, false), Some((98, 319)));
        assert_eq!(at(0, 84, -1, false), None, "column 321");
        assert_eq!(at(0, -84, -1, false), None, "column -2");
        // A drawn star is never at z 254 or 255 (those follow a respawn, which
        // draws nothing), so the far bound goes through `project` itself.
        assert_eq!(project(255, -512, -512, false), Some((5, 34)));
        assert_eq!(project(255, 512, -512, false), Some((5, 286)));
        assert!(
            (0..STARS).all(|i| depth(i, 2000) < 254 || respawns(i, walks(i, 2000))),
            "254 and 255 only after a respawn"
        );
        assert_eq!(at(253, -512, -512, false), Some((4, 33)));
        assert_eq!(planted(253, -512, -512, false)[0].planes, 1);
        // Extended: only row <= 99.
        assert_eq!(at(0, 0, -512, true), Some((-638, 160)));
        assert_eq!(at(0, 511, -1, true), Some((98, 1141)));
        assert_eq!(at(0, -512, -1, true), Some((98, -824)));
        assert_eq!(at(0, 0, 0, true), None, "row 100");
    }

    /// The port's `Star` and `star_pass` (`ddstars.rs`), with `starlimit`
    /// set to 1,024 before pass 1499: the write list of every pass.
    /// One pass's writes: (row, column, planes), in slot order.
    type Writes = Vec<(i32, i32, u8)>;

    fn port_passes(last: i32) -> Vec<(i32, Writes)> {
        #[derive(Clone, Copy)]
        struct Star {
            z: u8,
            x: i16,
            y: i16,
        }
        let mut rng = Lcg::new();
        let mut stars: Vec<Star> = (1..=1024usize)
            .rev()
            .map(|cx| {
                let z = (cx as u8).wrapping_sub(1);
                let x = (rng.next() & 1023) as i32 - 512;
                let y = (rng.next() & 1023) as i32 - 512;
                Star {
                    z,
                    x: x as i16,
                    y: y as i16,
                }
            })
            .collect();
        let mut starlimit: u16 = 512;
        let [mdy, mdx] = muldiv();
        let mut out = Vec::new();
        for s in -100..=last {
            if s == 1499 {
                starlimit = 1024;
            }
            let two = match s {
                -100..=899 => false,
                1200.. => true,
                _ => continue,
            };
            let entries = if two { 1024 } else { 512 };
            let mut limit = starlimit;
            if two {
                if limit != 0 {
                    limit = limit.wrapping_sub(4);
                }
            } else {
                limit = limit.saturating_sub(1);
            }
            let mut writes = Vec::new();
            for (index, star) in stars.iter_mut().enumerate().take(entries) {
                let bp = (entries - index) as u16;
                let old_z = star.z;
                let z = old_z.wrapping_sub(2);
                star.z = z;
                if old_z < 2 {
                    star.x = ((rng.next() & 1023) as i32 - 512) as i16;
                    star.y = ((rng.next() & 1023) as i32 - 512) as i16;
                    continue;
                }
                if bp < limit {
                    continue;
                }
                let row = ((i32::from(star.y) * i32::from(mdy[usize::from(z)])) >> 14) as u16;
                let row = row.wrapping_add(100);
                if row > 99 {
                    continue;
                }
                let col = ((i32::from(star.x) * i32::from(mdx[usize::from(z)])) >> 14) as u16;
                let col = col.wrapping_add(160);
                if col > 319 {
                    continue;
                }
                writes.push((i32::from(row), i32::from(col), planes(z)));
            }
            starlimit = limit;
            out.push((s, writes));
        }
        out
    }

    #[test]
    fn the_closed_form_is_the_stateful_replay() {
        let lives = lives();
        let port = port_passes(LAST_PASS);
        assert_eq!(port.len(), 1000 + (LAST_PASS - 1199) as usize);
        let mut index = port.iter();
        for s in FIRST_PASS..=LAST_PASS {
            let ours: Writes = events(lives, s, (0, 0), false)
                .iter()
                .map(|e| (e.row, e.col, e.planes))
                .collect();
            if kind(s).is_none() {
                assert!(ours.is_empty(), "pass {s} does not exist");
                continue;
            }
            let (ps, writes) = index.next().unwrap();
            assert_eq!(*ps, s);
            assert_eq!(&ours, writes, "pass {s}");
        }
        assert!(index.next().is_none());
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "the replay does not cover the pass")]
    fn a_life_past_the_replay_is_caught() {
        let short = Lives::replay(1000);
        short.at(0, life(0, walks(0, LAST_PASS)));
    }

    #[test]
    fn walks_limits_and_lives() {
        assert_eq!(walks(0, 5169), 4970);
        assert_eq!(walks(600, 5169), 3970);
        assert_eq!(walks(0, -101), 0);
        assert_eq!(walks(0, -100), 1);
        assert_eq!(walks(600, 1199), 0);
        assert_eq!((z0(0), z0(1023), z0(256)), (255, 0, 255));
        let at = [-100, -1, 0, 411, 899, 1200, 1498, 1499, 1500, 1753, 1754];
        assert_eq!(at.map(limit), [511, 412, 411, 0, 0, 0, 0, 1020, 1016, 4, 0]);
        assert_eq!(kind(-101), None);
        assert_eq!(kind(-100), Some(Kind::One));
        assert_eq!(kind(899), Some(Kind::One));
        assert_eq!(kind(900), None);
        assert_eq!(kind(1199), None);
        assert_eq!(kind(1200), Some(Kind::Two));
        // The first respawn is at walk z0/2 + 1, then every 128.
        assert!(!respawns(0, 127) && respawns(0, 128) && respawns(0, 256));
        assert_eq!(
            [life(0, 127), life(0, 128), life(0, 255), life(0, 256)],
            [0, 1, 1, 2]
        );
        assert!(respawns(1023, 1) && life(1023, 0) == 0 && life(1023, 1) == 1);

        let lives = lives();
        assert_eq!(lives.offset.len(), STARS + 1);
        assert_eq!(lives.xy.len(), 36_784);
        assert_eq!(*lives.offset.last().unwrap() as usize, lives.xy.len());
        let per: Vec<u32> = lives.offset.windows(2).map(|w| w[1] - w[0]).collect();
        assert_eq!((per.iter().min(), per.iter().max()), (Some(&32), Some(&40)));
        // Every walk's life index is inside the slot's lives.
        for (i, n) in per.iter().enumerate() {
            assert_eq!(life(i, walks(i, LAST_PASS)) + 1, *n, "slot {i}");
        }
    }

    #[test]
    fn smooth_members_meet_at_the_tick() {
        let lives = lives();
        let (i, s) = (0, 2899);
        assert!(!respawns(i, walks(i, s + 1)));
        for tile in [(0, 0), (-1, 1), (1, 0)] {
            let a = smooth_position(lives, i, s, 1.0 - 1e-9, tile).unwrap();
            let b = smooth_position(lives, i, s + 1, 0.0, tile).unwrap();
            assert!(
                (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6,
                "{a:?} {b:?}"
            );
        }
        // At f = 0 it is the continuous projection at the pass's depth: a
        // star at z 0 and (511, -1) is at D = 150.
        let one = Lives {
            offset: (0..=STARS as u32).map(|k| 64 * k).collect(),
            xy: vec![[511, -1]; 64 * STARS],
        };
        let j = (0..STARS)
            .find(|&j| depth(j, 2000) == 0 && !respawns(j, walks(j, 2000)))
            .unwrap();
        let p = smooth_position(&one, j, 2000, 0.0, (0, 0)).unwrap();
        assert!((p[0] - (160.0 + 288.0 * 511.0 / 150.0)).abs() < 1e-9);
        assert!((p[1] - (1.2 * (100.0 - 216.0 / 150.0) - 0.3)).abs() < 1e-9);
        // The tile offsets: X + 1024a, Y - 1024b.
        let q = smooth_position(&one, j, 2000, 0.0, (1, 1)).unwrap();
        assert!((q[0] - (160.0 + 288.0 * 1535.0 / 150.0)).abs() < 1e-9);
        assert!((q[1] - (1.2 * (100.0 - 216.0 * 1025.0 / 150.0) - 0.3)).abs() < 1e-9);
        // No pass, no member; a respawning walk, no member.
        assert!(smooth_position(lives, 0, 1000, 0.0, (0, 0)).is_none());
        assert!(smooth_position(lives, 600, 500, 0.0, (0, 0)).is_none());
        let r = (FIRST_PASS..=LAST_PASS)
            .find(|&s| kind(s).is_some() && respawns(5, walks(5, s)))
            .unwrap();
        assert!(smooth_position(lives, 5, r, 0.0, (0, 0)).is_none());
    }
}
