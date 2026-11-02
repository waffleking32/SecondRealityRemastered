//! The interference rings (spec §4.2): the two analytic pictures, their
//! lookup table, the two passes' parameters and the classic integer model.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/techno/`
//! `interference.rs` (`first_pass_iteration`, `second_pass_iteration`,
//! `interference_draw`), `tables.rs` (`PAL0/1/2`, `power_table`) and `mod.rs`
//! (`flash_apply`), as the closed forms of the spec. The pictures `PIC.EGA`
//! and `CIRCLE2.EGA` are replaced by [`phase`] and [`ring`].

use srr_core::Style;

use crate::sin1024::SIN1024;

/// `KOEB.ASM`'s `pal0`: entry 0 is the blue, the other seven black.
pub const PAL0: [[u8; 3]; 8] = [
    [0, 30, 40],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
    [0, 0, 0],
];
/// `KOEA.ASM`'s `pal1`: `(v, v*8/9, v)`, the main field's colours.
pub const PAL1: [[u8; 3]; 8] = [
    [30, 26, 30],
    [60, 53, 60],
    [50, 44, 50],
    [40, 35, 40],
    [30, 26, 30],
    [20, 17, 20],
    [10, 8, 10],
    [0, 0, 0],
];
/// `KOEA.ASM`'s `pal2`: `(v, v*7/9, v)`, the colours under the overlay's ring.
pub const PAL2: [[u8; 3]; 8] = [
    [0, 0, 0],
    [10, 7, 10],
    [20, 15, 20],
    [30, 23, 30],
    [40, 31, 40],
    [50, 38, 50],
    [60, 46, 60],
    [30, 23, 30],
];

/// The first pass's first tick (n = 1).
pub const FIRST_TICK: i64 = 3;
/// The second pass's first tick (k = 0).
pub const SECOND_TICK: i64 = 259;
/// The first flash tick; the picture freezes at k = [`K_LAST`].
pub const FLASH_TICK: i64 = 1247;
/// One past the last ring tick.
pub const END_TICK: i64 = 1250;
/// The second pass's last k, held through the flash.
pub const K_LAST: i64 = FLASH_TICK - 1 - SECOND_TICK;

/// The lookup texture's side: entries cover d² in `0..LUT_SIDE²`.
pub const LUT_SIDE: u32 = 512;

/// A virtual pixel's squared distance from the centre of the original's
/// 640×400 mirrored screen. Outside it the formula simply continues.
pub fn dist2(x: i64, y: i64) -> i64 {
    let dx = if x <= 319 { 320 - x } else { x - 319 };
    let dy = if y <= 199 { 200 - y } else { y - 199 };
    dx * dx + dy * dy
}

/// The phase picture (`PIC.EGA`, planes 0–2): `⌊(d²)^0.7 / 16⌋ mod 8`, in f64.
pub fn phase(d2: i64) -> u8 {
    ((d2 as f64).powf(0.7) / 16.0).floor().rem_euclid(8.0) as u8
}

/// The ring picture (`CIRCLE2.EGA`, plane 3's source): `⌊isqrt(d²) / 12⌋ mod 2`.
pub fn ring(d2: i64) -> u8 {
    ((d2.isqrt() / 12) % 2) as u8
}

/// The classic lookup texture: entry d² is `phase | ring << 3`.
pub fn lut() -> Vec<u8> {
    (0..i64::from(LUT_SIDE * LUT_SIDE))
        .map(|d2| phase(d2) | ring(d2) << 3)
        .collect()
}

/// Which `do_interference` loop draws the tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// `KOEB.ASM`: the fixed window, no overlay, the fade.
    First,
    /// `KOEA.ASM`: the moving window and the wobbling overlay.
    Second,
}

