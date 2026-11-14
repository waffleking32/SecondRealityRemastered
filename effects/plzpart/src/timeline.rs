//! The plasma's timeline: its state as a pure function of continuous time in
//! original ticks from the part's start (spec §4).
//!
//! Adapted from the port's `bins/secondreality/src/parts/plzpart/plasma.rs`
//! (`TIMETABLE`'s switches, `INITTABLE` `:49-56`, `PLASMA_WAIT_WALKS`, the exit)
//! and `copper.rs` (`moveplz`, `pompota` `:216-235`, `do_drop` `:244-273`,
//! `dtau` `:97-103`). Tick `t` is what the port's frame `t` shows: the part's
//! own drawing at `t`, under the copper state its retrace left at `t − 1`
//! (the engine composes a tick's bands before copper slot 2 runs).
//!
//! At a switch at tick `T` (the drop counter set to 1), the copper's step `n`
//! runs at the end of tick `T + n − 2` and shows from tick `T + n − 1`:
//!
//! | tick        | top line              | parameters             | palette                    |
//! |-------------|-----------------------|------------------------|----------------------------|
//! | T           | 60                    | the previous load, still walking | the previous fade's end |
//! | T+1..=T+63  | `dtau[t − T + 1]`, 60 → 404 | the previous load, still walking | the previous fade's end |
//! | T+64        | 400 (step 65: hidden) | `INITTABLE[s]`, walked from T+64 | the previous fade's end |
//! | T+65..=T+96 | 60                    | walked from T+64       | fade step `t − T − 65`, 0–31 |
//!
//! The switch only stores `INITTABLE[s]` in `il`/`ik` (`PLZ.C:79-93`); step
//! 65's `initpparas` (`COPPER.ASM`, `cop_drop == 65`) copies it into the live
//! `l`/`k` while the plasma is hidden, so the old plasma keeps animating as it
//! falls. The port's `plasma.rs:155-156` also loads `l`/`k` at the switch;
//! the shipped binary does not, and the original overrules the port here.
//!
//! Segment 0 starts at tick 0 with its parameters walked from tick −68 (the
//! music wait's walks) and the white `init_plz` sets; its fade steps run at
//! the end of ticks 0–126, so tick `t` shows step `t − 1`, 0–127.

use srr_core::Style;

use crate::palette::{Rgb256, fade, fade_steps};

/// The palette switches, in original ticks (`TIMETABLE` 723, 1491, 1875 in
/// `getmframe` units; the port's `the_plasma_switches_and_exits_on_the_reference_ticks`).
pub const SWITCHES: [i64; 3] = [975, 2010, 2527];
/// The third drop's step 65: the plasma's loop exits on this tick.
pub const PLASMA_END: i64 = 2591;
/// The cube's music gate passes (order 68, row 13).
pub const CUBE_START: i64 = 2641;
/// The cube's last frame (`VECT.C:119-120`).
pub const CUBE_LAST: i64 = 4642;

/// Segment 0's parameter origin: the port's `PLASMA_WAIT_WALKS` = 68 walks
/// made before tick 0.
pub const SEGMENT0_ORIGIN: i64 = -68;
/// The line compare at rest (`set_plzstart(60)`).
pub const REST_LINE: f64 = 60.0;
/// Step 65's line compare: below the 400-line screen, so no plasma shows.
pub const RESET_LINE: f64 = 400.0;

/// `PLZ.C:46`'s `inittable`: l in entries 0–3, k in 4–7, stored at each
/// switch and loaded at its drop's step 65.
pub const INITTABLE: [[i32; 8]; 6] = [
    [1000, 2000, 3000, 4000, 3500, 2300, 3900, 3670],
    [1000, 2000, 4000, 4000, 1500, 2300, 3900, 1670],
    [3500, 1000, 3000, 1000, 3500, 3300, 2900, 2670],
    [1000, 2000, 3000, 4000, 3500, 2300, 3900, 3670],
    [1000, 2000, 3000, 4000, 3500, 2300, 3900, 3670],
    [1000, 2000, 3000, 4000, 3500, 2300, 3900, 3670],
];

