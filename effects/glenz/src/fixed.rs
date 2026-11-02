//! Classic's first-solid facing and shade at whole frames, in the source's
//! integers (spec §4.4 "Front, back and shade"; §4.5 "Colours").
//!
//! The drawn geometry stays the floating-point [`crate::geometry`] path; only
//! which faces are front and how bright their groups are come from here, so
//! classic's colours are the port's to the 6-bit unit. A float projection
//! rounds differently from the source's `>> 15` matrix words, truncating
//! divides and word-pixel cross, and lands a face's shade a step or two off
//! (F 841 face 2: float 38 where the source has 36).
//!
//! Adapted from the port's `bins/secondreality/src/parts/glenz/math.rs`
//! (`matrix_yxz`, `rotate`, `project`, `clip_y`), `mod.rs` (`draw_objects`,
//! `draw_object`) and `poly.rs` (`cross`, `ColourState::visible_face`'s
//! shade).

use crate::model::TRIANGLES;
use crate::physics::MainFrame;
use crate::tables::{CIRCLE, cos, sin};

/// `ZZZ` (`MAIN.C:57`): `points`' corners ±100·ZZZ, apexes ±170·ZZZ.
const ZZZ: i32 = 50;
const CORNER: i32 = 100 * ZZZ;
const APEX: i32 = 170 * ZZZ;
/// `points` (`MAIN.C:60-74`), as words.
const POINTS: [[i32; 3]; 14] = [
    [-CORNER, -CORNER, -CORNER],
    [CORNER, -CORNER, -CORNER],
    [CORNER, CORNER, -CORNER],
    [-CORNER, CORNER, -CORNER],
    [-CORNER, -CORNER, CORNER],
    [CORNER, -CORNER, CORNER],
    [CORNER, CORNER, CORNER],
    [-CORNER, CORNER, CORNER],
    [0, 0, -APEX],
    [0, 0, APEX],
    [APEX, 0, 0],
    [-APEX, 0, 0],
    [0, APEX, 0],
    [0, -APEX, 0],
];
/// `zpos` (`MAIN.C:277`).
const ZPOS: i16 = 7500;
/// `ccliplist`'s floor, while `frame < 800` (`MAIN.C:612`).
const FLOOR: i32 = 1500;
const CLIP_UNTIL: usize = 800;
/// `rx`, `ry` step and wrap (`MAIN.C:419-421`).
const RX_STEP: usize = 32;
const RY_STEP: usize = 7;
const ANGLE_WRAP: usize = 3 * CIRCLE;
/// `init320x200` (`VID.ASM:199-218`).
const MUL_X: i64 = 256;
const MUL_Y: i64 = 213;
const ADD_X: i16 = 160;
const ADD_Y: i16 = 130;
const MIN_Z: i32 = 128;

/// `imul` / `shld dx,ax,1`: the product `>> 15` as a word.
fn mul15(a: i16, b: i16) -> i16 {
    ((i32::from(a) * i32::from(b)) >> 15) as i16
}

/// `checkdeg` (`MATH.ASM:17-28`): wrap into 0..3599.
fn checkdeg(mut angle: i16) -> usize {
    while angle as u16 >= CIRCLE as u16 {
        angle = if angle < CIRCLE as i16 {
            angle.wrapping_add(CIRCLE as i16)
        } else {
            angle.wrapping_sub(CIRCLE as i16)
        };
    }
    angle as usize
}

/// `cmatrix_yxz` over `calcmatrix` (`MATH.ASM:30-159`): nine words, the
/// second angle in the X slot, in the source's product order.
fn matrix_yxz(a0: i16, a1: i16, a2: i16) -> [i16; 9] {
    let (x, y, z) = (checkdeg(a1), checkdeg(a0), checkdeg(a2));
    let (sx, cx) = (sin(x), cos(x));
    let (sy, cy) = (sin(y), cos(y));
    let (sz, cz) = (sin(z), cos(z));
    let m0a = mul15(cy, cz);
    let m14 = mul15(sy, sz).wrapping_sub(mul15(m0a, sx));
    let t = mul15(sx, sy);
    let m0 = m0a.wrapping_sub(mul15(sz, t));
    let m2 = mul15(cz, t).wrapping_add(mul15(cy, sz));
    let m12 = mul15(sx, mul15(cy, sz)).wrapping_add(mul15(sy, cz));
    let m6 = mul15(cx, sz).wrapping_neg();
    let m8 = mul15(cx, cz);
    let m4 = mul15(cx, sy).wrapping_neg();
    let m16 = mul15(cx, cy);
    [m0, m2, m4, m6, m8, sx, m12, m14, m16]
}

/// `rotlist` (`VEC.ASM:87-168`): 64-bit sums `>> 15` kept to 32 bits; x from
/// words 0/2/4, y from 12/14/16, z from 6/8/10; a wrapping translation.
fn rotate(p: [i32; 3], m: &[i16; 9], add: [i32; 3]) -> [i32; 3] {
    let row = |w: usize| {
        let sum = i64::from(m[w]) * i64::from(p[0])
            + i64::from(m[w + 1]) * i64::from(p[1])
            + i64::from(m[w + 2]) * i64::from(p[2]);
        (sum >> 15) as i32
    };
    [
        row(0).wrapping_add(add[0]),
        row(6).wrapping_add(add[1]),
        row(3).wrapping_add(add[2]),
    ]
}