/// One frame's ring parameters, in reference pixels and 6-bit colours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub pass: Pass,
    /// The main field's window origin: virtual X = scrn.x + x, Y = scrn.y + y.
    pub scrn: [f64; 2],
    /// The overlay's origin (`overx`, `oy`), before its −7 and the wobble.
    /// Zero in the first pass.
    pub over: [f64; 2],
    /// The wobble's sine index `7(k+1)`; row y reads index `wobble + 9(y+1)`.
    pub wobble: f64,
    /// The wobble's power, sp in 0..=15.
    pub power: f64,
    /// The palette shift: entry `(phase − shift) mod 8`. n, or k.
    pub shift: f64,
    /// The colours for indices 0–7 (the main field), by table entry, after
    /// fade and flash.
    pub lo: [[f32; 3]; 8],
    /// The colours for indices 8–15 (under the overlay's ring). Equal to `lo`
    /// in the first pass.
    pub hi: [[f32; 3]; 8],
}

fn sin(i: i64) -> i64 {
    i64::from(SIN1024[i.rem_euclid(1024) as usize])
}

/// `power0` (`KOE.C:173-211`, the port's `power_table`): `v·sp/15` truncated
/// toward zero, and `v` itself at sp 15.
pub fn power0(sp: i32, v: i32) -> i32 {
    if sp == 15 { v } else { v * sp / 15 }
}

/// The second pass's integer state at k: (scrnx, scrny), (overx, oy), sp.
fn second_pass_state(k: i64) -> ([i64; 2], [i64; 2], i64) {
    let s = 5 * k;
    let o = 211 + 7 * k;
    let scrn = [(sin(s) >> 2) + 160, (sin(s + 256) >> 2) + 100];
    let over = [(sin(o) >> 2) + 160, (sin(o + 256) >> 2) + 100];
    let sp = if k < 366 { 0 } else { ((k - 350) / 16).min(15) };
    (scrn, over, sp)
}

/// k for a second-pass tick, held at [`K_LAST`] through the flash.
fn classic_k(ticks: i64) -> i64 {
    (ticks - SECOND_TICK).min(K_LAST)
}

fn classic_flash(ticks: i64) -> i32 {
    match ticks {
        1247 => 32,
        1248 => 64,
        1249 => 192,
        _ => 0,
    }
}

fn check_tick(ticks: i64) {
    assert!(
        (FIRST_TICK..END_TICK).contains(&ticks),
        "tick {ticks} is outside the rings"
    );
}

/// The classic palettes (lo, hi) and shift at a whole tick.
fn classic_palettes(ticks: i64) -> ([[u8; 3]; 8], [[u8; 3]; 8], i64) {
    check_tick(ticks);
    if ticks < SECOND_TICK {
        let n = ticks - 2;
        let d = (2 * n).min(512) as i32;
        let fade = |v: u8| {
            let v = i32::from(v);
            (if d <= 256 {
                (v * d) >> 8
            } else {
                (v + d - 256).min(63)
            }) as u8
        };
        let lo = PAL0.map(|c| c.map(fade));
        (lo, lo, n)
    } else {
        let i = classic_flash(ticks);
        let flash = |v: u8| ((i32::from(v) * (256 - i) + 63 * i) >> 8) as u8;
        let lo = PAL1.map(|c| c.map(flash));
        let hi = PAL2.map(|c| c.map(flash));
        (lo, hi, classic_k(ticks))
    }
}

/// The colour index at reference pixel (x, y) and a whole tick: the full
/// integer model. The oracle for the GPU cell test.
pub fn classic_index(ticks: i64, x: i64, y: i64) -> u8 {
    check_tick(ticks);
    if ticks < SECOND_TICK {
        return phase(dist2(160 + x, 100 + y));
    }
    let k = classic_k(ticks);
    let (scrn, over, sp) = second_pass_state(k);
    let v = (sin(7 * (k + 1) + 9 * (y + 1)) >> 3) as i32;
    let ox = x + over[0] - 7 + i64::from(power0(sp as i32, v));
    phase(dist2(scrn[0] + x, scrn[1] + y)) + 8 * ring(dist2(ox, y + over[1]))
}

/// The 6-bit colour of colour index `index` at a whole tick.
pub fn classic_index_colour(ticks: i64, index: u8) -> [u8; 3] {
    let (lo, hi, shift) = classic_palettes(ticks);
    let e = (i64::from(index & 7) - shift).rem_euclid(8) as usize;
    if index < 8 { lo[e] } else { hi[e] }
}

