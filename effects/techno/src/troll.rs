//! The troll (spec §4.6, ticks 3396–3967): the picture, its pan in from the
//! right, the ripple as it lands and the fade's flash.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/techno/`
//! `troll.rs` (`troll_pan`, `troll_ripple`), `mod.rs` (the `TROLL.UP` load)
//! and `tables.rs` (`troll_fade`).

use anyhow::{Context, ensure};
use srr_core::Style;

use crate::sin1024::SIN1024;

/// `TROLL.UP`: the Origin RLE picture, 320×400, 256 colours.
pub const TROLL_UP: &[u8] = include_bytes!("../../../assets/TECHNO/TROLL.UP");
/// The picture's size in pixels.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 400;

/// The order wait ends (35:49): the pan's first tick.
pub const PAN_TICK: i64 = 3445;
/// The pan's last tick: `xpos` first reaches 320, and the picture is at
/// rest (ruling TC6: smooth extends its painted edges sideways from here).
pub const REST_TICK: i64 = RIPPLE_TICK - 1;
/// Smooth fades the edge extension in over this many ticks from
/// `REST_TICK`, so the margins do not pop from black in one tick.
pub const REST_FADE_TICKS: f64 = 8.0;
/// The ripple's first tick, the frame after the pan reaches 320.
pub const RIPPLE_TICK: i64 = 3498;
/// The ripple's 50 frames end; `xpos` holds at 320 from here.
pub const HOLD_TICK: i64 = 3548;
/// The last fade table (`+0`).
const FADE_LAST: i64 = RIPPLE_TICK + 15;

/// The decoded picture: row-major indices and the 6-bit palette.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub pixels: Vec<u8>,
    pub palette: [[u8; 3]; 256],
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("pixels", &self.pixels.len())
            .finish_non_exhaustive()
    }
}

/// `TROLL.UP` through `sr_assets::load_any`, checked to be 320×400.
pub fn decode() -> anyhow::Result<Picture> {
    let image = sr_assets::load_any(TROLL_UP).context("decoding TECHNO/TROLL.UP")?;
    ensure!(
        (usize::from(image.width()), usize::from(image.height())) == (WIDTH, HEIGHT),
        "TROLL.UP is {}x{}, not 320x400",
        image.width(),
        image.height()
    );
    let palette = std::array::from_fn(|i| image.palette.entry(i as u8));
    Ok(Picture {
        pixels: image.pixels().to_vec(),
        palette,
    })
}

fn sin(i: i32) -> i32 {
    i32::from(SIN1024[i.rem_euclid(1024) as usize])
}

/// The integer `xpos` at a whole tick: 0 before the pan; the pan
/// (`xpos += xa/4`, clamped at 320, else `xa += 1`); the ripple
/// (`320 + SIN[ripple]/ripplep`); 320 from [`HOLD_TICK`].
fn xpos_at(t: i64) -> i32 {
    if t < PAN_TICK {
        return 0;
    }
    if t >= HOLD_TICK {
        return 320;
    }
    let (mut x, mut xa) = (0i32, 0i32);
    let mut tick = PAN_TICK;
    // `troll_pan`: the tick that finds 320 starts the ripple instead.
    while x != 320 {
        x += xa / 4;
        if x > 320 {
            x = 320;
        } else {
            xa += 1;
        }
        if tick == t {
            return x;
        }
        tick += 1;
    }
    debug_assert_eq!(tick, RIPPLE_TICK);
    let (mut ripple, mut ripplep) = (0i32, 8i32);
    loop {
        ripplep = if ripplep > 1023 {
            1024
        } else {
            ripplep * 5 / 4
        };
        x = 320 + sin(ripple) / ripplep;
        ripple += ripplep + 100;
        if tick == t {
            return x;
        }
        tick += 1;
    }
}

