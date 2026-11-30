//! DDSTARS as a pure function of time (spec §3): the passes, the fade and
//! the text at an instant. The lives replay (spec §4.1) runs once, in
//! [`Timeline::new`].

use srr_core::Style;

use crate::frame::{Family, members};
use crate::stars::{LAST_PASS, Lives};
use crate::tables::{STAR_COLOURS, TEXT_COLOURS, fade_b, palette};
use crate::text::{band, clears_298};

/// The part's length (73.77 s): MUSIC0's order 77 ends and loops there.
pub const DURATION_TICKS: f64 = 5170.0;

/// The last instant [`Timeline::at`] evaluates: later times hold it.
const LAST_INSTANT: f64 = DURATION_TICKS - 0.001;

/// What the screen shows at one instant.
#[derive(Clone, Debug, PartialEq)]
pub struct DdstarsState {
    pub style: Style,
    /// The fraction of a pass the members are extrapolated by: 0 in classic.
    pub f: f64,
    /// The passes the frame shows (spec §4.2), built at `t`.
    pub members: Vec<(i32, Family)>,
    /// The eight entries, 6-bit display values, faded by the fade's `b`:
    /// classic's integer one, smooth's continuous one.
    pub palette: [[f32; 3]; 8],
    /// The block's first source row and `A` (whole in classic).
    pub text: Option<(usize, f64)>,
    /// classic's scanline-298 clear (`A` 1 or 2); never in smooth.
    pub clear_298: bool,
}

/// The lives and the times they are shown at.
pub struct Timeline {
    lives: Lives,
}

impl Default for Timeline {
    fn default() -> Timeline {
        Timeline::new()
    }
}

impl Timeline {
    /// Replays the lives to [`LAST_PASS`], once.
    pub fn new() -> Timeline {
        Timeline {
            lives: Lives::replay(LAST_PASS),
        }
    }

    pub fn lives(&self) -> &Lives {
        &self.lives
    }

    /// The state at `ticks` (effect ticks, 70.086 a second). From 5,170 on
    /// this is the state at 5,169.999; before 0, and for NaN, the state at 0.
    pub fn at(&self, ticks: f64, style: Style) -> DdstarsState {
        let ticks = if ticks.is_nan() { 0.0 } else { ticks };
        let tau = ticks.clamp(0.0, LAST_INSTANT);
        let t = tau.floor() as i64;
        match style {
            Style::Classic => {
                let b = fade_b(t);
                let text = band(t as f64);
                DdstarsState {
                    style,
                    f: 0.0,
                    members: members(t),
                    palette: palette(b).map(|c| c.map(f32::from)),
                    text,
                    clear_298: text.is_some_and(|(_, a)| clears_298(a as i64)),
                }
            }
            Style::Smooth => {
                // `clamp(8(τ + 1), 0, 255) · min(τ, 1)`: 0 at τ = 0, 16 at 1.
                let b = (8.0 * (tau + 1.0)).clamp(0.0, 255.0) * tau.min(1.0);
                let scale = |c: [u32; 3]| c.map(|c| (f64::from(c) * b / 256.0) as f32);
                let fixed = |c: [u8; 3]| c.map(f32::from);
                DdstarsState {
                    style,
                    f: tau - t as f64,
                    members: members(t),
                    palette: [
                        [0.0; 3],
                        scale(STAR_COLOURS[0]),
                        scale(STAR_COLOURS[1]),
                        scale(STAR_COLOURS[2]),
                        [0.0; 3],
                        fixed(TEXT_COLOURS[0]),
                        fixed(TEXT_COLOURS[1]),
                        fixed(TEXT_COLOURS[2]),
                    ],
                    text: band(tau),
                    clear_298: false,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timeline_follows_the_ports_ticks() {
        let tl = &Timeline::new();
        assert_eq!(tl.lives().xy.len(), 36_784);

        let c = tl.at(1486.7, Style::Classic);
        assert_eq!(c.f, 0.0);
        assert_eq!(c.text, Some((1, 32.0)));
        assert_eq!(c.members, members(1486));
        assert_eq!(c.palette, palette(255).map(|c| c.map(f32::from)));
        assert!(!c.clear_298);
        assert!(tl.at(2696.2, Style::Classic).clear_298);

        let s = tl.at(1486.5, Style::Smooth);
        assert_eq!(s.f, 0.5);
        assert_eq!(s.text, Some((1, 32.5)));
        assert_eq!(s.members, members(1486));

        // The fade's b through entry 3's blue (63 · b / 256): smooth's is 0
        // at tick 0, 6 at 0.5 and 16 at 1; classic's starts at 8.
        let blue = |t: f64, style| tl.at(t, style).palette[3][2];
        assert_eq!(blue(0.0, Style::Smooth), 0.0);
        assert_eq!(blue(0.5, Style::Smooth), (63.0 * 6.0 / 256.0) as f32);
        assert_eq!(blue(1.0, Style::Smooth), (63.0 * 16.0 / 256.0) as f32);
        assert_eq!(blue(0.0, Style::Classic), 1.0);

        // The palettes: classic's integer one, smooth's continuous one.
        let cp = tl.at(31.0, Style::Classic).palette;
        assert_eq!(cp[1], [16.0, 20.0, 25.0]);
        assert_eq!(cp[5], [10.0, 20.0, 35.0]);
        let sp = tl.at(40.0, Style::Smooth).palette;
        assert!((sp[3][2] - 63.0 * 255.0 / 256.0).abs() < 1e-4);
        assert_eq!(sp[7], [30.0, 40.0, 60.0]);
        assert_eq!([sp[0], sp[4]], [[0.0; 3]; 2]);

        for style in [Style::Classic, Style::Smooth] {
            assert_eq!(tl.at(9000.0, style), tl.at(5169.999, style));
            assert_eq!(tl.at(5170.0, style), tl.at(5169.999, style));
            assert_eq!(tl.at(-3.0, style), tl.at(0.0, style));
            assert_eq!(tl.at(f64::NAN, style), tl.at(0.0, style));
        }
        assert_eq!(tl.at(9000.0, Style::Classic).members, members(5169));
        assert!(tl.at(0.0, Style::Classic).members.is_empty());
    }
}
