//! U2E's timeline: a tick of the part to its phase, the intro's colours, the
//! stream state, the interpolated camera and the fade (spec §3, §4.2, §4.3,
//! §4.7). Ticks are counted from the part's start, the port's `--part u2e`
//! boot index minus 418; the cues are the port's (`parts/u2e.rs`).

use srr_core::Style;

use crate::coplanar::Layers;
use crate::extended::Extended;
use crate::replay::Replay;
use crate::rotation::{gram_schmidt, mat3};
use crate::scene::Scene;

/// MUSIC0 19:0 is first published: the gate opens (`U2E.C:357-366`).
pub const GATE: i64 = 280;
/// The first city frame, stream state 1. State s shows at `GATE + 2s`.
pub const FIRST_CITY: i64 = 282;
/// The last drawable state.
pub const LAST_STATE: u32 = 1801;
/// State 1801 shows; the fade's step n shows at `FADE_START + n`.
pub const FADE_START: i64 = 3882;
/// The part's length: 3,899 ticks (55.63 s). After it the white frame holds.
pub const DURATION_TICKS: f64 = 3899.0;

/// The fade's last step: all white.
const FADE_STEPS: f64 = 16.0;

/// Where the part is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The column and the band (ticks 0–281).
    Intro,
    /// The city flight (ticks 282–3881).
    City,
    /// State 1801 fading to white (ticks 3882–3898).
    Fade,
}

/// The camera at a state: `r` rotates world into camera space (orthonormal
/// rows) and `p` is its world position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub r: [f64; 9],
    pub p: [f64; 3],
}

/// Everything the effect draws at one tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct U2eState {
    pub phase: Phase,
    /// The intro's (column, sides) colours, 6-bit display units (spec §4.2).
    pub intro: (f32, f32),
    /// The stream state, in [1, 1801].
    pub s: f64,
    /// ⌊s⌋.
    pub whole: u32,
    /// The camera at `s`.
    pub camera: CameraPose,
    /// The fade step n, in [0, 16] (spec §4.7).
    pub fade: f32,
    pub style: Style,
}

/// The scene, its replay, its extended set and smooth's coplanar layers,
/// built once.
pub struct Timeline {
    scene: Scene,
    extended: Extended,
    layers: Layers,
}

impl Default for Timeline {
    fn default() -> Self {
        Timeline::new()
    }
}

