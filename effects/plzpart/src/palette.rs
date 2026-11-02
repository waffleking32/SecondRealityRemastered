//! The plasma's palettes and their fades.
//!
//! Adapted from the port's `bins/secondreality/src/parts/plzpart/copper.rs`:
//! `build_pals` (`:33-95`, `PLZ.C:181-217`), and the `fadepal` accumulation
//! of `do_drop` (`:244-273`, `COPPER.ASM:189-268`) with the colour-half clear
//! of `clear_colour_half` (`PLZ.C:81`, `bugs.md` §1).
//!
//! The original fades through 768 8.8 accumulators: each fade step adds the
//! table's step value, and the DAC shows six bits of the high byte. pals[0]'s
//! steps are `(v − 63)·2`, so its accumulators run down from 0, which the DAC
//! reads as 63, 62, …: a fade from white. The others' steps are `v·8`, from
//! black. A palette switch zeroes only the high bytes, so each fade starts
//! from the previous one's leftover fractions.

use std::sync::OnceLock;

use srr_core::Style;

use crate::tables::parse_inc;

/// `PLZ.C:41-42`: `PTAU.INC`, the 129-entry ease.
const PTAU_INC: &str = include_str!("../../../assets/PLZPART/PTAU.INC");

/// The number of palette tables `init_plz` builds (`pals[5]` is never built).
pub const TABLES: usize = 5;

/// The fade steps of each table's fade: pals[0] runs at drop counter
/// 129–255, the others at drop steps 66–96.
pub fn fade_steps(n: usize) -> u32 {
    if n == 0 { 127 } else { 31 }
}

/// One 256-entry palette of RGB in 0–1.
pub type Rgb256 = [[f32; 3]; 256];

/// The palette tables, built once.
#[derive(Clone)]
pub struct Palettes {
    /// The 6-bit target colours, pals[0..5], entry order.
    targets: [[[u8; 3]; 256]; TABLES],
    /// The per-step accumulator increments, as `PLZ.C:215-217` scales them.
    steps: [[u16; 768]; TABLES],
    /// The accumulators each table's fade starts from: zero for pals[0], then
    /// the previous fade's full run with its colour half cleared.
    starts: [[u16; 768]; TABLES],
}

impl Palettes {
    /// Build `pals[0..5]` exactly as `init_plz` does.
    pub fn build() -> Palettes {
        let ptau = parse_inc(PTAU_INC).expect("PTAU.INC parses");
        assert_eq!(ptau.len(), 129, "PTAU.INC holds 129 values");
        let p = |a: usize| ptau[a];
        let mut raw = [[0i32; 768]; TABLES];
        type Run<'a> = (std::ops::Range<usize>, &'a dyn Fn(usize) -> [i32; 3]);
        let fill = |pal: &mut [i32; 768], runs: &[Run]| {
            let mut at = 3usize;
            for (range, rgb) in runs {
                for a in range.clone() {
                    pal[at..at + 3].copy_from_slice(&rgb(a));
                    at += 3;
                }
            }
        };
        // "RGB".
        fill(
            &mut raw[0],
            &[
                (1..64, &|a| [p(a), p(0), p(0)]),
                (0..64, &|a| [p(63 - a), p(0), p(0)]),
                (0..64, &|a| [p(0), p(0), p(a)]),
                (0..64, &|a| [p(a), p(0), p(63 - a)]),
            ],
        );
        // "RB-black".
        fill(
            &mut raw[1],
            &[
                (1..64, &|a| [p(a), p(0), p(0)]),
                (0..64, &|a| [p(63 - a), p(0), p(a)]),
                (0..64, &|a| [p(0), p(a), p(63 - a)]),
                (0..64, &|a| [p(a), p(63), p(a)]),
            ],
        );
        // "RB-white".
        fill(
            &mut raw[3],
            &[
                (1..64, &|a| [p(a), p(0), p(0)]),
                (0..64, &|a| [p(63), p(a), p(a)]),
                (0..64, &|a| [p(63 - a), p(63 - a), p(63)]),
                (0..64, &|_| [p(0), p(0), p(63)]),
            ],
        );
        // "white".
        fill(
            &mut raw[2],
            &[
                (1..64, &|_| [p(0) / 2; 3]),
                (0..64, &|a| [p(a) / 2; 3]),
                (0..64, &|a| [p(63 - a) / 2; 3]),
                (0..64, &|_| [p(0) / 2; 3]),
            ],
        );
        // "white II".
        fill(
            &mut raw[4],
            &[
                (1..75, &|a| [p(63 - a * 64 / 75); 3]),
                (0..106, &|_| [0; 3]),
                (0..75, &|a| {
                    let v = p(a * 64 / 75);
                    [v * 8 / 10, v * 9 / 10, v]
                }),
            ],
        );

