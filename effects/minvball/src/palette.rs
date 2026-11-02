//! The palette and its fades (spec §4.5).
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/minvball.rs`
//! (`build_palette`, `fade`, and `physics`'s blue ramp and fade to black,
//! `MAIN.C:242-269`). Every value is a 6-bit display value.

use srr_core::Style;

/// `MAIN.C:127-147` (port `build_palette`): 16 groups of 4 at 0–63 (black,
/// then `cols[]` with G and B × `(100 + 9g)/256`, truncated), the floor's 100
/// greys at 64–163 and entry 255. Entries 164–254 are the live DAC in the port
/// and never drawn; here they are black.
pub fn base() -> [[u8; 3]; 256] {
    // `MAIN.C:72-76` `cols[]`.
    const COLS: [[u8; 3]; 4] = [[0, 0, 0], [4, 25, 30], [8, 40, 45], [16, 55, 60]];
    let mut pal = [[0u8; 3]; 256];
    // `:128-134` `for(a=0;a<16;a++) for(b=0;b<4;b++)`, c = 100+a*9.
    for a in 0..16usize {
        let c = 100 + a as u32 * 9;
        for (b, col) in COLS.iter().enumerate() {
            pal[a * 4 + b] = [
                col[0],
                (u32::from(col[1]) * c / 256) as u8,
                (u32::from(col[2]) * c / 256) as u8,
            ];
        }
    }
    // `:135-138` entry 255.
    pal[255] = [31, 0, 15];
    // `:139-147` the 100 greys at entries 64-163.
    for a in 0..100u32 {
        let c = 64 - 256 / (a + 4);
        let c = c * c / 64;
        pal[64 + a as usize] = [(c / 4) as u8; 3];
    }
    pal
}

/// The palette effect at a time (spec §4.5's table).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fx {
    /// Ticks 0–129: `max(0, v − b)`.
    FadeIn(f64),
    /// Ticks 130–2490: the palette as built.
    Normal,
    /// Ticks 2491–2529 (`MAIN.C:242-257`): R, G `+3a`, B `+4a`, clamped at 63.
    Ramp(f64),
    /// Ticks 2530 on (`MAIN.C:258-269`): every channel at this level.
    Flat(f64),
}

/// The fade-in's first tick of the main loop (`MAIN.C:171-183`'s 130 ticks).
const MAIN_FIRST_TICK: f64 = 130.0;
/// The ramp's `a = T − 2490` (palette after frame `F − 1 = T − 130`, `a = F − 2360`).
const RAMP_ZERO: f64 = 2490.0;
/// The flat fade's first tick: `63 − 2(T − 2530)`.
const FLAT_START: f64 = 2530.0;

/// The palette effect at `ticks`. Classic uses whole ticks (`b = 64 − ⌊(T − 1)/2⌋`,
/// 64 at tick 0); smooth is continuous.
pub fn fx_at(ticks: f64, style: Style) -> Fx {
    let t = match style {
        Style::Classic => ticks.floor(),
        Style::Smooth => ticks,
    };
    if t < MAIN_FIRST_TICK {
        let b = match style {
            // Port `fade`: odd tick t uploads `pal − (64 − (t−1)/2)`, held
            // over the next even tick.
            Style::Classic if t < 1.0 => 64.0,
            Style::Classic => 64.0 - ((t - 1.0) / 2.0).floor(),
            Style::Smooth => 64.0 - (t - 1.0) / 2.0,
        };
        Fx::FadeIn(b.clamp(0.0, 64.0))
    } else if t <= RAMP_ZERO {
        Fx::Normal
    } else if t < FLAT_START {
        Fx::Ramp(t - RAMP_ZERO)
    } else {
        Fx::Flat((63.0 - 2.0 * (t - FLAT_START)).max(0.0))
    }
}

/// One colour `v` (6-bit units) under `fx`. Classic truncates to integers, as
/// the DAC does.
pub fn apply(v: [f32; 3], fx: Fx, style: Style) -> [f32; 3] {
    let out = match fx {
        Fx::FadeIn(b) => v.map(|c| (c - b as f32).max(0.0)),
        Fx::Normal => v,
        Fx::Ramp(a) => {
            let a = a as f32;
            [
                (v[0] + 3.0 * a).min(63.0),
                (v[1] + 3.0 * a).min(63.0),
                (v[2] + 4.0 * a).min(63.0),
            ]
        }
        Fx::Flat(level) => [level as f32; 3],
    };
    match style {
        Style::Classic => out.map(f32::trunc),
        Style::Smooth => out,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_palette_is_the_ports() {
        let p = base();
        assert_eq!(
            [p[2], p[3], p[62], p[63]],
            [[8, 15, 17], [16, 21, 23], [8, 36, 41], [16, 50, 55]]
        );
        assert_eq!(p[64], [0, 0, 0]);
        assert_eq!(p[87], [11, 11, 11]);
        assert_eq!(p[100], [13, 13, 13]);
        assert_eq!(p[163], [15, 15, 15]);
        assert_eq!(p[255], [31, 0, 15]);
        assert!((164..255).all(|i| p[i] == [0, 0, 0]));
    }

    fn entry(t: f64, i: usize, style: Style) -> [f32; 3] {
        let v = base()[i].map(f32::from);
        apply(v, fx_at(t, style), style)
    }

    /// The port's 8-bit dump value.
    fn dac(v: f32) -> u8 {
        (f64::from(v) * 255.0 / 63.0).round() as u8
    }

    #[test]
    fn the_fades_follow_the_ports_dumps() {
        let c = Style::Classic;
        for (t, v, eight) in [
            (100.0, 0.0, 0),
            (101.0, 1.0, 4),
            (103.0, 2.0, 8),
            (129.0, 15.0, 61),
        ] {
            let got = entry(t, 163, c);
            assert_eq!(got, [v; 3], "tick {t}");
            assert_eq!(dac(got[0]), eight, "tick {t}");
        }
        assert_eq!(entry(0.0, 163, c), [0.0; 3]);
        assert_eq!(fx_at(0.0, c), Fx::FadeIn(64.0));
        assert_eq!(fx_at(1000.0, c), Fx::Normal);
        let e = entry(2491.0, 0, c);
        assert_eq!(e, [3.0, 3.0, 4.0]);
        assert_eq!(e.map(dac), [12, 12, 16]);
        let e = entry(2510.0, 0, c);
        assert_eq!(e, [60.0, 60.0, 63.0]);
        assert_eq!(e.map(dac), [243, 243, 255]);
        for (i, entry) in base().iter().enumerate() {
            let v = entry.map(f32::from);
            assert_eq!(apply(v, fx_at(2530.0, c), c), [63.0; 3], "entry {i}");
        }
        let e = entry(2540.0, 163, c);
        assert_eq!((e[0], dac(e[0])), (43.0, 174));
        let e = entry(2560.0, 163, c);
        assert_eq!((e[0], dac(e[0])), (3.0, 12));
        assert_eq!(entry(2562.0, 163, c), [0.0; 3]);
        assert_eq!(entry(2570.0, 163, c), [0.0; 3]);
        // Whole ticks: the fraction is dropped.
        assert_eq!(fx_at(101.7, c), fx_at(101.0, c));

        let s = Style::Smooth;
        assert_eq!(entry(2530.5, 163, s), [62.0; 3]);
        assert_eq!(fx_at(100.0, s), Fx::FadeIn(14.5));
        assert_eq!(fx_at(0.0, s), Fx::FadeIn(64.0));
        assert_eq!(fx_at(500.0, s), Fx::Normal);
        assert_eq!(fx_at(2500.5, s), Fx::Ramp(10.5));
        assert_eq!(entry(100.25, 163, s), [0.625; 3]);
    }
}