impl Timeline {
    /// Load the embedded scene and run the replay once.
    pub fn new() -> Timeline {
        let scene = Scene::load().expect("the embedded U2E scene loads");
        let replay = Replay::new(&scene);
        assert_eq!(replay.last_state(), LAST_STATE);
        let extended = Extended::new(&replay);
        let layers = Layers::new(&scene);
        Timeline {
            scene,
            extended,
            layers,
        }
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn extended(&self) -> &Extended {
        &self.extended
    }

    /// Smooth's coplanar layers (spec §4.6).
    pub fn layers(&self) -> &Layers {
        &self.layers
    }

    pub fn replay(&self) -> &Replay {
        self.extended.replay()
    }

    /// The state at `ticks` in `style`. From 3899 on it is the state at 3898.
    pub fn at(&self, ticks: f64, style: Style) -> U2eState {
        let t = if ticks >= DURATION_TICKS {
            DURATION_TICKS - 1.0
        } else {
            ticks.max(0.0)
        };
        // Classic evaluates the intro and the fade at whole ticks.
        let stepped = match style {
            Style::Classic => t.floor(),
            Style::Smooth => t,
        };

        let phase = if t < FIRST_CITY as f64 {
            Phase::Intro
        } else if t < FADE_START as f64 {
            Phase::City
        } else {
            Phase::Fade
        };

        let s = ((t - GATE as f64) / 2.0).clamp(1.0, f64::from(LAST_STATE));
        let fade = (stepped - FADE_START as f64).clamp(0.0, FADE_STEPS) as f32;

        U2eState {
            phase,
            intro: intro(stepped, style),
            s,
            whole: s.floor() as u32,
            camera: self.camera(s),
            fade,
            style,
        }
    }

    /// The camera at `s` ([`camera_at`]).
    pub fn camera(&self, s: f64) -> CameraPose {
        camera_at(self.replay(), s)
    }
}

/// The camera of `replay` at `s` (spec §4.3): the world position lerped, the
/// rotation lerped entrywise and re-orthonormalised by Gram–Schmidt over its
/// rows.
pub fn camera_at(replay: &Replay, s: f64) -> CameraPose {
    let s = s.clamp(0.0, f64::from(replay.last_state()));
    let n = s.floor() as usize;
    let u = s - n as f64;
    let next = (n + 1).min(replay.cam.len() - 1);
    let (ra, rb) = (mat3(&replay.cam[n]), mat3(&replay.cam[next]));
    let (pa, pb) = (position(&replay.cam[n]), position(&replay.cam[next]));
    CameraPose {
        r: gram_schmidt(std::array::from_fn(|i| ra[i] + (rb[i] - ra[i]) * u)),
        p: std::array::from_fn(|i| pa[i] + (pb[i] - pa[i]) * u),
    }
}

/// Classic's DAC at fade step `n` (spec §4.7, `U2E.C:541-555`): step 0 is the
/// main palette ([`crate::scene::palette`]); from step 1 every component is
/// `min(63, c + 4n)` and the write from entry 255 rotates it, so entry
/// `j < 255` shows the faded `main[j + 1]` and entry 255 the faded `main[0]`.
/// Steps past 16 are 16's.
pub fn fade_dac(n: u32) -> [[u8; 3]; 256] {
    let main = crate::scene::palette();
    if n == 0 {
        return main;
    }
    let add = 4 * n.min(FADE_STEPS as u32);
    let faded = |entry: [u8; 3]| entry.map(|c| (u32::from(c) + add).min(63) as u8);
    std::array::from_fn(|j| faded(main[(j + 1) % 256]))
}

/// The camera's world position `p = -Rᵀ·t`, with R = `cam.m` / 16384.
fn position(cam: &crate::replay::Mat) -> [f64; 3] {
    let r = mat3(cam);
    let t = [cam.x as f64, cam.y as f64, cam.z as f64];
    std::array::from_fn(|j| -(0..3).map(|i| r[i * 3 + j] * t[i]).sum::<f64>())
}

/// The intro's (column, sides) at `t` (spec §4.2): classic's column appears
/// at 49 and smooth's fades in as `min(63, 2t)`; the sides brighten as
/// `min(63, 2(t − 67))` from 68.
fn intro(t: f64, style: Style) -> (f32, f32) {
    let column = match style {
        Style::Classic if t < 49.0 => 0.0,
        Style::Classic => 63.0,
        Style::Smooth => (2.0 * t).min(63.0),
    };
    let sides = (2.0 * (t - 67.0)).clamp(0.0, 63.0);
    (column as f32, sides as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tl() -> Timeline {
        Timeline::new()
    }

    #[test]
    fn the_timeline_follows_the_ports_ticks() {
        let tl = &tl();
        let c = |t| tl.at(t, Style::Classic);
        let sm = |t| tl.at(t, Style::Smooth);

        assert_eq!(c(48.0).phase, Phase::Intro);
        assert_eq!(c(48.0).intro.0, 0.0);
        assert_eq!(c(49.0).phase, Phase::Intro);
        assert_eq!(c(49.0).intro.0, 63.0);
        assert_eq!(c(48.9).intro.0, 0.0);
        assert_eq!(c(67.0).intro.1, 0.0);
        assert_eq!(c(72.0).intro.1, 10.0);
        assert_eq!(c(72.7).intro.1, 10.0);
        assert_eq!(c(98.0).intro.1, 62.0);
        assert_eq!(c(99.0).intro.1, 63.0);
        assert_eq!(sm(99.0).intro.1, 63.0);
        assert_eq!(c(200.0).intro, (63.0, 63.0));

        assert_eq!(sm(0.0).intro.0, 0.0);
        assert_eq!(sm(20.0).intro.0, 40.0);
        assert_eq!(sm(48.0).intro.0, 63.0);
        assert_eq!(sm(85.5).intro.1, 37.0);
        assert_eq!(sm(67.5).intro.1, 1.0);
        assert_eq!(sm(60.0).intro.1, 0.0);

        assert_eq!(c(281.9).phase, Phase::Intro);
        let first = c(282.0);
        assert_eq!(first.phase, Phase::City);
        assert_eq!(first.s, 1.0);
        assert_eq!(first.whole, 1);
        assert_eq!(c(2_300.0).s, 1_010.0);
        assert_eq!(c(3_881.9).phase, Phase::City);

        let fade = c(3_882.0);
        assert_eq!(fade.phase, Phase::Fade);
        assert_eq!(fade.fade, 0.0);
        assert_eq!(fade.s, 1_801.0);
        assert_eq!(fade.whole, 1_801);
        assert_eq!(c(3_890.0).fade, 8.0);
        assert_eq!(sm(3_890.0).fade, 8.0);
        assert_eq!(c(3_890.5).fade, 8.0);
        assert_eq!(sm(3_890.5).fade, 8.5);
        assert_eq!(c(3_898.0).fade, 16.0);

        for style in [Style::Classic, Style::Smooth] {
            assert_eq!(tl.at(5_000.0, style), tl.at(3_898.999, style));
            assert_eq!(tl.at(3_899.0, style), tl.at(3_898.0, style));
            assert_eq!(tl.at(5_000.0, style).style, style);
        }
    }

    #[test]
    fn the_fade_rotates_the_dac_by_one_entry() {
        let main = crate::scene::palette();
        assert_eq!(fade_dac(0), main);
        let one = fade_dac(1);
        for j in 0..255 {
            assert_eq!(one[j], main[j + 1].map(|c| (c + 4).min(63)), "entry {j}");
        }
        assert_eq!(one[255], main[0].map(|c| (c + 4).min(63)));
        // The void (255) fades from main[0], black.
        assert_eq!(main[0], [0, 0, 0]);
        assert_eq!(fade_dac(8)[255], [32, 32, 32]);
        assert!(fade_dac(16).iter().all(|entry| *entry == [63, 63, 63]));
        assert_eq!(fade_dac(40), fade_dac(16));
    }

    #[test]
    fn classic_takes_whole_states() {
        let st = tl().at(1_401.0, Style::Classic);
        assert_eq!(st.whole, 560);
        assert_eq!(st.s, 560.5);
        assert_eq!(st.phase, Phase::City);
    }

    #[test]
    fn the_camera_is_the_replays_at_whole_states_and_glides_between() {
        let tl = &tl();
        let replay = tl.extended().replay();
        let at = |s: f64| tl.at(280.0 + 2.0 * s, Style::Smooth).camera;
        for n in [1usize, 500, 1_515, 1_801] {
            let cam = &replay.cam[n];
            let r = crate::rotation::mat3(cam);
            let t = [cam.x as f64, cam.y as f64, cam.z as f64];
            let pose = at(n as f64);
            for j in 0..3 {
                let p = -(0..3).map(|i| r[i * 3 + j] * t[i]).sum::<f64>();
                assert!((pose.p[j] - p).abs() < 1e-6, "state {n}");
            }
            for (a, b) in pose.r.iter().zip(r) {
                assert!((a - b).abs() < 1e-3, "state {n}");
            }
        }
        let (a, b, mid) = (at(700.0), at(701.0), at(700.5));
        for j in 0..3 {
            assert!((mid.p[j] - 0.5 * (a.p[j] + b.p[j])).abs() < 1e-6);
        }
        // Orthonormal rows.
        for i in 0..3 {
            for k in 0..3 {
                let d: f64 = (0..3).map(|j| mid.r[i * 3 + j] * mid.r[k * 3 + j]).sum();
                assert!((d - if i == k { 1.0 } else { 0.0 }).abs() < 1e-12);
            }
        }
    }

    #[test]
    fn at_does_not_depend_on_earlier_calls() {
        let tl = &tl();
        let cold = tl.at(3_000.0, Style::Smooth);
        for t in [0.0, 1_000.0, 2_000.0] {
            tl.at(t, Style::Smooth);
        }
        assert_eq!(tl.at(3_000.0, Style::Smooth), cold);
    }
}