        let mut targets = [[[0u8; 3]; 256]; TABLES];
        let mut steps = [[0u16; 768]; TABLES];
        for n in 0..TABLES {
            for (i, &v) in raw[n].iter().enumerate() {
                assert!((0..=63).contains(&v), "pals[{n}][{i}] = {v} is not 6-bit");
                targets[n][i / 3][i % 3] = v as u8;
                // `PLZ.C:215-217`: `(v-63)*2` over pals[0], `*8` over the rest.
                let step = if n == 0 { (v - 63) * 2 } else { v * 8 };
                steps[n][i] = step as i16 as u16;
            }
        }

        // Each fade runs to its end before the next switch (the switches are
        // more than 96 ticks apart), and the switch clears the colour half.
        let mut starts = [[0u16; 768]; TABLES];
        for n in 1..TABLES {
            for i in 0..768 {
                let end = accumulate(starts[n - 1][i], steps[n - 1][i], fade_steps(n - 1));
                starts[n][i] = end & 0x00FF;
            }
        }
        Palettes {
            targets,
            steps,
            starts,
        }
    }

    /// pals[n]'s 6-bit target colours divided by 63.
    pub fn target(&self, n: usize) -> Rgb256 {
        self.targets[n].map(|rgb| rgb.map(six_bit))
    }

    /// The original's accumulators for pals[n] after `step` fade steps.
    pub fn accumulators(&self, n: usize, step: u32) -> [u16; 768] {
        let step = step.min(fade_steps(n));
        std::array::from_fn(|i| accumulate(self.starts[n][i], self.steps[n][i], step))
    }
}

/// `step` wrapping additions of `inc` to `start`, as `do_drop` makes them.
fn accumulate(start: u16, inc: u16, step: u32) -> u16 {
    start.wrapping_add(inc.wrapping_mul(step as u16))
}

fn six_bit(v: u8) -> f32 {
    f32::from(v & 0x3F) / 63.0
}

/// The palette tables, built on first use.
pub fn palettes() -> &'static Palettes {
    static PALETTES: OnceLock<Palettes> = OnceLock::new();
    PALETTES.get_or_init(Palettes::build)
}