/// The 6-bit colour at reference pixel (x, y) and a whole tick.
pub fn classic_colour(ticks: i64, x: i64, y: i64) -> [u8; 3] {
    classic_index_colour(ticks, classic_index(ticks, x, y))
}

fn to_f32(p: [[u8; 3]; 8]) -> [[f32; 3]; 8] {
    p.map(|c| c.map(f32::from))
}

/// The analytic sine on the table's scale: 256·sin(2π·i/1024).
fn sin_f(i: f64) -> f64 {
    256.0 * (std::f64::consts::TAU * i / 1024.0).sin()
}

/// The smooth flash amount, piecewise linear through (1246, 0), (1247, 32),
/// (1248, 64), (1249, 192), (1250, 256).
fn smooth_flash(t: f64) -> f64 {
    const KNOTS: [(f64, f64); 5] = [
        (1246.0, 0.0),
        (1247.0, 32.0),
        (1248.0, 64.0),
        (1249.0, 192.0),
        (1250.0, 256.0),
    ];
    if t <= KNOTS[0].0 {
        return 0.0;
    }
    for w in KNOTS.windows(2) {
        let ((t0, i0), (t1, i1)) = (w[0], w[1]);
        if t <= t1 {
            return i0 + (i1 - i0) * (t - t0) / (t1 - t0);
        }
    }
    256.0
}

/// The frame's ring parameters for ticks in [3, 1250).
///
/// - Classic: the whole tick, `SIN1024` with `>>`, and the integer fade and
///   flash.
/// - Smooth: analytic sines and continuous n, k, sp, fade and flash.
///
/// The flash holds k at 987.
pub fn params(ticks: f64, style: Style) -> Params {
    assert!(
        (FIRST_TICK as f64..END_TICK as f64).contains(&ticks),
        "tick {ticks} is outside the rings"
    );
    match style {
        Style::Classic => classic_params(ticks.floor() as i64),
        Style::Smooth => smooth_params(ticks),
    }
}

fn classic_params(t: i64) -> Params {
    let (lo, hi, shift) = classic_palettes(t);
    let (lo, hi) = (to_f32(lo), to_f32(hi));
    if t < SECOND_TICK {
        return Params {
            pass: Pass::First,
            scrn: [160.0, 100.0],
            over: [0.0; 2],
            wobble: 0.0,
            power: 0.0,
            shift: shift as f64,
            lo,
            hi,
        };
    }
    let k = classic_k(t);
    let (scrn, over, sp) = second_pass_state(k);
    Params {
        pass: Pass::Second,
        scrn: scrn.map(|v| v as f64),
        over: over.map(|v| v as f64),
        wobble: (7 * (k + 1)) as f64,
        power: sp as f64,
        shift: k as f64,
        lo,
        hi,
    }
}

