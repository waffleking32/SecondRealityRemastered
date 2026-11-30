//! The plasma's palettes and their fades.
//!
//! Adapted from the port's `bins/secondreality/src/parts/plzpart/copper.rs`:
//! `build_pals` (`:33-95`, `PLZ.C:181-217`), and the `fadepal` accumulation
//! of `do_drop` (`:244-273`, `COPPER.ASM:189-268`) with the colour-half clear
//! of `clear_colour_half` (`PLZ.C:81`, the port's `docs/fidelity/bugs.md` §1).
//!
//! The original fades through 768 8.8 accumulators: each fade step adds the
//! table's step value, and the DAC shows six bits of the high byte. `pals[0]`'s
//! steps are `(v − 63)·2`, so its accumulators run down from 0, which the DAC
//! reads as 63, 62, …: a fade from white. The others' steps are `v·8`, from
//! black. A palette switch zeroes only the high bytes, so each fade starts
//! from the previous one's leftover fractions.

use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;

use srr_core::Style;

use crate::tables::parse_inc;

/// `PLZ.C:41-42`: `PTAU.INC`, the 129-entry ease.
const PTAU_INC: &str = include_str!("../../../assets/PLZPART/PTAU.INC");

/// The number of palette tables `init_plz` builds (`pals[5]` is never built).
pub const TABLES: usize = 5;

/// The fade steps of each table's fade: `pals[0]` runs at drop counter
/// 129–255, the others at drop steps 66–96.
pub fn fade_steps(n: usize) -> u32 {
    if n == 0 { 127 } else { 31 }
}

/// One 256-entry palette of RGB in 0–1.
pub type Rgb256 = [[f32; 3]; 256];

/// The palette tables, built once.
#[derive(Clone)]
pub struct Palettes {
    /// The 6-bit target colours, `pals[0..5]`, entry order.
    targets: [[[u8; 3]; 256]; TABLES],
    /// The same tables in real arithmetic, in 0–1: the smooth style's.
    smooth: [Rgb256; TABLES],
    /// The per-step accumulator increments, as `PLZ.C:215-217` scales them.
    steps: [[u16; 768]; TABLES],
    /// The accumulators each table's fade starts from: zero for `pals[0]`, then
    /// the previous fade's full run with its colour half cleared.
    starts: [[u16; 768]; TABLES],
}

/// One table's 768 bytes in the arithmetic `A` (the classic's integers or
/// the smooth style's reals).
struct Arithmetic<'a, T> {
    /// `ptau[x]`.
    p: &'a dyn Fn(f64) -> T,
    /// `v * num / den`.
    scale: &'a dyn Fn(T, i32, i32) -> T,
    /// `pals[4]`'s index `a * 64 / 75`.
    index75: &'a dyn Fn(usize) -> f64,
}

/// A run of entries: its loop's range of `a` and the colour at each.
type Run<'a, T> = (std::ops::Range<usize>, &'a dyn Fn(usize) -> [T; 3]);

/// `init_plz`'s five tables (`PLZ.C:181-213`), in the arithmetic given.
fn construct<T: Copy + Default>(ar: &Arithmetic<T>) -> [[T; 768]; TABLES] {
    let p = |a: usize| (ar.p)(a as f64);
    let half = |a: usize| (ar.scale)(p(a), 1, 2);
    let mut raw = [[T::default(); 768]; TABLES];
    let fill = |pal: &mut [T; 768], runs: &[Run<T>]| {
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
            (1..64, &|_| [half(0); 3]),
            (0..64, &|a| [half(a); 3]),
            (0..64, &|a| [half(63 - a); 3]),
            (0..64, &|_| [half(0); 3]),
        ],
    );
    // "white II".
    fill(
        &mut raw[4],
        &[
            (1..75, &|a| [(ar.p)((63.0 - (ar.index75)(a)).max(0.0)); 3]),
            (0..106, &|_| [T::default(); 3]),
            (0..75, &|a| {
                let v = (ar.p)((ar.index75)(a));
                [(ar.scale)(v, 8, 10), (ar.scale)(v, 9, 10), v]
            }),
        ],
    );
    raw
}

