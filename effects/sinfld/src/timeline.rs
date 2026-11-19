//! 3DSINFLD as a pure function of time (spec §3, §4.6): the picture shown
//! (whole in classic, the continuous κ in smooth), `startrise`, and smooth's
//! camera interpolated between the replay's shots.

use std::f64::consts::TAU;

use srr_core::{Framing, Style};

use crate::replay::{LAST_SHOWN, SHOTS, Shot, replay, shown};
use crate::tables::Waves;
use crate::world::{Camera, STEP_BYTES, averaged, from_pq, shift, slopes};

/// The part's length in ticks (28.75 s); its last frame (black) holds after.
pub const DURATION_TICKS: f64 = 2015.0;

/// The last instant [`Timeline::at`] evaluates: later times hold it.
const LAST_INSTANT: f64 = DURATION_TICKS - 0.001;
/// `startrise` before the first picture: the terrain below the bottom.
const SR_BEFORE: f64 = 160.0;
/// `rot` is eighths of a 1,024th of a turn (`r = rot >> 3`).
const ROT_TURN: f64 = 8192.0;

/// Smooth's continuous picture index κ(t): picture k is reached at
/// `tick(k + 1)`, linear between, clamped to 1,004; none before tick 2.
pub fn kappa(ticks: f64) -> Option<f64> {
    let k = if ticks < 2.0 {
        return None;
    } else if ticks < 4.0 {
        (ticks - 2.0) / 2.0
    } else if ticks < 8.0 {
        1.0 + (ticks - 4.0) / 4.0
    } else {
        (ticks - 4.0) / 2.0
    };
    Some(k.min(LAST_SHOWN as f64))
}

/// What the screen shows at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SinfldState {
    /// The picture: whole in classic, κ in smooth; `None` before tick 2
    /// (the cleared page).
    pub picture: Option<f64>,
    /// `startrise`: the shot's in classic, interpolated in smooth.
    pub sr: f64,
}

/// The replay, the tables, smooth's averaged heights and their slopes under
/// its light.
pub struct Timeline {
    shots: Vec<Shot>,
    waves: Waves,
    heights: [Vec<f32>; 2],
    slopes: [Vec<f32>; 2],
}

impl Default for Timeline {
    fn default() -> Timeline {
        Timeline::new()
    }
}

impl Timeline {
    /// Runs the replay (spec §4.1) once and averages the tables.
    pub fn new() -> Timeline {
        let waves = Waves::load();
        let heights = averaged(&waves);
        let slopes = slopes(&heights);
        Timeline {
            shots: replay(),
            waves,
            heights,
            slopes,
        }
    }

    /// The state at `ticks` (effect ticks, 70.086 a second). From 2,015 on
    /// this is the state at 2,014.999.
    pub fn at(&self, ticks: f64, style: Style) -> SinfldState {
        let t = ticks.min(LAST_INSTANT);
        match style {
            Style::Classic => match shown(t.floor() as i64) {
                Some(k) => SinfldState {
                    picture: Some(k as f64),
                    sr: f64::from(self.shots[k].sr),
                },
                None => SinfldState {
                    picture: None,
                    sr: SR_BEFORE,
                },
            },
            Style::Smooth => match kappa(t) {
                Some(kappa) => SinfldState {
                    picture: Some(kappa),
                    sr: self.lerp(kappa, |s| f64::from(s.sr)),
                },
                None => SinfldState {
                    picture: None,
                    sr: SR_BEFORE,
                },
            },
        }
    }

    /// `value` of shots ⌊κ⌋ and ⌊κ⌋ + 1, linear between.
    fn lerp(&self, kappa: f64, value: impl Fn(&Shot) -> f64) -> f64 {
        let kappa = kappa.clamp(0.0, (SHOTS - 1) as f64);
        let k = kappa.floor() as usize;
        let f = kappa - k as f64;
        let a = value(&self.shots[k]);
        if f == 0.0 {
            return a;
        }
        let b = value(&self.shots[(k + 1).min(SHOTS - 1)]);
        a + f * (b - a)
    }