/// `moveplz` (`COPPER.ASM:145-173`): k's and l's walk per tick.
pub const K_RATE: [i32; 4] = [-3, -2, 1, 2];
pub const L_RATE: [i32; 4] = [-1, -2, 2, 3];

/// What the shader draws at one instant.
#[derive(Debug, Clone, PartialEq)]
pub struct PlasmaState {
    pub palette: [[f32; 3]; 256],
    pub k: [f64; 4],
    pub l: [f64; 4],
    /// The plasma's top in original lines (the line-compare register): 60 at
    /// rest, falling to 404 in a drop; 400 or more shows no plasma.
    pub top_line: f64,
    /// `pompi & 1`: 1 on the ticks `pompota` writes line 61 and pan 0, 0 on
    /// those it writes line 60 and pan 4. Alternates every tick.
    pub swap_phase: u32,
}

/// The plasma at `ticks` original ticks from the part's start, or `None`
/// outside `0 <= ticks < PLASMA_END`.
///
/// Between whole ticks the parameters, the top line and the palette move
/// linearly, except across a discontinuity: a parameter reload (step 65) and
/// step 65's jump from line 400 back to 60 hold the earlier
/// tick's value until the later tick arrives. The swap phase is the earlier
/// tick's.
pub fn plasma_at(ticks: f64, style: Style) -> Option<PlasmaState> {
    // `!(..)` also refuses NaN.
    if !(ticks >= 0.0 && ticks < PLASMA_END as f64) {
        return None;
    }
    let tick = ticks.floor() as i64;
    let frac = ticks - tick as f64;
    let here = Tick::at(tick);
    let next = (frac > 0.0 && tick + 1 < PLASMA_END).then(|| Tick::at(tick + 1));

    // The parameters are linear in time within a load, so evaluating at
    // `ticks` is the interpolation between whole ticks.
    let walk_to = match &next {
        Some(next) if next.load == here.load => ticks,
        _ => tick as f64,
    };
    let (l, k) = here.parameters(walk_to);

    let mut top_line = here.top_line();
    let mut palette = here.palette(style);
    if let Some(next) = &next {
        if !here.is_reset() {
            top_line += (next.top_line() - top_line) * frac;
        }
        let to = next.palette(style);
        let f = frac as f32;
        for (rgb, to) in palette.iter_mut().zip(to.iter()) {
            for (v, to) in rgb.iter_mut().zip(to) {
                *v += (to - *v) * f;
            }
        }
    }
    Some(PlasmaState {
        palette,
        k,
        l,
        top_line,
        // `pompi` starts at 1 and `pompota` adds one each retrace.
        swap_phase: ((1 + tick) & 1) as u32,
    })
}

/// One whole tick's place in the timeline.
struct Tick {
    tick: i64,
    /// The palette segment: the number of switches at or before `tick`.
    segment: usize,
    /// Ticks since the segment's switch (meaningless in segment 0).
    since_switch: i64,
    /// The tick the parameters were last loaded at, and the row loaded: in a
    /// drop's first 64 ticks, still the previous load.
    load: i64,
    row: [i32; 8],
}

impl Tick {
    fn at(tick: i64) -> Tick {
        let segment = SWITCHES.iter().filter(|&&s| s <= tick).count();
        if segment == 0 {
            return Tick {
                tick,
                segment,
                since_switch: 0,
                load: SEGMENT0_ORIGIN,
                row: INITTABLE[0],
            };
        }
        let switch = SWITCHES[segment - 1];
        let since_switch = tick - switch;
        // The switch only stores the new row (`il`/`ik`, `PLZ.C:79-93`); step
        // 65 (shown at T+64) loads it, hidden. Until then the previous load
        // walks on.
        let (load, row) = if since_switch >= 64 {
            (switch + 64, INITTABLE[segment])
        } else if segment == 1 {
            (SEGMENT0_ORIGIN, INITTABLE[0])
        } else {
            (SWITCHES[segment - 2] + 64, INITTABLE[segment - 1])
        };
        Tick {
            tick,
            segment,
            since_switch,
            load,
            row,
        }
    }

