//! RAYSCRL's timeline (spec §3): what a tick shows in each style.
//!
//! The port's phase machine (`bins/secondreality/src/parts/rayscrl.rs`) is
//! solved for the tick in [`crate::classic`]; this holds the part's data and
//! picks the tick, palette and smooth's continuous values per style. It is a
//! pure function of the tick.

use srr_core::Style;

use crate::classic::{self, LAST_TICK};
use crate::data::Data;
use crate::smooth;

/// What one frame shows.
#[derive(Debug, Clone, PartialEq)]
pub struct RayscrlState {
    pub style: Style,
    /// Classic: the whole tick T (as `f64`); smooth: t. Clamped to [0, 2052].
    pub tick: f64,
    /// Classic: the 6-bit palette at T (§4.3). Smooth: `MIEKKA.SCI`'s full
    /// palette, the strip's colours (smooth fades the final colour instead).
    pub palette: [[u8; 3]; 256],
    /// Smooth: the window shift N_s(t), none before 654. Classic: none (the
    /// shader derives each map's N_m from T).
    pub n_s: Option<f64>,
    /// Smooth: the ripples' phase φ(t). Classic: 0.
    pub phase: f64,
    /// Smooth: the fade's per-channel limits and subtractions (6-bit
    /// units): displayed = max(0, min(C, limit) − sub). Classic: no limit,
    /// no subtraction (the palette carries the fade).
    pub fade_limit: [f64; 3],
    pub fade_sub: [f64; 3],
}

/// The part's data, built once.
pub struct Timeline {
    pub data: Data,
}

impl std::fmt::Debug for Timeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Timeline")
            .field("data", &self.data)
            .finish()
    }
}

impl Timeline {
    pub fn new() -> anyhow::Result<Timeline> {
        Ok(Timeline { data: Data::new()? })
    }

    /// The state at continuous tick `tick`, clamped to [0, 2052].
    pub fn at(&self, tick: f64, style: Style) -> RayscrlState {
        let t = if tick.is_nan() {
            0.0
        } else {
            tick.clamp(0.0, LAST_TICK as f64)
        };
        match style {
            Style::Classic => {
                let whole = t.floor();
                RayscrlState {
                    style,
                    tick: whole,
                    palette: classic::palette(&self.data, whole as i64),
                    n_s: None,
                    phase: 0.0,
                    fade_limit: [smooth::NO_LIMIT; 3],
                    fade_sub: [0.0; 3],
                }
            }
            Style::Smooth => {
                let (fade_limit, fade_sub) = smooth::fade_terms(t);
                RayscrlState {
                    style,
                    tick: t,
                    palette: self.data.pal,
                    n_s: smooth::n_s(t),
                    phase: smooth::ripple_phase(t),
                    fade_limit,
                    fade_sub,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    fn timeline() -> &'static Timeline {
        static TL: OnceLock<Timeline> = OnceLock::new();
        TL.get_or_init(|| Timeline::new().unwrap())
    }

    const BOTH: [Style; 2] = [Style::Classic, Style::Smooth];

    #[test]
    fn the_timeline_lands_on_its_ticks() {
        let tl = timeline();
        let s = Style::Smooth;
        let c = Style::Classic;

        // The scroll starts at 654.
        assert_eq!(tl.at(653.9, s).n_s, None);
        assert_eq!(tl.at(654.0, s).n_s, Some(-2.0 / 3.0));
        assert_eq!(tl.at(1001.0, s).n_s, Some(115.0));
        assert_eq!(tl.at(1000.0, c).n_s, None);

        // Clamping, and no dependence on earlier calls.
        for style in BOTH {
            assert_eq!(tl.at(-4.0, style), tl.at(0.0, style));
            assert_eq!(tl.at(f64::NAN, style), tl.at(0.0, style));
            assert_eq!(tl.at(2053.0, style), tl.at(2052.0, style));
            assert_eq!(tl.at(1e9, style).tick, 2052.0);
            let cold = tl.at(1500.5, style);
            for t in 0..1500 {
                let _ = tl.at(f64::from(t), style);
            }
            assert_eq!(tl.at(1500.5, style), cold);
        }

        // Classic: whole ticks and its palette; 1988 is the fade-out's first
        // step (every red one lower, the blue-63 entries back at 63).
        assert_eq!(tl.at(1500.5, c).tick, 1500.0);
        assert_eq!(tl.at(1500.5, c).palette, tl.at(1500.0, c).palette);
        assert_eq!(tl.at(1988.0, c).palette, classic::palette(&tl.data, 1988));
        assert_eq!(tl.at(1988.0, c).palette[39], [52, 53, 63]);
        assert_eq!(tl.at(1987.0, c).palette[39], [53, 53, 62]);
        assert_eq!(tl.at(500.0, c).palette, classic::palette(&tl.data, 500));
        assert_eq!(tl.at(1000.0, c).phase, 0.0);
        assert!(tl.at(2052.0, c).palette.iter().flatten().all(|&v| v == 0));

        // Smooth: continuous; its fade terms are `smooth::fade`'s.
        let st = tl.at(1500.5, s);
        assert_eq!(st.tick, 1500.5);
        assert_eq!(st.palette, tl.data.pal);
        assert!((st.phase - smooth::ripple_phase(1500.5)).abs() < 1e-15);
        for t in [0.0, 8.0, 9.0, 37.5, 135.0, 1987.75, 1988.0, 2000.0, 2052.0] {
            let st = tl.at(t, s);
            let c: [f64; 3] = [53.0, 40.0, 63.0];
            let by_terms: [f64; 3] =
                std::array::from_fn(|k| (c[k].min(st.fade_limit[k]) - st.fade_sub[k]).max(0.0));
            assert_eq!(by_terms, smooth::fade(c, t), "t {t}");
        }
    }
}
