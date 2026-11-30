//! The troll (spec §4.6, ticks 3396–3967): the picture, its pan in from the
//! right, the ripple as it lands and the fade's flash.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/techno/`
//! `troll.rs` (`troll_pan`, `troll_ripple`), `mod.rs` (the `TROLL.UP` load)
//! and `tables.rs` (`troll_fade`).

use anyhow::{Context, ensure};
use srr_core::Style;
use srr_gpu::srgb;
use srr_picture::stage::{self, Stage};

use crate::sin1024::SIN1024;

/// `TROLL.UP`: the Origin RLE picture, 320×400, 256 colours.
pub const TROLL_UP: &[u8] = include_bytes!("../../../assets/TECHNO/TROLL.UP");
/// The picture's size in pixels.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 400;

/// The painting's columns, 44–276 inclusive, on every row: the other 87
/// columns are index 0, the picture's own black border.
pub const PAINTED: (usize, usize) = (44, 276);
/// The painting's width in units, 233: the troll's frame fits
/// `fit_inside(FIT_W, 240)`.
pub const FIT_W: f64 = (PAINTED.1 + 1 - PAINTED.0) as f64;

/// The order wait ends (35:49): the pan's first tick.
pub const PAN_TICK: i64 = 3445;
/// The pan's last tick: `xpos` first reaches 320, and the picture is at
/// rest.
pub const REST_TICK: i64 = RIPPLE_TICK - 1;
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

/// The smooth style's index picture: the painting, with every row's
/// border texels (index 0, left of column 44 and right of 276) holding the
/// row's painted edge texel. The shader draws the painting's edge itself and
/// the stage beyond it (`techno.wgsl`'s `troll_smooth`), so none of this
/// border is ever shown; filling it keeps the border's black out of the
/// filter's taps and the mip levels along the painting's edge.
pub fn painted_indices(p: &Picture) -> Vec<u8> {
    let mut out = p.pixels.clone();
    for row in out.as_chunks_mut::<WIDTH>().0 {
        let (left, right) = (row[PAINTED.0], row[PAINTED.1]);
        row[..PAINTED.0].fill(left);
        row[PAINTED.1 + 1..].fill(right);
    }
    out
}

/// The smooth picture as 8-bit RGBA, row-major: [`painted_indices`] through
/// the palette, each 6-bit value rounded to 8 bits. It is the form the
/// troll's replacement art takes (its border holds each row's edge texels,
/// as `assets/art/troll.png`'s does); enlarged by nearest neighbour
/// (`srr_picture::art::nearest_png`) it is art that is the picture itself,
/// for tests that compare the art path with the index path.
pub fn painted_rgba(p: &Picture) -> Vec<[u8; 4]> {
    let to8 = |v: u8| (f32::from(v) / 63.0 * 255.0).round() as u8;
    painted_indices(p)
        .iter()
        .map(|&i| {
            let [r, g, b] = p.palette[usize::from(i)].map(to8);
            [r, g, b, 255]
        })
        .collect()
}

/// The troll's stage (`srr_picture::stage`, as JPLOGO's): the painting, columns 44–276, in its own palette, blurred. It is
/// what smooth shows around the painting where the original shows the
/// picture's black border and the black beyond it.
pub fn stage(p: &Picture) -> Stage {
    stage::build(FIT_W as usize, HEIGHT, |x, y| {
        p.palette[usize::from(p.pixels[y * WIDTH + PAINTED.0 + x])]
            .map(|v| f64::from(srgb::decode(f32::from(v) / 63.0)))
    })
}

/// The share of the stage's light that shows while the painting slides in,
/// for the painting's left edge at `left` units, the frame's right edge at
/// `frame_right`: the square root of the share of the painting's 233 columns
/// that has entered the frame (JPLOGO's entry rule). 0 before
/// the painting shows, 1 from the tick it is all inside, and through the
/// ripple.
pub fn stage_shown(left: f64, frame_right: f64) -> f64 {
    ((frame_right - left) / FIT_W).clamp(0.0, 1.0).sqrt()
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

    /// The painting is columns 44–276 of every row, with no index 0 inside
    /// it; the smooth picture fills the border with each row's edge texels.
    #[test]
    fn the_painting_is_columns_44_to_276() {
        let p = decode().unwrap();
        for row in p.pixels.as_chunks::<WIDTH>().0 {
            assert!(row[..PAINTED.0].iter().all(|&i| i == 0));
            assert!(row[PAINTED.0..=PAINTED.1].iter().all(|&i| i != 0));
            assert!(row[PAINTED.1 + 1..].iter().all(|&i| i == 0));
        }
        let filled = painted_indices(&p);
        assert_eq!(filled.len(), WIDTH * HEIGHT);
        for (row, own) in filled
            .as_chunks::<WIDTH>()
            .0
            .iter()
            .zip(p.pixels.as_chunks::<WIDTH>().0)
        {
            assert_eq!(row[PAINTED.0..=PAINTED.1], own[PAINTED.0..=PAINTED.1]);
            assert!(row[..PAINTED.0].iter().all(|&i| i == own[PAINTED.0]));
            assert!(row[PAINTED.1 + 1..].iter().all(|&i| i == own[PAINTED.1]));
        }
    }

    /// The stage is the painting alone, blurred at half its size: no black
    /// border in it, so no dark edge.
    #[test]
    fn the_stage_is_the_painting() {
        let s = stage(&decode().unwrap());
        assert_eq!((s.width, s.height, s.picture), (117, 200, (233, 400)));
        let darkest = s.rgba.chunks(4).flat_map(|p| &p[..3]).min().unwrap();
        assert!(*darkest > 30, "darkest texel {darkest}");
    }

    #[test]
    fn the_stage_comes_up_as_the_painting_enters() {
        assert_eq!(stage_shown(400.0, 373.0), 0.0);
        assert_eq!(stage_shown(373.0, 373.0), 0.0);
        assert_eq!(stage_shown(373.0 - 233.0 / 4.0, 373.0), 0.5);
        assert_eq!(stage_shown(140.0, 373.0), 1.0);
        assert_eq!(stage_shown(44.0, 373.0), 1.0);
        // The ripple overshoots to the left: still 1.
        assert_eq!(stage_shown(30.0, 277.0), 1.0);
    }
}
