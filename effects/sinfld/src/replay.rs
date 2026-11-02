//! The port's camera loop, replayed once (spec §4.1), and the flip's picture
//! times (spec §3). Adapted from the port:
//! `SecondRealityRust/bins/secondreality/src/parts/coman.rs` (`Coman::render`,
//! `Coman::iteration`).

use crate::tables::SIN1024;

/// Renders the part runs: k = 0..=1005 (the break fires before render 1006).
pub const SHOTS: usize = 1006;
/// The first render that reads `musplus` in (−30, 0): `startrise` rises.
pub const RISE_FIRST: usize = 917;
/// The last picture shown: 1004 holds through the end (tick 2014's break).
pub const LAST_SHOWN: usize = 1004;

/// `MAIN.C:48`: `startrise`'s initial and maximum value.
const STARTRISE_MAX: i32 = 160;
/// `MAIN.C:66`: `startrise` falls while `frame < 400`.
const FALL_FRAMES: i32 = 400;
/// `MAIN.C:85-98`: the field of view's forward component.
const FORWARD: i32 = 160;

/// What render k uses. `xw`/`yw` are the cursors before render k's own
/// advance (`MAIN.C:84`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shot {
    pub k: usize,
    pub tick: i64,
    pub rot2: i32,
    pub rot: i32,
    pub r: i32,
    pub xw: i32,
    pub yw: i32,
    pub sr: i32,
}

/// The tick render k runs on: two vblanks a render, plus the two extra
/// waits of the frame-4 palette re-upload (`MAIN.C:69-72`).
pub fn tick(k: usize) -> i64 {
    let k = k as i64;
    if k <= 2 { 2 * k } else { 2 * k + 2 }
}

/// The picture displayed at whole tick `t`: picture k shows from
/// `tick(k + 1)` until `tick(k + 2)`; none before tick 2 (the cleared page).
pub fn shown(t: i64) -> Option<usize> {
    let m = if t < 8 {
        (t / 2).min(2)
    } else {
        ((t - 2) / 2).min(SHOTS as i64 - 1)
    };
    (m >= 1).then(|| (m - 1) as usize)
}

/// The port's loop, step for step: the `frepeat` inner bodies (the rise
/// while `−30 < musplus < 0`, the fall while `frame < 400`), the sine of a
/// sine heading, and the cursors advanced by the centre column's
/// truncated step.
pub fn replay() -> Vec<Shot> {
    let sin = |at: i32| i32::from(SIN1024[(at & 1023) as usize]);
    let (mut rot2, mut rot, mut xw, mut yw) = (0i32, 0i32, 0i32, 0i32);
    let (mut sr, mut frame, mut frepeat) = (STARTRISE_MAX, 0i32, 1);
    let mut shots = Vec::with_capacity(SHOTS);
    for k in 0..SHOTS {
        // Renders 917..=1005 read `musplus` −29 down to −8.
        let rising = k >= RISE_FIRST;
        for _ in 0..frepeat {
            if rising && sr < STARTRISE_MAX {
                sr += 1;
            }
            if frame < FALL_FRAMES && sr > 0 {
                sr -= 1;
            }
        }
        rot2 += 4;
        rot += sin(rot2) / 15;
        let r = rot >> 3;
        shots.push(Shot {
            k,
            tick: tick(k),
            rot2,
            rot,
            r,
            xw,
            yw,
            sr,
        });
        // Column a == 80 (x = 0): `xa = 160·rsin/256`, `ya = 160·rcos2/256`.
        xw += 4 * (FORWARD * sin(r) / 256);
        yw += 4 * (FORWARD * sin(r + 177 + 256) / 256);
        frame += 2;
        frepeat = 2;
    }
    shots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_replay_matches_the_port() {
        let shots = replay();
        assert_eq!(shots.len(), SHOTS);
        // (k, tick, rot, r, xw, yw, sr): spec §4.1's table.
        for (k, tick, rot, r, xw, yw, sr) in [
            (0, 0, 0, 0, 0, 0, 159),
            (1, 2, 0, 0, 0, 296, 157),
            (3, 8, 2, 0, 0, 888, 153),
            (22, 46, 101, 12, 252, 6_220, 115),
            (80, 162, 944, 118, 13_192, 10_364, 0),
            (500, 1_002, 18, 2, 147_020, -10_108, 0),
            (917, 1_836, 1_235, 154, 269_024, -18_600, 2),
            (972, 1_946, 444, 55, 290_432, -24_976, 112),
            (996, 1_994, 129, 16, 293_592, -20_948, 160),
            (1005, 2_012, 54, 6, 293_956, -18_644, 160),
        ] {
            let s = shots[k];
            assert_eq!(
                (s.k, s.tick, s.rot, s.r, s.xw, s.yw, s.sr),
                (k, tick, rot, r, xw, yw, sr),
                "shot {k}"
            );
        }
        for s in &shots {
            assert_eq!(s.rot2, 4 * (s.k as i32 + 1));
            assert_eq!(s.tick, tick(s.k));
        }
    }

    #[test]
    fn pictures_follow_the_flip() {
        let want = [
            (0, None),
            (1, None),
            (2, Some(0)),
            (3, Some(0)),
            (4, Some(1)),
            (7, Some(1)),
            (8, Some(2)),
            (9, Some(2)),
            (10, Some(3)),
            (2012, Some(LAST_SHOWN)),
            (2014, Some(LAST_SHOWN)),
            (3000, Some(LAST_SHOWN)),
        ];
        for (t, k) in want {
            assert_eq!(shown(t), k, "T {t}");
        }
        assert_eq!((tick(2), tick(3), tick(1005)), (4, 8, 2012));
        // Picture k shows from tick(k + 1).
        for k in 0..LAST_SHOWN {
            assert_eq!(shown(tick(k + 1)), Some(k), "picture {k}");
        }
        assert_eq!(RISE_FIRST, 917);
    }
}
