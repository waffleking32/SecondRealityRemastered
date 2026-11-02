//! The opening's motion: `zoomer2`'s wipe (`ZOOMER.C:38-69`) and the plate's
//! bounce (`MAIN.C:320-351`), as pure functions of the body number, plus the
//! band the bounce's `yy` puts the plate in (spec §4.2, §4.3).
//!
//! Adapted from the port's `bins/secondreality/src/parts/glenz/intro.rs`
//! (`Zoomer::tick`, `Bounce::tick`), with the buffer writes dropped.

use srr_core::Style;

/// The wipe's drawn bodies: the 47th caps `zy` at 260 and the 48th breaks.
pub const WIPE_BODIES: u32 = 47;
/// The bounce's drawn bodies: the 178th's spring test breaks.
pub const BOUNCE_BODIES: u32 = 177;

/// `zy`'s cap (`ZOOMER.C:44-45`).
const ZOOMER_MAX: i32 = 260;
/// The field's fade target and its frame cap (`ZOOMER.C:59-65`).
const FADE_LEVEL: i32 = 30;
const FADE_CAP: i32 = 32;
/// The spring limit `48*16` (`MAIN.C:325`).
const BOUNCE_LIMIT: i32 = 48 * 16;

/// One wipe body's state, in 400-line rows and 6-bit grey.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wipe {
    /// The top band covers rows `0..=zy`.
    pub zy: i32,
    /// The bottom band covers rows `399 - zy2..=399`.
    pub zy2: i32,
    /// The field's grey: `(0·b + 30·c) >> 5` with `c = min(n − 1, 32)`; the
    /// inherited colour is black in a fresh run.
    pub grey: i32,
}

/// Wipe body `n` (1..=47; later bodies repeat the 47th): `zya += 1;
/// zy += zya/4; zy = min(zy, 260); zy2 = 125·zy/260`, from 0.
pub fn wipe_body(n: u32) -> Wipe {
    let (mut zy, mut zya) = (0i32, 0i32);
    for _ in 0..n.min(WIPE_BODIES) {
        zya += 1;
        zy = (zy + zya / 4).min(ZOOMER_MAX);
    }
    // The body's `frame` counts the bodies before it.
    let c = (n.max(1) as i32 - 1).min(FADE_CAP);
    Wipe {
        zy,
        zy2: 125 * zy / 260,
        grey: (FADE_LEVEL * c) >> 5,
    }
}

/// The bounce's `yy` after body `n` (1..=177; 767 from 177 on, 0 for 0):
/// `ya += 1; yy += ya; if yy > 768 { yy −= ya; ya = −ya·2/3; if −4 < ya < 4
/// { stop } }`, from `yy = ya = 0`.
pub fn bounce_yy(n: u32) -> i32 {
    let (mut yy, mut ya) = (0i32, 0i32);
    for _ in 0..n.min(BOUNCE_BODIES) {
        ya += 1;
        yy += ya;
        if yy > BOUNCE_LIMIT {
            yy -= ya;
            // C's truncating divide, as the port's.
            ya = -ya * 2 / 3;
            if ya > -4 && ya < 4 {
                break;
            }
        }
    }
    yy
}

/// The plate's band `(y1, y2)` in 200-line rows for a (possibly
/// interpolated) `yy`. Classic: `y = ⌊yy⌋/16`, `y1 = 130 + y/2`,
/// `y2 = 130 + 3y/2` in integers (`MAIN.C:331-334`); smooth: `130 + yy/32`,
/// `130 + 3yy/32`.
pub fn band(yy: f64, style: Style) -> (f64, f64) {
    match style {
        Style::Classic => {
            let y = yy.floor() as i32 / 16;
            (f64::from(130 + y / 2), f64::from(130 + y * 3 / 2))
        }
        Style::Smooth => (130.0 + yy / 32.0, 130.0 + 3.0 * yy / 32.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use srr_core::Style;

    #[test]
    fn the_wipe_takes_47_bodies() {
        assert_eq!(WIPE_BODIES, 47);
        assert_eq!(
            wipe_body(47),
            Wipe {
                zy: 260,
                zy2: 125,
                grey: 30
            }
        );
        assert!(wipe_body(46).zy < 260);
        let greys: Vec<i32> = (1..=3).map(|n| wipe_body(n).grey).collect();
        assert_eq!(greys, [0, 0, 1]);
    }

    #[test]
    fn the_bounce_takes_177_bodies() {
        assert_eq!(BOUNCE_BODIES, 177);
        let yy: Vec<i32> = (1..=4).map(bounce_yy).collect();
        assert_eq!(yy, [1, 3, 6, 10]);
        assert_eq!(bounce_yy(177), 767);
        assert_eq!(bounce_yy(500), 767);
        assert_eq!(band(767.0, Style::Classic), (153.0, 200.0));
        assert_eq!(band(0.0, Style::Classic), (130.0, 130.0));
    }
}