fn smooth_params(t: f64) -> Params {
    if t < SECOND_TICK as f64 {
        let n = t - 2.0;
        let d = (2.0 * n).clamp(0.0, 512.0);
        let fade = |v: u8| {
            let v = f64::from(v);
            (if d <= 256.0 {
                v * d / 256.0
            } else {
                (v + d - 256.0).min(63.0)
            }) as f32
        };
        let lo = PAL0.map(|c| c.map(fade));
        return Params {
            pass: Pass::First,
            scrn: [160.0, 100.0],
            over: [0.0; 2],
            wobble: 0.0,
            power: 0.0,
            shift: n,
            lo,
            hi: lo,
        };
    }
    let k = (t - SECOND_TICK as f64).min(K_LAST as f64);
    let (s, o) = (5.0 * k, 211.0 + 7.0 * k);
    let i = smooth_flash(t);
    let flash = |v: u8| ((f64::from(v) * (256.0 - i) + 63.0 * i) / 256.0) as f32;
    Params {
        pass: Pass::Second,
        scrn: [160.0 + sin_f(s) / 4.0, 100.0 + sin_f(s + 256.0) / 4.0],
        over: [160.0 + sin_f(o) / 4.0, 100.0 + sin_f(o + 256.0) / 4.0],
        wobble: 7.0 * (k + 1.0),
        power: ((k - 350.0) / 16.0).clamp(0.0, 15.0),
        shift: k,
        lo: PAL1.map(|c| c.map(flash)),
        hi: PAL2.map(|c| c.map(flash)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use srr_core::Style;

    const PIC_EGA: &[u8] = include_bytes!("../../../assets/DDSTARS/PIC.EGA");
    const CIRCLE2_EGA: &[u8] = include_bytes!("../../../assets/TECHNO/CIRCLE2.EGA");

    const POINTS: [(i64, i64); 8] = [
        (0, 0),
        (319, 0),
        (0, 199),
        (319, 199),
        (160, 100),
        (77, 33),
        (250, 150),
        (13, 187),
    ];

    #[test]
    fn pic_ega_is_the_r_to_the_1_4_rings() {
        let mut bad = 0;
        for y in 0..200usize {
            for x in 0..320usize {
                let mut v = 0u8;
                for p in 0..3 {
                    let byte = PIC_EGA[y * 120 + p * 40 + x / 8];
                    v |= ((byte >> (7 - x % 8)) & 1) << p;
                }
                if v != phase(dist2(x as i64, y as i64)) {
                    bad += 1;
                }
            }
        }
        assert_eq!(bad, 0);
    }

    #[test]
    fn circle2_is_the_twelve_pixel_rings() {
        let mut bad = 0;
        for y in 0..200usize {
            for x in 0..320usize {
                let bit = (CIRCLE2_EGA[y * 40 + x / 8] >> (7 - x % 8)) & 1;
                if bit != ring(dist2(x as i64, y as i64)) {
                    bad += 1;
                }
            }
        }
        assert_eq!(bad, 0);
    }

    #[test]
    fn the_mirror_is_the_virtual_screen() {
        for y in -50..450 {
            for x in -50..700 {
                assert_eq!(dist2(639 - x, y), dist2(x, y), "({x}, {y})");
                assert_eq!(dist2(x, 399 - y), dist2(x, y), "({x}, {y})");
            }
        }
        assert_eq!(dist2(319, 199), 2);
    }

    #[test]
    fn the_lut_is_the_formula() {
        let lut = lut();
        assert_eq!(lut.len(), (LUT_SIDE * LUT_SIDE) as usize);
        for (d2, &v) in lut.iter().enumerate() {
            let d2 = d2 as i64;
            assert_eq!(v, phase(d2) | ring(d2) << 3, "d2 {d2}");
        }
    }

    #[test]
    fn the_second_pass_parameters_are_the_ports() {
        let p = params(600.0, Style::Classic);
        assert_eq!(p.pass, Pass::Second);
        assert_eq!(
            (p.scrn, p.over, p.power),
            ([105.0, 67.0], [145.0, 37.0], 0.0)
        );
        assert_eq!((p.shift, p.wobble), (341.0, 7.0 * 342.0));
        let p = params(1000.0, Style::Classic);
        assert_eq!(
            (p.scrn, p.over, p.power),
            ([116.0, 53.0], [223.0, 91.0], 15.0)
        );
        let power = |t: f64| params(t, Style::Classic).power;
        assert_eq!((power(624.0), power(625.0)), (0.0, 1.0));
        assert_eq!((power(848.0), power(849.0)), (14.0, 15.0));
        assert_eq!(params(258.0, Style::Classic).pass, Pass::First);
        assert_eq!(params(258.0, Style::Classic).shift, 256.0);
        assert_eq!(params(259.0, Style::Classic).shift, 0.0);
        assert_eq!(
            params(1249.0, Style::Classic).shift,
            987.0,
            "the flash holds k"
        );
    }

    #[test]
    fn classic_indices_match_the_port() {
        let expect: [(i64, [u8; 8]); 3] = [
            (100, [7, 7, 7, 7, 0, 3, 1, 3]),
            (600, [0, 10, 10, 13, 13, 11, 11, 6]),
            (1000, [15, 14, 8, 15, 5, 3, 5, 4]),
        ];
        for (tick, want) in expect {
            let got = POINTS.map(|(x, y)| classic_index(tick, x, y));
            assert_eq!(got, want, "tick {tick}");
        }
    }

    #[test]
    fn classic_colours_match_the_port() {
        // (0, 0) is index 0 at 600 and 15 at 1000; (319, 0) is index 10 at 600.
        assert_eq!(classic_index(600, 0, 0), 0);
        assert_eq!(classic_colour(600, 0, 0), [40, 35, 40]);
        assert_eq!(classic_index(600, 319, 0), 10);
        assert_eq!(classic_colour(600, 319, 0), [50, 38, 50]);
        assert_eq!(classic_index(1000, 0, 0), 15);
        assert_eq!(classic_colour(1000, 0, 0), [20, 15, 20]);
        // The first pass: entry 0 is the blue one, the other seven black.
        let lo = |t: f64| params(t, Style::Classic).lo;
        assert_eq!(lo(130.0)[0], [0.0, 30.0, 40.0]);
        assert_eq!(lo(131.0)[0], [2.0, 32.0, 42.0]);
        assert_eq!(lo(161.0)[0], [62.0, 63.0, 63.0]);
        assert!(lo(162.0).iter().all(|c| *c == [63.0; 3]));
        assert!(lo(131.0)[1..].iter().all(|c| *c == [2.0; 3]));
        // The pixel whose phase lands on the blue entry shows it.
        let blue = (0..320)
            .find(|&x| (i64::from(classic_index(130, x, 0)) - 128).rem_euclid(8) == 0)
            .unwrap();
        assert_eq!(classic_colour(130, blue, 0), [0, 30, 40]);
        // The flash: a black entry gives (63·32) >> 8 = 7 at 1247.
        let p = params(1247.0, Style::Classic);
        assert_eq!(p.lo[7], [7.0; 3], "PAL1's entry 7 is black");
        assert_eq!(p.hi[0], [7.0; 3], "PAL2's entry 0 is black");
    }

    fn frame_hash(tick: i64) -> String {
        let mut frame = Vec::with_capacity(64_000);
        for y in 0..200 {
            for x in 0..320 {
                frame.push(classic_index(tick, x, y));
            }
        }
        Sha256::digest(&frame)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    #[test]
    fn classic_frames_hash_to_the_ports() {
        assert_eq!(
            frame_hash(600),
            "b375452d89a42bded688b165187db8a1a36bc611e135fa5684d0e4b8320a3613"
        );
        assert_eq!(
            frame_hash(1000),
            "06db4da17cad9a8e7cab913528e4f99326c7ed70abaa89876ced2525e3bcecee"
        );
    }

    #[test]
    fn smooth_is_continuous_and_agrees_at_whole_ticks() {
        let classic = params(1000.0, Style::Classic);
        let smooth = params(1000.0, Style::Smooth);
        for a in 0..2 {
            assert!((smooth.scrn[a] - classic.scrn[a]).abs() <= 1.0);
            assert!((smooth.over[a] - classic.over[a]).abs() <= 1.0);
        }
        let p = params(700.5, Style::Smooth);
        assert_eq!(p.shift, 441.5);
        assert!((p.power - 91.5 / 16.0).abs() < 1e-12, "{}", p.power);
        // Continuous: half a tick moves the window by under a pixel.
        let a = params(700.0, Style::Smooth).scrn;
        let b = params(700.5, Style::Smooth).scrn;
        assert!((a[0] - b[0]).abs() < 1.0 && (a[1] - b[1]).abs() < 1.0);
        assert!(a != b);
        // The fade and the flash are continuous too.
        assert_eq!(params(130.5, Style::Smooth).lo[0], [1.0, 31.0, 41.0]);
        let f = params(1246.5, Style::Smooth);
        assert_eq!(f.shift, 987.0);
        assert!((f.lo[7][0] - (63.0 * 16.0 / 256.0) as f32).abs() < 1e-5);
    }
}