    /// Whether this is step 65's tick: line 400, before the jump back to 60.
    fn is_reset(&self) -> bool {
        self.segment > 0 && self.since_switch == 64
    }

    /// `(l, k)`, walked from the load to `at`, wrapped to 0–4095.
    fn parameters(&self, at: f64) -> ([f64; 4], [f64; 4]) {
        let walks = at - self.load as f64;
        let walk =
            |init: i32, rate: i32| (f64::from(init) + f64::from(rate) * walks).rem_euclid(4096.0);
        let l = std::array::from_fn(|i| walk(self.row[i], L_RATE[i]));
        let k = std::array::from_fn(|i| walk(self.row[4 + i], K_RATE[i]));
        (l, k)
    }

    fn top_line(&self) -> f64 {
        if self.segment == 0 {
            return REST_LINE;
        }
        match self.since_switch {
            1..=63 => dtau(self.since_switch + 1),
            64 => RESET_LINE,
            _ => REST_LINE,
        }
    }

    fn palette(&self, style: Style) -> Rgb256 {
        if self.segment == 0 {
            // Fade steps run at the end of ticks 0–126.
            return fade(0, (self.tick - 1).clamp(0, 127) as u32, style);
        }
        // Step 65 (end of T+63) asks for an upload; the upload (end of T+64)
        // shows from T+65, and fade step 66 + i shows from T+66 + i.
        let step = self.since_switch - 65;
        if step < 0 {
            let previous = self.segment - 1;
            return fade(previous, fade_steps(previous), style);
        }
        fade(self.segment, step.min(31) as u32, style)
    }
}