/// The picture's x position: 0 is just off the right edge, 320 at rest.
/// Classic: the integer `xpos` of the whole tick. Smooth: interpolated
/// between ticks.
pub fn xpos(ticks: f64, style: Style) -> f64 {
    let t = ticks.floor();
    let x0 = f64::from(xpos_at(t as i64));
    match style {
        Style::Classic => x0,
        Style::Smooth => {
            let x1 = f64::from(xpos_at(t as i64 + 1));
            x0 + (x1 - x0) * (ticks - t)
        }
    }
}

/// The fade's 6-bit offset added to every palette entry (clamped at 63):
/// `45 − 3(T − 3498)` over 3498–3513, else 0. Smooth is continuous.
pub fn fade(ticks: f64, style: Style) -> f64 {
    let t = match style {
        Style::Classic => ticks.floor(),
        Style::Smooth => ticks,
    };
    if (RIPPLE_TICK as f64..=FADE_LAST as f64).contains(&t) {
        45.0 - 3.0 * (t - RIPPLE_TICK as f64)
    } else {
        0.0
    }
}

/// The edge extension's weight (ruling TC6): 0 before `REST_TICK`, then 1
/// in classic (which ignores it) and a linear ramp over `REST_FADE_TICKS`
/// (3497–3505) in smooth.
pub fn rest(ticks: f64, style: Style) -> f64 {
    let since = ticks - REST_TICK as f64;
    match style {
        _ if since < 0.0 => 0.0,
        Style::Classic => 1.0,
        Style::Smooth => (since / REST_FADE_TICKS).min(1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_troll_decodes_and_slides() {
        let p = decode().unwrap();
        assert_eq!(p.pixels.len(), WIDTH * HEIGHT);
        assert!(p.pixels.iter().all(|&i| i <= 95));
        let painted: Vec<usize> = (0..WIDTH)
            .filter(|&x| (0..HEIGHT).any(|y| p.pixels[y * WIDTH + x] != 0))
            .collect();
        assert_eq!(
            (painted[0], *painted.last().unwrap(), painted.len()),
            (44, 276, 233)
        );
        assert_eq!(p.palette[0], [0, 0, 0]);
        assert_eq!(p.palette[23], [28, 34, 40]);
        assert_eq!(p.palette[44], [28, 13, 7]);
        assert_eq!(p.palette[69], [38, 34, 34]);

        let c = |t: i64| xpos(t as f64, Style::Classic);
        assert_eq!(c(3400), 0.0);
        for (t, x) in [
            (3445, 0.0),
            (3464, 40.0),
            (3465, 45.0),
            (3480, 144.0),
            (3497, 320.0),
        ] {
            assert_eq!(c(t), x, "tick {t}");
        }
        let ripple: Vec<f64> = (3498..=3505).map(c).collect();
        assert_eq!(
            ripple,
            [320.0, 333.0, 336.0, 332.0, 323.0, 317.0, 313.0, 315.0]
        );
        for t in [3512, 3547, 3548, 3967] {
            assert_eq!(c(t), 320.0, "tick {t}");
        }

        let f = |t: i64| fade(t as f64, Style::Classic);
        assert_eq!(
            (f(3497), f(3498), f(3505), f(3513), f(3514)),
            (0.0, 45.0, 24.0, 0.0, 0.0)
        );
    }

    #[test]
    fn smooth_slides_between_ticks() {
        assert_eq!(xpos(3497.5, Style::Smooth), 320.0);
        assert_eq!(xpos(3464.5, Style::Smooth), 42.5);
        assert_eq!(fade(3498.5, Style::Smooth), 43.5);
        assert_eq!(fade(3498.5, Style::Classic), 45.0);
    }

    /// Spec §4.6: classic switches the extension on at 3497; smooth fades it
    /// in over 3497–3505.
    #[test]
    fn the_edge_extension_fades_in() {
        let c = |t: f64| rest(t, Style::Classic);
        assert_eq!((c(3496.9), c(3497.0), c(3600.0)), (0.0, 1.0, 1.0));
        let s = |t: f64| rest(t, Style::Smooth);
        assert_eq!(
            (s(3496.9), s(3497.0), s(3501.0), s(3505.0), s(3600.0)),
            (0.0, 0.0, 0.5, 1.0, 1.0)
        );
    }
}