/// `PLZ.C:164-167`, the line that wrote `PTAU.INC`: `cos(a*DPII/128 +
/// 3.1415926535)*31 + 32`, with `DPII` = `3.1415926535*2.0` (`PLZ.C:8`). The
/// original stores it in a `char`, truncating; entry 0 it sets to 0. With
/// the full-precision π here it truncates to the same 128 values.
fn ptau_formula(a: f64) -> f64 {
    (a * TAU / 128.0 + PI).cos() * 31.0 + 32.0
}

/// The formula over a real `a` in 0–64, with the original's 0 at entry 0:
/// linear from it to entry 1.
fn ptau_real(a: f64) -> f64 {
    if a < 1.0 {
        a.max(0.0) * ptau_formula(1.0)
    } else {
        ptau_formula(a)
    }
}

/// What a truncated value `v` stands for: truncation lowers a value by half
/// a step on average, so `v − ½` is within half a step of `⌊v⌋`. Zero stays
/// zero.
fn centred(v: f64) -> f64 {
    (v - 0.5).max(0.0)
}

/// The smooth style's `ptau`: the ease `PTAU.INC` truncates, for a real `a`
/// in 0–64, in 6-bit steps. Within half a step of every table entry, and 0
/// at entry 0 as the original's is.
pub fn ease(a: f64) -> f64 {
    centred(ptau_real(a))
}