/// pals[n]'s fade after `step` steps, counted from the fade's start (and
/// clamped to its length). pals[0] fades from white over 127 steps, the
/// others from black over 31.
///
/// - `Classic` shows the DAC's six bits of the original's accumulators,
///   including the leftover fractions carried across each switch. Its step 0
///   of pals[0] is the white `init_plz` sets (`PLZ.C:179`) before the first
///   upload.
/// - `Smooth` interpolates linearly from white or black to the target.
pub fn fade(n: usize, step: u32, style: Style) -> Rgb256 {
    let pals = palettes();
    let total = fade_steps(n);
    let step = step.min(total);
    match style {
        Style::Classic => {
            if n == 0 && step == 0 {
                return [[1.0; 3]; 256];
            }
            let acc = pals.accumulators(n, step);
            std::array::from_fn(|e| std::array::from_fn(|c| six_bit((acc[3 * e + c] >> 8) as u8)))
        }
        Style::Smooth => {
            let from = if n == 0 { 1.0 } else { 0.0 };
            let f = step as f32 / total as f32;
            pals.target(n)
                .map(|rgb| rgb.map(|to| from * (1.0 - f) + to * f))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_fade_runs_from_white_over_127_steps() {
        assert!(
            fade(0, 0, Style::Smooth)
                .iter()
                .all(|c| c.iter().all(|&v| v == 1.0))
        );
        assert_eq!(fade(0, 127, Style::Smooth), Palettes::build().target(0));
    }

    #[test]
    fn the_later_fades_run_from_black_over_31_steps() {
        for n in 1..TABLES {
            assert_eq!(fade(n, 0, Style::Smooth), [[0.0; 3]; 256]);
            assert_eq!(fade(n, 31, Style::Smooth), Palettes::build().target(n));
            assert_eq!(fade(n, 99, Style::Smooth), fade(n, 31, Style::Smooth));
        }
    }

    #[test]
    fn the_built_tables_are_the_originals() {
        let pals = Palettes::build();
        // Entry 0 stays black; pals[0] entry 63 is ptau[63] red (62: PTAU.INC's
        // 63 is entry 64), entry 64 the descending run's start.
        assert_eq!(pals.targets[0][0], [0, 0, 0]);
        assert_eq!(pals.targets[0][63], [62, 0, 0]);
        assert_eq!(pals.targets[0][64], [62, 0, 0]);
        assert_eq!(pals.targets[0][127], [0, 0, 0]);
        assert_eq!(pals.targets[1][255], [62, 62, 62]);
        assert_eq!(pals.targets[2][128], [31, 31, 31]);
        // `PLZ.C:215-217`'s scaling.
        assert_eq!(pals.steps[0][0], (-126i16) as u16);
        assert_eq!(pals.steps[1][3 * 255], 62 * 8);
    }

    /// The port's `a_table_switch_zeroes_the_colour_half_and_keeps_the_fraction`
    /// (`copper.rs`), on the real tables: a switch keeps the fraction bytes,
    /// so a later fade's first step can carry into the colour.
    #[test]
    fn the_classic_fade_matches_the_ports_accumulator() {
        let pals = Palettes::build();
        // Replay `do_drop` and `clear_colour_half` step by step, as the port does.
        let mut fadepal = [0u16; 768];
        for _ in 129..=255 {
            for (acc, step) in fadepal.iter_mut().zip(pals.steps[0].iter()) {
                *acc = acc.wrapping_add(*step);
            }
        }
        assert_eq!(fadepal, pals.accumulators(0, 127));
        for n in 1..TABLES {
            for acc in fadepal.iter_mut() {
                *acc &= 0x00FF;
            }
            assert_eq!(
                fadepal,
                pals.accumulators(n, 0),
                "pals[{n}] starts from the fractions"
            );
            for step in 1..=31 {
                for (acc, inc) in fadepal.iter_mut().zip(pals.steps[n].iter()) {
                    *acc = acc.wrapping_add(*inc);
                }
                let shown = fade(n, step, Style::Classic);
                for (i, acc) in fadepal.iter().enumerate() {
                    let v = f32::from(((acc >> 8) & 0x3F) as u8) / 63.0;
                    assert_eq!(shown[i / 3][i % 3], v, "pals[{n}] step {step} byte {i}");
                }
            }
        }
        // The leak is real on these tables: some accumulator starts pals[1]'s
        // fade with a non-zero fraction, so its colour differs from a clean
        // start's somewhere along the fade.
        let leaked = (1..=31).any(|step| {
            (0..768).any(|i| {
                let clean = pals.steps[1][i].wrapping_mul(step as u16) >> 8;
                pals.accumulators(1, step)[i] >> 8 != clean
            })
        });
        assert!(leaked, "the leftover fraction carries into some colour");
    }

    #[test]
    fn the_classic_first_fade_starts_white_and_wraps_through_the_dac() {
        assert_eq!(fade(0, 0, Style::Classic), [[1.0; 3]; 256]);
        // One step of −126 from 0 is 0xFF82: the DAC's six bits read 63.
        let one = fade(0, 1, Style::Classic);
        assert_eq!(one[0], [1.0; 3]);
        // At the end entry 0 (target 0) shows −62.5·… → 0xC1 & 0x3F = 1.
        let end = fade(0, 127, Style::Classic);
        assert_eq!(end[0], [1.0 / 63.0; 3]);
    }
}