    /// Smooth's camera for `state` in `frame`: `rot` (ψ = 2π·rot/8192) and
    /// the cursors interpolated between shots, the eye one step ahead of the
    /// cursor, and the shift anchored to the output's bottom edge.
    pub fn camera(&self, state: &SinfldState, frame: &Framing) -> Camera {
        let kappa = state.picture.unwrap_or(0.0);
        let rot = self.lerp(kappa, |s| f64::from(s.rot));
        let xw = self.lerp(kappa, |s| f64::from(s.xw));
        let yw = self.lerp(kappa, |s| f64::from(s.yw));
        let cursor = from_pq([xw, yw]);
        let mut cam = Camera {
            eye: cursor,
            psi: TAU * rot / ROT_TURN,
            shift: shift(state.sr, frame),
        };
        let fw = cam.forward();
        cam.eye = [
            cursor[0] + STEP_BYTES * fw[0],
            cursor[1] + STEP_BYTES * fw[1],
        ];
        cam
    }

    pub fn shots(&self) -> &[Shot] {
        &self.shots
    }

    pub fn waves(&self) -> &Waves {
        &self.waves
    }

    pub fn heights(&self) -> &[Vec<f32>; 2] {
        &self.heights
    }

    /// [`slopes`] of the heights: the light's slope per word, a word.
    pub fn slopes(&self) -> &[Vec<f32>; 2] {
        &self.slopes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{STEP_BYTES, from_pq, to_pq};
    use srr_core::{Framing, Style};

    #[test]
    fn kappa_follows_the_flip() {
        assert_eq!(kappa(1.9), None);
        for (t, k) in [
            (2.0, 0.0),
            (3.0, 0.5),
            (4.0, 1.0),
            (6.0, 1.5),
            (8.0, 2.0),
            (100.0, 48.0),
            (2012.0, 1004.0),
        ] {
            assert_eq!(kappa(t), Some(k), "t {t}");
        }
        assert_eq!(kappa(2014.5), Some(1004.0));
    }

    #[test]
    fn the_timeline_follows_the_ports_ticks() {
        let t = Timeline::new();
        let c = t.at(48.7, Style::Classic);
        assert_eq!((c.picture, c.sr), (Some(22.0), 115.0));
        assert_eq!(t.at(1.5, Style::Classic).picture, None);
        assert_eq!(t.at(1.5, Style::Smooth).picture, None);
        let s = t.at(1838.0, Style::Smooth);
        assert_eq!((s.picture, s.sr), (Some(917.0), 2.0));
        assert_eq!(t.at(1839.0, Style::Smooth).sr, 3.0);
        for style in [Style::Classic, Style::Smooth] {
            assert_eq!(t.at(5000.0, style), t.at(2014.999, style), "{style:?}");
        }
        assert_eq!(DURATION_TICKS, 2015.0);
        assert_eq!(t.shots().len(), 1006);
        assert_eq!(t.waves().w1.len(), 32_768);
        assert_eq!(t.heights()[1].len(), 32_768);
        assert_eq!(t.slopes()[1].len(), 32_768);
    }

    #[test]
    fn the_camera_follows_the_replay() {
        let t = Timeline::new();
        let frame = Framing {
            width: 320,
            height: 240,
        };
        let at = |k: f64| {
            let state = SinfldState {
                picture: Some(k),
                sr: 0.0,
            };
            t.camera(&state, &frame)
        };
        let cam = at(500.0);
        let fw = cam.forward();
        let cursor = to_pq([
            cam.eye[0] - STEP_BYTES * fw[0],
            cam.eye[1] - STEP_BYTES * fw[1],
        ]);
        assert!(
            (cursor[0] - 147_020.0).abs() < 1e-6 && (cursor[1] + 10_108.0).abs() < 1e-6,
            "{cursor:?}"
        );
        assert!((cam.psi - std::f64::consts::TAU * 18.0 / 8192.0).abs() < 1e-12);
        assert_eq!(cam.shift, 0.0);
        let (a, b, mid) = (at(500.0), at(501.0), at(500.5));
        for i in 0..2 {
            let want = 0.5 * (a.eye[i] + b.eye[i]);
            assert!((mid.eye[i] - want).abs() < 1e-2, "{:?} {want}", mid.eye);
        }
        // The cursor is the world point whose (P, Q) is (xw, yw).
        let w = from_pq([147_020.0, -10_108.0]);
        assert!((w[0] - 147_020.0).abs() < 1e-9);
    }

    #[test]
    fn the_shift_is_anchored_to_the_bottom_edge() {
        let t = Timeline::new();
        let state = SinfldState {
            picture: Some(10.0),
            sr: 130.0,
        };
        for ((width, height), want) in [
            ((320, 240), 130.0),
            ((320, 180), 130.0),
            ((180, 320), 267.04),
        ] {
            let cam = t.camera(&state, &Framing { width, height });
            assert!(
                (cam.shift - want).abs() < 0.01,
                "{width}x{height}: {}",
                cam.shift
            );
        }
    }
}