/// `do_drop`'s `dtau` (`COPPER.ASM:175-181`, the port's `copper.rs:97-103`):
/// `⌊⌊c²/4⌋·43/128⌋ + 60`.
fn dtau(c: i64) -> f64 {
    (c * c / 4 * 43 / 128 + 60) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::Palettes;

    #[test]
    fn parameters_at_the_reference_keyframe() {
        // Spec §4: segment 0 walks from tick -68; at tick 277 that is 345 walks.
        let s = plasma_at(277.0, Style::Smooth).unwrap();
        assert_eq!(
            s.l,
            [
                (1000 - 345) & 4095,
                (2000 - 345 * 2) & 4095,
                (3000 + 345 * 2) & 4095,
                (4000 + 345 * 3) & 4095
            ]
            .map(|v| v as f64)
        );
        assert_eq!(
            s.k,
            [
                (3500 - 345 * 3) & 4095,
                (2300 - 345 * 2) & 4095,
                (3900 + 345) & 4095,
                (3670 + 345 * 2) & 4095
            ]
            .map(|v| v as f64)
        );
    }

    /// The brief had 404 at T+62 and the reset at T+63; the port shows each
    /// copper step one tick after it runs (slot 2 follows the compose,
    /// `sr-engine/src/engine.rs:153-157`), so step 64 shows at T+63 and step
    /// 65's reset (line 400, `copper.rs:262-265`) at T+64.
    #[test]
    fn a_drop_falls_from_line_60_and_resets_at_step_65() {
        let t = 975.0;
        assert_eq!(plasma_at(t - 1.0, Style::Classic).unwrap().top_line, 60.0);
        assert_eq!(plasma_at(t, Style::Classic).unwrap().top_line, 60.0);
        assert_eq!(plasma_at(t + 62.0, Style::Classic).unwrap().top_line, 393.0);
        assert_eq!(
            plasma_at(t + 63.0, Style::Classic).unwrap().top_line,
            60.0 + 344.0
        );
        let reset = plasma_at(t + 64.0, Style::Classic).unwrap();
        assert_eq!(reset.top_line, 400.0); // step 65
        assert_eq!(reset.l, [1000.0, 2000.0, 4000.0, 4000.0]); // INITTABLE[1]
        assert_eq!(reset.k, [1500.0, 2300.0, 3900.0, 1670.0]);
        assert_eq!(plasma_at(t + 65.0, Style::Classic).unwrap().top_line, 60.0);
        // The switch tick itself still draws segment 0's walk (1043 walks
        // from tick -68): the switch only stores INITTABLE[1] for step 65.
        assert_eq!(
            plasma_at(t, Style::Classic).unwrap().l,
            [
                (1000 - 1043) & 4095,
                (2000 - 1043 * 2) & 4095,
                (3000 + 1043 * 2) & 4095,
                (4000 + 1043 * 3) & 4095
            ]
            .map(|v| v as f64)
        );
    }

    /// The original (`PLZ.C:79-93`, `COPPER.ASM`'s `initpparas` at
    /// `cop_drop == 65`) stores `il`/`ik` at a switch and copies them into the
    /// live `l`/`k` only at step 65, while the plasma is hidden: the old
    /// plasma keeps walking as it falls.
    #[test]
    fn the_parameters_walk_on_through_a_switch_and_reload_at_step_65() {
        // One tick's walk, modulo 4096.
        let walked = |from: &[f64; 4], rate: &[i32; 4]| -> [f64; 4] {
            std::array::from_fn(|i| (from[i] + f64::from(rate[i])).rem_euclid(4096.0))
        };
        for (n, &switch) in SWITCHES.iter().enumerate() {
            for style in [Style::Smooth, Style::Classic] {
                // T-1 -> T and on to T+63: one walk per tick, no reload.
                for tick in switch..switch + 64 {
                    let a = plasma_at((tick - 1) as f64, style).unwrap();
                    let b = plasma_at(tick as f64, style).unwrap();
                    assert_eq!(b.l, walked(&a.l, &L_RATE), "switch {n}, tick {tick}: l");
                    assert_eq!(b.k, walked(&a.k, &K_RATE), "switch {n}, tick {tick}: k");
                }
                // Fractional time crosses the switch smoothly too.
                let a = plasma_at((switch - 1) as f64, style).unwrap();
                let m = plasma_at(switch as f64 - 0.5, style).unwrap();
                let want: [f64; 4] = std::array::from_fn(|i| {
                    (a.l[i] + f64::from(L_RATE[i]) * 0.5).rem_euclid(4096.0)
                });
                assert_eq!(m.l, want, "switch {n}: l at T-0.5");
                // T+64 (step 65, hidden) is the new row, unwalked. The third
                // drop's step 65 is the plasma's end.
                let row = INITTABLE[n + 1].map(f64::from);
                match plasma_at((switch + 64) as f64, style) {
                    Some(reset) => {
                        assert_eq!(reset.l, row[..4], "switch {n}: l at T+64");
                        assert_eq!(reset.k, row[4..], "switch {n}: k at T+64");
                    }
                    None => assert_eq!(switch + 64, PLASMA_END),
                }
            }
        }
    }

    #[test]
    fn the_plasma_ends_at_2591() {
        assert!(plasma_at(2590.0, Style::Smooth).is_some());
        assert!(plasma_at(2590.99, Style::Smooth).is_some());
        assert!(plasma_at(2591.0, Style::Smooth).is_none());
        assert!(plasma_at(-0.01, Style::Smooth).is_none());
        assert!(plasma_at(0.0, Style::Smooth).is_some());
    }

    #[test]
    fn the_swap_phase_alternates_every_tick() {
        assert_ne!(
            plasma_at(100.0, Style::Classic).unwrap().swap_phase,
            plasma_at(101.0, Style::Classic).unwrap().swap_phase
        );
        // `pompi` starts at 1: tick 277 shows line 60 / pan 4 (the port's
        // `the_split_and_pan_alternate_at_the_reference_parity`).
        assert_eq!(plasma_at(277.0, Style::Classic).unwrap().swap_phase, 0);
        assert_eq!(plasma_at(0.0, Style::Classic).unwrap().swap_phase, 1);
    }

    #[test]
    fn smooth_fades_land_on_their_targets() {
        let pals = Palettes::build();
        assert_eq!(
            plasma_at(0.0, Style::Smooth).unwrap().palette,
            [[1.0; 3]; 256]
        );
        assert_eq!(
            plasma_at(128.0, Style::Smooth).unwrap().palette,
            pals.smooth_target(0)
        );
        let t = SWITCHES[0] as f64;
        assert_eq!(
            plasma_at(t + 64.0, Style::Smooth).unwrap().palette,
            pals.smooth_target(0)
        );
        assert_eq!(
            plasma_at(t + 65.0, Style::Smooth).unwrap().palette,
            [[0.0; 3]; 256]
        );
        assert_eq!(
            plasma_at(t + 96.0, Style::Smooth).unwrap().palette,
            pals.smooth_target(1)
        );
        assert_eq!(
            plasma_at(2526.0, Style::Smooth).unwrap().palette,
            pals.smooth_target(2)
        );
    }

    #[test]
    fn fractional_ticks_interpolate_between_whole_ticks() {
        for style in [Style::Smooth, Style::Classic] {
            // Mid-segment: everything halfway.
            let (a, b) = (
                plasma_at(300.0, style).unwrap(),
                plasma_at(301.0, style).unwrap(),
            );
            let m = plasma_at(300.5, style).unwrap();
            for i in 0..4 {
                assert_eq!(m.l[i], (a.l[i] + b.l[i]) / 2.0);
                assert_eq!(m.k[i], (a.k[i] + b.k[i]) / 2.0);
            }
            assert_eq!(m.swap_phase, a.swap_phase);
            // Mid-drop.
            let t = SWITCHES[1] as f64;
            let (a, b) = (
                plasma_at(t + 20.0, style).unwrap(),
                plasma_at(t + 21.0, style).unwrap(),
            );
            let m = plasma_at(t + 20.25, style).unwrap();
            assert_eq!(m.top_line, a.top_line + (b.top_line - a.top_line) * 0.25);
            // Mid-fade: the palette moves between whole ticks.
            let (a, b) = (
                plasma_at(t + 70.0, style).unwrap(),
                plasma_at(t + 71.0, style).unwrap(),
            );
            let m = plasma_at(t + 70.5, style).unwrap();
            for e in 0..256 {
                for c in 0..3 {
                    let want = a.palette[e][c] + (b.palette[e][c] - a.palette[e][c]) * 0.5;
                    assert!((m.palette[e][c] - want).abs() < 1e-6);
                }
            }
            // Parameter wrap: interpolated in unwrapped space, then wrapped.
            for q in 0..20 {
                let s = plasma_at(500.0 + q as f64 * 0.05, style).unwrap();
                assert!(s.k.iter().chain(&s.l).all(|v| (0.0..4096.0).contains(v)));
            }
        }
    }

    #[test]
    fn reloads_and_the_reset_do_not_interpolate() {
        let t = SWITCHES[0] as f64;
        // Just before the reset's frame the parameters hold, they do not
        // sweep towards INITTABLE[1], and the top line does not sweep up from
        // 400 to 60. (A switch itself reloads nothing.)
        let pre = plasma_at(t + 63.0, Style::Smooth).unwrap();
        assert_eq!(plasma_at(t + 63.5, Style::Smooth).unwrap().l, pre.l);
        assert_eq!(plasma_at(t + 64.5, Style::Smooth).unwrap().top_line, 400.0);
    }

    /// The port's copper and `plz()` loop, replayed tick by tick: `plasma_tick`
    /// (`plasma.rs`), then copper slot 2's upload, `pompota`, `moveplz` and
    /// `do_drop` (`copper.rs`). The classic timeline must show what the port's
    /// frames show at every whole tick, with one correction from the original:
    /// a switch only stores `il`/`ik` (`PLZ.C:79-93`); the port's
    /// `plasma.rs:155-156` also loads the live `l`/`k` there, which the
    /// shipped binary does not.
    #[test]
    fn the_classic_timeline_is_the_ports_frames() {
        let pals = Palettes::build();
        let steps: Vec<[u16; 768]> = (0..5)
            .map(|n| {
                // pals[n]'s per-step increment: one step from zero fractions.
                let from = pals.accumulators(n, 0);
                let one = pals.accumulators(n, 1);
                std::array::from_fn(|i| one[i].wrapping_sub(from[i]))
            })
            .collect();
        let dtau: Vec<u16> = (0..65u32)
            .map(|c| (c * c / 4 * 43 / 128 + 60) as u16)
            .collect();

        let row = INITTABLE[0];
        let mut l = [row[0], row[1], row[2], row[3]];
        let mut k = [row[4], row[5], row[6], row[7]];
        let (mut il, mut ik) = (l, k);
        let moveplz = |k: &mut [i32; 4], l: &mut [i32; 4]| {
            for (v, s) in k.iter_mut().zip(K_RATE) {
                *v = (*v + s) & 4095;
            }
            for (v, s) in l.iter_mut().zip(L_RATE) {
                *v = (*v + s) & 4095;
            }
        };
        for _ in 0..68 {
            moveplz(&mut k, &mut l);
        }
        let mut fadepal = [0u16; 768];
        let mut shown = [[1.0f32; 3]; 256]; // `PLZ.C:179`: all 63
        let (mut cop_drop, mut fade_index, mut curpal, mut ttptr) = (128u16, 0usize, 1i32, 0usize);
        let (mut pompi, mut line_compare, mut do_pal) = (1u8, 60u16, false);
        let mut at_rest = true;

        for tick in 0..2700i64 {
            // `plasma_tick`.
            if ttptr < SWITCHES.len() && tick == SWITCHES[ttptr] {
                for acc in fadepal.iter_mut() {
                    *acc &= 0x00FF;
                }
                cop_drop = 1;
                fade_index = curpal as usize;
                curpal += 1;
                ttptr += 1;
                let row = INITTABLE[ttptr];
                il = [row[0], row[1], row[2], row[3]];
                ik = [row[4], row[5], row[6], row[7]];
            }
            if curpal == 4 && cop_drop > 64 {
                assert_eq!(tick, PLASMA_END);
                assert!(plasma_at(tick as f64, Style::Classic).is_none());
                return;
            }
            // The frame.
            let s = plasma_at(tick as f64, Style::Classic).expect("the plasma is running");
            assert_eq!(s.l, l.map(f64::from), "tick {tick}: l");
            assert_eq!(s.k, k.map(f64::from), "tick {tick}: k");
            // `pompota`'s 60/61 alternation is the swap phase; at rest the top is 60.
            let top = if at_rest && line_compare == 61 {
                60
            } else {
                line_compare
            };
            assert_eq!(s.top_line, f64::from(top), "tick {tick}: top line");
            assert_eq!(
                s.swap_phase,
                u32::from(pompi & 1),
                "tick {tick}: swap phase"
            );
            assert_eq!(s.palette, shown, "tick {tick}: palette");
            // Copper slot 2.
            if do_pal {
                shown = std::array::from_fn(|e| {
                    std::array::from_fn(|c| {
                        f32::from(((fadepal[3 * e + c] >> 8) & 0x3F) as u8) / 63.0
                    })
                });
                do_pal = false;
            }
            line_compare = 60;
            at_rest = true;
            pompi = pompi.wrapping_add(1);
            if pompi & 1 != 0 {
                line_compare = 61;
            }
            moveplz(&mut k, &mut l);
            if cop_drop != 0 {
                cop_drop += 1;
                if cop_drop <= 64 {
                    line_compare = dtau[cop_drop as usize];
                    at_rest = false;
                } else if cop_drop >= 256 || (cop_drop > 96 && cop_drop < 128) {
                    cop_drop = 0;
                } else {
                    do_pal = true;
                    if cop_drop == 65 {
                        line_compare = 400;
                        l = il;
                        k = ik;
                    } else {
                        line_compare = 60;
                        for (acc, inc) in fadepal.iter_mut().zip(steps[fade_index].iter()) {
                            *acc = acc.wrapping_add(*inc);
                        }
                    }
                }
            }
        }
        panic!("the plasma never ended");
    }

    #[test]
    fn constants() {
        assert_eq!(SWITCHES, [975, 2010, 2527]);
        assert_eq!((PLASMA_END, CUBE_START, CUBE_LAST), (2591, 2641, 4642));
        assert_eq!(fade_steps(0), 127);
        let _: fn(usize, u32, Style) -> Rgb256 = fade;
    }
}