/// `projlist` (`VEC.ASM:170-232`): truncating divides by `max(z, 128)`, the
/// quotient's low word plus the centre.
fn project([x, y, z]: [i32; 3]) -> (i16, i16) {
    let z = i64::from(z.max(MIN_Z));
    let sy = ((i64::from(y) * MUL_Y / z) as i32 as i16).wrapping_add(ADD_Y);
    let sx = ((i64::from(x) * MUL_X / z) as i32 as i16).wrapping_add(ADD_X);
    (sx, sy)
}

/// `checkhiddenbx` (`VEC.ASM:275-300`): word differences, 32-bit products.
fn cross([(x0, y0), (x1, y1), (x2, y2)]: [(i16, i16); 3]) -> i32 {
    let first = i32::from(x0.wrapping_sub(x1)) * i32::from(y0.wrapping_sub(y2));
    let second = i32::from(y0.wrapping_sub(y1)) * i32::from(x0.wrapping_sub(x2));
    first.wrapping_sub(second)
}

/// The first solid's 24 crosses at whole frame `k` (negative is a back
/// face), `None` while `xscale <= 4` (`MAIN.C:595`).
pub fn first_crosses(frames: &[MainFrame], k: usize) -> Option<[i32; 24]> {
    let m = &frames[k];
    if m.xscale <= 4 {
        return None;
    }
    let rx = (RX_STEP * k % ANGLE_WRAP) as i16;
    let ry = (RY_STEP * k % ANGLE_WRAP) as i16;
    let rotation = matrix_yxz(rx, ry, 0);
    let s = |v: i16| v.wrapping_mul(64);
    let scale = [s(m.xscale), 0, 0, 0, s(m.yscale), 0, 0, 0, s(m.zscale)];
    let add = [
        i32::from(m.oxp),
        i32::from(m.ypos.wrapping_add(1500).wrapping_add(m.oyp)),
        i32::from(ZPOS.wrapping_add(m.ozp)),
    ];
    let projected = POINTS.map(|p| {
        let mut q = rotate(rotate(p, &rotation, [0; 3]), &scale, add);
        if k < CLIP_UNTIL {
            q[1] = q[1].min(FLOOR);
        }
        project(q)
    });
    Some(TRIANGLES.map(|t| cross(t.map(|i| projected[i]))))
}

/// A front face's shade (`VEC.ASM:430-446`): `low16(cross >> 7)` at
/// `lightshift` 9; otherwise `ax1 = low16(cross >> 8)` plus the `shrd` of
/// `(high16(cross), ax1)` by one, a 16-bit sum. Clamped signed to 0..=63.
pub fn shade(cross: i32, lightshift: i16) -> u8 {
    let s = if lightshift == 9 {
        (cross >> 7) as i16
    } else {
        let ax1 = (cross >> 8) as i16;
        let ax2 = (((ax1 as u16) >> 1) | (((cross >> 16) as u16) << 15)) as i16;
        ax1.wrapping_add(ax2)
    };
    s.clamp(0, 63) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The port's `math.rs` hand-computed words (`matrix_yxz(300, 700, 1100)`
    /// and the 90° X slot).
    #[test]
    fn the_matrix_is_the_ports() {
        assert_eq!(
            matrix_yxz(300, 700, 1100),
            [
                -24170, 21399, -5603, -10530, -3833, 30791, 19452, 24514, 9705
            ]
        );
        assert_eq!(
            matrix_yxz(0, 900, 0),
            [32766, 0, 0, 0, 0, 32767, 0, -32765, 0]
        );
        assert_eq!(matrix_yxz(0, 3 * 3600 + 123, 0), matrix_yxz(0, 123, 0));
    }

    /// The port's `poly.rs` cross cases and the shade's shifts, including the
    /// `shrd` quirk: from `cross ≥ 65536` the high word sets the sign bit.
    #[test]
    fn cross_and_shade_are_the_sources() {
        assert_eq!(cross([(0, 0), (10, 0), (0, 10)]), 100);
        assert_eq!(cross([(5, 2), (1, 7), (9, 4)]), -28);
        assert_eq!(cross([(-32768, 0), (32767, 0), (0, 32767)]), -32767);
        assert_eq!(shade(383, 9), 2);
        assert_eq!(shade(1000, 10), 3 + 1);
        assert_eq!(shade(6656, 10), 26 + 13);
        assert_eq!(shade(-50, 9), 0);
        assert_eq!(shade(20000, 9), 63);
        assert_eq!(shade(60000, 10), 63);
        assert_eq!(shade(70000, 10), 0);
    }

    /// Over the whole run the first solid's crosses stay far below the
    /// `shrd` quirk's 65,536 (the largest is 7,206).
    #[test]
    fn crosses_stay_below_the_shrd_quirk() {
        let frames = crate::physics::replay(crate::palette::picture_backpal());
        let max = (1..frames.len())
            .filter_map(|k| first_crosses(&frames, k))
            .flatten()
            .max()
            .unwrap();
        assert!((5_000..65_536).contains(&max), "{max}");
    }

    #[test]
    fn projection_truncates_toward_zero_and_clamps_z() {
        assert_eq!(project([0, 0, 7500]), (160, 130));
        assert_eq!(project([-7, -7, 3000]), (160, 130));
        assert_eq!(project([128, 0, 64]), (416, 130));
    }
}
