//! The lens (spec §4.3): the table blitters and the ball's simulation.
//!
//! Adapted from the port's `bins/secondreality/src/parts/lnszoom.rs`
//! (`draw_lens`, `dorow`, `dorow2`, `dorow3`; `MAIN.C:49-76`,
//! `ASM.ASM:22-168`) and `MAIN.C:155-168`'s `SAVEPATH` simulation.

use std::sync::OnceLock;

use crate::data::{LENS_ROWS, PICTURE_BYTES, lens_row, word};
use crate::timeline::LENS_FRAMES;

/// `MAIN.C:306-307` `lensxs`/`lensys`.
const HALF_WIDTH: i32 = 76;
const HALF_HEIGHT: i32 = 58;
/// The simulation's recorded frames, and one more to interpolate to.
const SIM_FRAMES: usize = LENS_FRAMES as usize + 1;
/// `MAIN.C:162`: the floor opens at frame 600.
const FLOOR_OPEN: usize = 600;

/// `drawlens(x, y)`: the 58 top rows down from `u1` and the 58 bottom rows
/// up from `u2`, each row's four table passes, skipped off screen.
pub fn draw_lens(video: &mut [u8; 65536], back: &[u8], tables: &[Vec<u8>; 4], x: i32, y: i32) {
    let mut u1 = (x - HALF_WIDTH) + (y - HALF_HEIGHT) * 320;
    let mut u2 = (x - HALF_WIDTH) + (y + HALF_HEIGHT - 1) * 320;
    for r in 0..HALF_HEIGHT as usize {
        draw_row(video, back, tables, u1, r);
        u1 += 320;
        draw_row(video, back, tables, u2, LENS_ROWS - 1 - r);
        u2 -= 320;
    }
}

/// One row's passes at `u`, when `u` is inside 0..=64,000.
fn draw_row(video: &mut [u8; 65536], back: &[u8], tables: &[Vec<u8>; 4], u: i32, row: usize) {
    if (0..=PICTURE_BYTES as i32).contains(&u) {
        let u = u as u16;
        dorow(video, back, &tables[0], u, row, 0x40);
        dorow2(video, back, &tables[1], u, row, 0x80);
        dorow2(video, back, &tables[2], u, row, 0xC0);
        dorow3(video, back, &tables[3], u, row);
    }
}

/// `dorow` (`ASM.ASM:22-90`): `video[base + i] = back[base + offset_i] | or`;
/// counts below four draw nothing.
fn dorow(video: &mut [u8; 65536], back: &[u8], table: &[u8], u: u16, y: usize, or: u8) {
    let (at, count) = lens_row(table, y);
    if count < 4 {
        return;
    }
    let base = u.wrapping_add(word(table, at));
    for i in 0..count {
        let source = base.wrapping_add(word(table, at + 2 + 2 * i));
        video[usize::from(base.wrapping_add(i as u16))] = back[usize::from(source)] | or;
    }
}

/// `dorow2` (`ASM.ASM:92-132`): `{dest, source}` pairs, OR `or`.
fn dorow2(video: &mut [u8; 65536], back: &[u8], table: &[u8], u: u16, y: usize, or: u8) {
    let (at, count) = lens_row(table, y);
    if count == 0 {
        return;
    }
    let base = u.wrapping_add(word(table, at));
    for i in 0..count {
        let dest = base.wrapping_add(word(table, at + 2 + 4 * i));
        let source = base.wrapping_add(word(table, at + 4 + 4 * i));
        video[usize::from(dest)] = back[usize::from(source)] | or;
    }
}

/// `dorow3` (`ASM.ASM:134-168`): the ring, copied from `back` unchanged.
fn dorow3(video: &mut [u8; 65536], back: &[u8], table: &[u8], u: u16, y: usize) {
    let (at, count) = lens_row(table, y);
    if count == 0 {
        return;
    }
    let base = u.wrapping_add(word(table, at));
    for i in 0..count {
        let at = usize::from(base.wrapping_add(word(table, at + 2 + 2 * i)));
        video[at] = back[at];
    }
}

