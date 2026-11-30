//! U2A's timeline: a tick of the part to its phase, its continuous stream
//! state and smooth's end overlay (spec §3, §4.4, §4.6). Ticks are counted
//! from the part's start in block 1, the port's boot index minus 5956; the
//! ticks are the port's (`parts/u2a.rs`, `parts/visu/mod.rs` `Ring`).

use srr_core::Style;
use visu::replay::Replay;
use visu::scene::Scene;

use crate::poses::U2aPoses;

/// Stream state s sits at tick `STATE_ZERO + s`: the line through the middle
/// of the original's held pages (spec §3.1).
pub const STATE_ZERO: f64 = 1048.0;
/// The stream's END is parsed: the teardown clears to the landscape.
pub const TEARDOWN: i64 = 1551;
/// Smooth's end overlay starts, fading the last ships out rather than
/// cutting them at the teardown: f = (t − 1535)/16.
pub const FADE_OUT: f64 = 1535.0;
/// The part's length: 1,552 ticks (22.14 s). After it the landscape holds.
pub const DURATION_TICKS: f64 = 1552.0;

/// The end overlay's length in ticks, `TEARDOWN − FADE_OUT`.
const FADE_TICKS: f64 = TEARDOWN as f64 - FADE_OUT;

/// Where the part is (spec §4.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The still landscape (ticks 0–1047).
    Hold,
    /// The landscape and the instances present at s (ticks 1048–1550).
    Flight,
    /// The bare landscape (tick 1551 on).
    Done,
}

/// Everything the effect draws at one tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct U2aState {
    pub phase: Phase,
    /// The continuous stream state, `t − 1048` in Flight (0 in Hold, 503 in
    /// Done).
    pub s: f64,
    /// ⌊s⌋, classic's decision state.
    pub whole: u32,
    /// Smooth's end overlay alpha, in [0, 1]; always 0 in classic.
    pub overlay: f32,
    pub style: Style,
    /// The landscape clock smooth's stars twinkle on, in ticks
    /// (`landscape::stars::U2A_CLOCK` + t, t clamped as the state is).
    pub clock: f64,
}

/// The scene and its poses (the replay, run once, and the lead-ins).
pub struct Timeline {
    scene: Scene,
    poses: U2aPoses,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline::new()
    }
}

impl Timeline {
    /// Load the embedded scene and run the replay once.
    pub fn new() -> Timeline {
        let scene = crate::scene::load().expect("the embedded U2A scene loads");
        let replay = Replay::new(&scene);
        let poses = U2aPoses::new(&scene, replay);
        Timeline { scene, poses }
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn replay(&self) -> &Replay {
        self.poses.replay()
    }

    pub fn poses(&self) -> &U2aPoses {
        &self.poses
    }

    /// The state at `ticks` in `style`; a pure function of its arguments.
    /// From 1551 on it is the state at 1551.
    pub fn at(&self, ticks: f64, style: Style) -> U2aState {
        let t = ticks.clamp(0.0, TEARDOWN as f64);
        let phase = if t < STATE_ZERO {
            Phase::Hold
        } else if t < TEARDOWN as f64 {
            Phase::Flight
        } else {
            Phase::Done
        };
        let s = (t - STATE_ZERO).max(0.0);
        let overlay = match style {
            Style::Smooth => ((t - FADE_OUT) / FADE_TICKS).clamp(0.0, 1.0) as f32,
            Style::Classic => 0.0,
        };
        U2aState {
            phase,
            s,
            whole: s.floor() as u32,
            overlay,
            style,
            clock: landscape::stars::U2A_CLOCK + t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timeline_follows_the_ports_ticks() {
        let tl = Timeline::new();
        for style in [Style::Smooth, Style::Classic] {
            let at = |t: f64| tl.at(t, style);
            assert_eq!(at(0.0).phase, Phase::Hold);
            assert_eq!(at(1047.9).phase, Phase::Hold);
            assert_eq!(at(1048.0).phase, Phase::Flight);
            assert_eq!(at(1048.0).s, 0.0);
            assert_eq!(at(1343.0).s, 295.0);
            assert_eq!(at(1550.5).s, 502.5);
            assert_eq!(at(1550.9).phase, Phase::Flight);
            assert_eq!(at(1343.7).whole, 295);
            assert_eq!(at(1551.0).phase, Phase::Done);
            assert_eq!(at(5000.0), at(1551.0));
            assert_eq!(at(-3.0), at(0.0));
        }
        let smooth = |t: f64| tl.at(t, Style::Smooth).overlay;
        assert_eq!(
            [smooth(1535.0), smooth(1543.0), smooth(1551.0)],
            [0.0, 0.5, 1.0]
        );
        assert_eq!(smooth(1000.0), 0.0);
        for t in [0.0, 1048.0, 1535.0, 1543.0, 1550.9, 1551.0, 5000.0] {
            assert_eq!(tl.at(t, Style::Classic).overlay, 0.0, "classic at {t}");
        }
        assert_eq!(DURATION_TICKS, TEARDOWN as f64 + 1.0);
    }
}