impl Palettes {
    /// Build `pals[0..5]` exactly as `init_plz` does, and their real-valued
    /// forms.
    pub fn build() -> Palettes {
        let ptau = parse_inc(PTAU_INC).expect("PTAU.INC parses");
        assert_eq!(ptau.len(), 129, "PTAU.INC holds 129 values");
        let raw = construct(&Arithmetic::<i32> {
            p: &|a| ptau[a as usize],
            scale: &|v, num, den| v * num / den,
            index75: &|a| (a * 64 / 75) as f64,
        });
        // The whole construction in reals, truncated nowhere: the classic's
        // `ptau[a] / 2` is `⌊formula(a) / 2⌋`, so one centring at the end
        // keeps every entry within half a step of it.
        let real = construct(&Arithmetic::<f64> {
            p: &ptau_real,
            scale: &|v, num, den| v * f64::from(num) / f64::from(den),
            index75: &|a| a as f64 * 64.0 / 75.0,
        });
        let smooth: [Rgb256; TABLES] = std::array::from_fn(|n| {
            std::array::from_fn(|e| {
                std::array::from_fn(|c| (centred(real[n][3 * e + c]) / 63.0) as f32)
            })
        });

        let mut targets = [[[0u8; 3]; 256]; TABLES];
        let mut steps = [[0u16; 768]; TABLES];
        for n in 0..TABLES {
            for (i, &v) in raw[n].iter().enumerate() {
                assert!((0..=63).contains(&v), "pals[{n}][{i}] = {v} is not 6-bit");
                targets[n][i / 3][i % 3] = v as u8;
                // `PLZ.C:215-217`: `(v-63)*2` over `pals[0]`, `*8` over the rest.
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
            smooth,
            steps,
            starts,
        }
    }

    /// `pals[n]`'s 6-bit target colours divided by 63.
    pub fn target(&self, n: usize) -> Rgb256 {
        self.targets[n].map(|rgb| rgb.map(six_bit))
    }

    /// `pals[n]` built from the real-valued formula behind `PTAU.INC`, with
    /// real halving, scaling and (`pals[4]`) indexing, and centred on the
    /// truncated original ([`ease`]): no ramp entry repeats its neighbour.
    pub fn smooth_target(&self, n: usize) -> Rgb256 {
        self.smooth[n]
    }

    /// The original's accumulators for `pals[n]` after `step` fade steps.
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

/// `pals[n]`'s fade after `step` steps, counted from the fade's start (and
/// clamped to its length). `pals[0]` fades from white over 127 steps, the
/// others from black over 31.
///
/// - `Classic` shows the DAC's six bits of the original's accumulators,
///   including the leftover fractions carried across each switch. Its step 0
///   of `pals[0]` is the white `init_plz` sets (`PLZ.C:179`) before the first
///   upload.
/// - `Smooth` interpolates linearly from white or black to the real-valued
///   target ([`Palettes::smooth_target`]); nothing rounds to six bits.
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
            pals.smooth_target(n)
                .map(|rgb| rgb.map(|to| from * (1.0 - f) + to * f))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The classic tables' equal neighbouring entries, `pals[0..5]`.
    const CLASSIC_FLATS: [usize; TABLES] = [45, 39, 193, 102, 152];
    /// `pals[4]`'s largest distance from the classic, in 6-bit steps.
    const PALS4_WORST: f32 = 2.2;

    #[test]
    fn the_first_fade_runs_from_white_over_127_steps() {
        assert!(
            fade(0, 0, Style::Smooth)
                .iter()
                .all(|c| c.iter().all(|&v| v == 1.0))
        );
        assert_eq!(
            fade(0, 127, Style::Smooth),
            Palettes::build().smooth_target(0)
        );
    }

    #[test]
    fn the_later_fades_run_from_black_over_31_steps() {
        for n in 1..TABLES {
            assert_eq!(fade(n, 0, Style::Smooth), [[0.0; 3]; 256]);
            assert_eq!(
                fade(n, 31, Style::Smooth),
                Palettes::build().smooth_target(n)
            );
            assert_eq!(fade(n, 99, Style::Smooth), fade(n, 31, Style::Smooth));
        }
    }

    #[test]
    fn the_built_tables_are_the_originals() {
        let pals = Palettes::build();
        // Entry 0 stays black; `pals[0]` entry 63 is ptau[63] red (62: PTAU.INC's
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
        // The leak is real on these tables: some accumulator starts `pals[1]`'s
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

    /// `PLZ.C:164-167` writes `PTAU.INC`: entry 0 is 0, and entry `a` is
    /// `cos(a·DPII/128 + π)·31 + 32` stored in a `char`, which truncates.
    #[test]
    fn the_generating_formula_truncated_is_every_ptau_entry() {
        let ptau = parse_inc(PTAU_INC).unwrap();
        assert_eq!(ptau[0], 0);
        for (a, &v) in ptau.iter().enumerate().skip(1) {
            assert_eq!(ptau_formula(a as f64) as i32, v, "PTAU[{a}]");
        }
    }

    #[test]
    fn the_ease_is_continuous_and_within_half_a_step_of_ptau() {
        let ptau = parse_inc(PTAU_INC).unwrap();
        assert_eq!(ease(0.0), 0.0);
        for (a, &v) in ptau.iter().enumerate().take(64) {
            let d = (ease(a as f64) - f64::from(v)).abs();
            assert!(d <= 0.5 + 1e-9, "ease({a}) is {d} from PTAU");
        }
        // Strictly rising over the 64 knots the palettes use, and continuous
        // where the original's zero meets the formula.
        for a in 0..63 {
            assert!(ease(f64::from(a) + 1.0) > ease(f64::from(a)));
        }
        assert!((ease(1.0) - ease(1.0 - 1e-9)).abs() < 1e-6);
        assert!((ease(1.0) - (ptau_formula(1.0) - 0.5)).abs() < 1e-12);
    }

    fn flat_intervals(pal: &Rgb256, range: std::ops::Range<usize>) -> usize {
        range.filter(|&e| pal[e] == pal[e + 1]).count()
    }

    /// `pals[2]`'s rising ramp is entries 64–127 and its falling ramp 128–191,
    /// meeting in one flat interval at the top (both ends are `p(63)/2`).
    #[test]
    fn the_smooth_grey_ramps_have_no_flat_interval() {
        let pals = Palettes::build();
        let (classic, smooth) = (pals.target(2), pals.smooth_target(2));
        // The integer halving leaves 65 of the 127 intervals flat.
        assert_eq!(flat_intervals(&classic, 64..191), 65);
        // Real-valued, only the top's own interval is.
        assert_eq!(flat_intervals(&smooth, 64..191), 1);
        assert_eq!(smooth[127], smooth[128]);
        for e in 64..127 {
            assert!(smooth[e + 1][0] > smooth[e][0], "entry {e} rises");
            assert!(
                smooth[e + 65][0] < smooth[e + 64][0],
                "entry {} falls",
                e + 64
            );
        }
    }

    /// Neighbouring smooth entries are equal only where the construction is
    /// constant: a ramp's turn (two runs meeting on the same colour) and the
    /// constant runs.
    #[test]
    fn smooth_entries_repeat_only_where_the_construction_is_constant() {
        let pals = Palettes::build();
        let flats = |n: usize| flat_intervals(&pals.smooth_target(n), 0..255);
        // The three joins between the four runs.
        assert_eq!(flats(0), 3);
        assert_eq!(flats(1), 3);
        // The black runs 0–64 and 191–255, and the top.
        assert_eq!(flats(2), 64 + 1 + 64);
        // The three joins and the constant blue run 192–255.
        assert_eq!(flats(3), 3 + 63);
        // The black run 74–181.
        assert_eq!(flats(4), 107);
        // The classic tables repeat far more often.
        let classic: Vec<usize> = (0..TABLES)
            .map(|n| flat_intervals(&pals.target(n), 0..255))
            .collect();
        assert_eq!(classic, CLASSIC_FLATS);
    }

    #[test]
    fn the_smooth_palettes_stay_within_half_a_step_of_the_classic() {
        let pals = Palettes::build();
        let worst = |n: usize| {
            let (classic, smooth) = (pals.target(n), pals.smooth_target(n));
            let mut worst = 0.0f32;
            for e in 0..256 {
                for c in 0..3 {
                    assert!((0.0..=1.0).contains(&smooth[e][c]));
                    worst = worst.max((smooth[e][c] - classic[e][c]).abs() * 63.0);
                }
            }
            worst
        };
        for n in 0..4 {
            assert!(
                worst(n) <= 0.5 + 1e-4,
                "pals[{n}] is {} steps off",
                worst(n)
            );
        }
        // `pals[4]` is never shown (the plasma exits before its fade). Its
        // integer index `a·64/75` and `·8/10`, `·9/10` are real-valued in
        // smooth, which moves an entry by up to two steps.
        assert!(worst(4) <= PALS4_WORST, "pals[4] is {} steps off", worst(4));
    }

    #[test]
    fn a_smooth_fade_stays_fractional() {
        // Mid-fade and at its end, the grey ramp holds values that are no
        // multiple of a 6-bit step.
        for step in [7, 16, 31] {
            let pal = fade(2, step, Style::Smooth);
            let off_grid = (64..192)
                .filter(|&e| {
                    let v = pal[e][0] * 63.0;
                    (v - v.round()).abs() > 0.01
                })
                .count();
            assert!(
                off_grid > 100,
                "step {step}: {off_grid} entries off the grid"
            );
            assert_eq!(flat_intervals(&pal, 64..191), 1, "step {step}");
        }
    }

    #[test]
    fn the_classic_palettes_are_untouched_six_bit_integers() {
        let pals = Palettes::build();
        for n in 0..TABLES {
            for step in [0, 1, 15, fade_steps(n)] {
                for rgb in fade(n, step, Style::Classic) {
                    for v in rgb {
                        assert_eq!(v, (v * 63.0).round() / 63.0);
                    }
                }
            }
        }
        // `pals[2]` is `PTAU/2` in integers.
        let ptau = parse_inc(PTAU_INC).unwrap();
        for (a, &v) in ptau.iter().enumerate().take(64) {
            assert_eq!(pals.targets[2][64 + a], [(v / 2) as u8; 3]);
        }
    }
}
