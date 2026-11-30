//! MINVBALL as a pure function of time (spec §3): the main-loop frame shown
//! at a tick and the palette effect.

use srr_core::Style;

use crate::palette::{Fx, fx_at};
use crate::replay::{LAST_FRAME, Replay};

/// The main loop's first tick: frame 1, after `MAIN.C:171-183`'s 130-tick fade-in.
pub const MAIN_FIRST_TICK: i64 = 130;
/// Main-loop frame F is drawn at tick `FRAME_ORIGIN + F`.
pub const FRAME_ORIGIN: i64 = 129;
/// The part's length in ticks (36.81 s); its last frame (black) holds after.
pub const DURATION_TICKS: f64 = 2580.0;

/// The last instant [`Timeline::at`] evaluates: later times hold it.
const LAST_INSTANT: f64 = DURATION_TICKS - 0.001;

/// What the screen shows at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinvballState {
    /// The main-loop frame: `None` before tick 130 (the bare floor); whole in
    /// classic, continuous in smooth; at most 2,450.
    pub frame: Option<f64>,
    /// The palette effect.
    pub fx: Fx,
    /// The style the state was evaluated for.
    pub style: Style,
}

/// The replay and the times it is shown at.
pub struct Timeline {
    replay: Replay,
}

impl Default for Timeline {
    fn default() -> Timeline {
        Timeline::new()
    }
}

impl Timeline {
    /// Runs the replay (spec §4.1) once.
    pub fn new() -> Timeline {
        Timeline {
            replay: Replay::new(),
        }
    }

    /// The state at `ticks` (effect ticks, 70.086 a second). From 2,580 on
    /// this is the state at 2,579.999.
    pub fn at(&self, ticks: f64, style: Style) -> MinvballState {
        let t = ticks.min(LAST_INSTANT);
        let t = match style {
            Style::Classic => t.floor(),
            Style::Smooth => t,
        };
        let last = LAST_FRAME as f64;
        let frame =
            (t >= MAIN_FIRST_TICK as f64).then(|| (t - FRAME_ORIGIN as f64).clamp(1.0, last));
        MinvballState {
            frame,
            fx: fx_at(t, style),
            style,
        }
    }

    pub fn replay(&self) -> &Replay {
        &self.replay
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timeline_follows_the_ports_ticks() {
        let t = Timeline::new();
        for style in Style::ALL {
            assert_eq!(t.at(129.0, style).frame, None, "{style:?}");
            assert_eq!(t.at(130.0, style).frame, Some(1.0), "{style:?}");
            assert_eq!(t.at(2579.0, style).frame, Some(2450.0), "{style:?}");
            assert_eq!(t.at(3000.0, style).frame, Some(2450.0), "{style:?}");
            assert_eq!(t.at(2510.0, style).fx, Fx::Ramp(20.0), "{style:?}");
            assert_eq!(t.at(5000.0, style), t.at(2579.999, style), "{style:?}");
        }
        assert_eq!(t.at(532.7, Style::Classic).frame, Some(403.0));
        let f = t.at(532.7, Style::Smooth).frame.unwrap();
        assert!((f - 403.7).abs() < 1e-9, "{f}");
        assert_eq!(t.at(0.0, Style::Classic).fx, Fx::FadeIn(64.0));
        assert_eq!(t.at(1000.0, Style::Smooth).fx, Fx::Normal);
    }
}