/// `MAIN.C:155-168`, replayed once: the state `(x, y)` in 1/64 pixels at
/// each frame, before that frame's record.
fn sim_table() -> &'static [[i32; 2]; SIM_FRAMES] {
    static TABLE: OnceLock<[[i32; 2]; SIM_FRAMES]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [[0; 2]; SIM_FRAMES];
        let (mut x, mut y, mut xa, mut ya, mut first) = (65 * 64, -50 * 64, 64, 64, true);
        for (f, entry) in table.iter_mut().enumerate() {
            *entry = [x, y];
            x += xa;
            y += ya;
            if !(60 * 64..=256 * 64).contains(&x) {
                xa = -xa;
            }
            if y > 150 * 64 && f < FLOOR_OPEN {
                y -= ya;
                // C division truncates toward zero, as Rust's does.
                ya = if first { -(ya * 2 / 3) } else { -(ya * 9 / 10) };
                first = false;
            }
            ya += 2;
        }
        table
    })
}

/// The lens simulation's `(x, y)` in 1/64 pixels at frame `f` (0–715).
pub fn sim_state(f: u32) -> [i32; 2] {
    sim_table()[(f as usize).min(SIM_FRAMES - 1)]
}

/// Smooth's lens centre at continuous frame `f`: `sim_state / 64`,
/// interpolated linearly, plus (1.5, 1.5), in pixels and rows.
pub fn smooth_centre(f: f64) -> [f64; 2] {
    let f = f.clamp(0.0, (SIM_FRAMES - 1) as f64);
    let i = (f.floor() as u32).min(SIM_FRAMES as u32 - 2);
    let t = f - f64::from(i);
    let (a, b) = (sim_state(i), sim_state(i + 1));
    std::array::from_fn(|c| {
        let (a, b) = (f64::from(a[c]) / 64.0, f64::from(b[c]) / 64.0);
        a + (b - a) * t + 1.5
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::data;

    #[test]
    fn the_lens_simulation_is_lens_exp() {
        let path1 = &data().path1;
        for (f, want) in path1.iter().enumerate() {
            let [x, y] = sim_state(f as u32);
            assert_eq!(
                [x / 64, y / 64],
                [i32::from(want[0]), i32::from(want[1])],
                "frame {f}"
            );
        }
        // A floor bounce undoes the frame's fall: y does not move across it.
        let s: Vec<[i32; 2]> = (0..716).map(sim_state).collect();
        let floors: Vec<usize> = (0..715)
            .filter(|&f| s[f + 1][1] == s[f][1] && s[f][1] > 100 * 64)
            .collect();
        assert_eq!(floors, [85, 242, 384, 511]);
        // A wall turns the next frame's step around.
        let walls: Vec<usize> = (0..714)
            .filter(|&f| (s[f + 1][0] - s[f][0]).signum() != (s[f + 2][0] - s[f + 1][0]).signum())
            .collect();
        assert_eq!(walls, [191, 389, 587]);
        // The smooth centre is interpolated between frames.
        let mid = smooth_centre(100.5);
        let (a, b) = (smooth_centre(100.0), smooth_centre(101.0));
        assert!((mid[0] - (a[0] + b[0]) / 2.0).abs() < 1e-12);
        assert!((mid[1] - (a[1] + b[1]) / 2.0).abs() < 1e-12);
    }

    #[test]
    fn smooth_lens_centre_tracks_the_path() {
        for (f, p) in data().path1.iter().enumerate() {
            let c = smooth_centre(f as f64);
            let want = [f64::from(p[0]) + 1.5, f64::from(p[1]) + 1.5];
            assert!((c[0] - want[0]).abs() <= 1.0, "frame {f}: {c:?} {want:?}");
            assert!((c[1] - want[1]).abs() <= 1.0, "frame {f}: {c:?} {want:?}");
        }
    }

    #[test]
    fn smooth_lens_is_continuous() {
        // The centre in reference units (a row is 1.2 units tall).
        let centre = |f: f64| {
            let [x, y] = smooth_centre(f);
            [x, 1.2 * y]
        };
        // The floor bounces and the wall turns (above).
        let bounces = [85.0, 242.0, 384.0, 511.0, 191.0, 389.0, 587.0];
        let (mut f, mut worst, mut at_bounce) = (0.0f64, 0.0f64, 0.0f64);
        while f <= 714.0 {
            let (p, q) = (centre(f), centre(f + 0.01));
            let moved = (q[0] - p[0]).hypot(q[1] - p[1]);
            if bounces.iter().any(|&b| (f - b).abs() < 1.05) {
                at_bounce = at_bounce.max(moved);
            } else {
                worst = worst.max(moved);
            }
            f += 0.037;
        }
        assert!(worst < 0.5, "moved {worst}");
        assert!(at_bounce < 1.0, "moved {at_bounce} at a bounce");
    }
}
