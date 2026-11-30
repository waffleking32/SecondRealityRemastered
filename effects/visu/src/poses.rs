//! Float poses between the replay's whole states, and the pose source the
//! pipeline, the reference and the mesh read them from (U2E spec §4.3, U2A
//! spec §4.8).
//!
//! [`Stream`] is the stream's own set; a part with its own instance set
//! (U2E's extended scene, U2A's lead-ins) implements [`PoseSource`].

use crate::replay::{Mat, Replay};
use crate::rotation::{UNIT, gram_schmidt, mat3};

/// An instance's `r0` in float: `m` with 1.0 = 16384, `t` the position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub m: [f64; 9],
    pub t: [f64; 3],
}

impl Pose {
    pub fn from_mat(m: &Mat) -> Pose {
        Pose {
            m: mat3(m),
            t: [m.x as f64, m.y as f64, m.z as f64],
        }
    }

    /// The entrywise lerp from `a` (u = 0) to `b` (u = 1).
    pub fn lerp(a: &Pose, b: &Pose, u: f64) -> Pose {
        Pose {
            m: std::array::from_fn(|i| a.m[i] + (b.m[i] - a.m[i]) * u),
            t: std::array::from_fn(|i| a.t[i] + (b.t[i] - a.t[i]) * u),
        }
    }

    /// `M·v`: a direction from object space to world space.
    pub fn rotate(&self, v: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| (0..3).map(|j| self.m[i * 3 + j] * v[j]).sum())
    }

    /// `M·v + t`: a point from object space to world space.
    pub fn apply(&self, v: [f64; 3]) -> [f64; 3] {
        let r = self.rotate(v);
        std::array::from_fn(|i| r[i] + self.t[i])
    }

    /// The nearest integer pose.
    pub fn round(&self) -> Mat {
        let [x, y, z] = self.t.map(|v| v.round() as i32);
        Mat {
            m: self.m.map(|v| (v * UNIT).round() as i32),
            x,
            y,
            z,
        }
    }
}

/// The camera at a state: `r` rotates world into camera space (orthonormal
/// rows) and `p` is its world position.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraPose {
    pub r: [f64; 9],
    pub p: [f64; 3],
}

impl CameraPose {
    /// `R·(w − p)`: a world-space point in camera space.
    pub fn view(&self, w: [f64; 3]) -> [f64; 3] {
        let d: [f64; 3] = std::array::from_fn(|j| w[j] - self.p[j]);
        std::array::from_fn(|i| (0..3).map(|j| self.r[i * 3 + j] * d[j]).sum())
    }
}

/// The camera of `replay` at `s` (U2E spec §4.3): the world position lerped,
/// the rotation lerped entrywise and re-orthonormalised by Gram–Schmidt over
/// its rows.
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

/// The camera's world position `p = -Rᵀ·t`, with R = `cam.m` / 16384.
fn position(cam: &Mat) -> [f64; 3] {
    let r = mat3(cam);
    let t = [cam.x as f64, cam.y as f64, cam.z as f64];
    std::array::from_fn(|j| -(0..3).map(|i| r[i * 3 + j] * t[i]).sum::<f64>())
}

/// Where a part's instances and camera are: in float at a continuous state
/// `s` (the mesh) and in integers at a whole state `n` (the integer pipeline
/// and the reference).
pub trait PoseSource {
    /// The camera at `s`.
    fn camera(&self, s: f64) -> CameraPose;
    /// The integer camera at whole state `n`.
    fn camera_int(&self, n: u32) -> Mat;
    /// The float pose of `instance` at `s`, or `None` where it is absent.
    fn pose(&self, instance: usize, s: f64) -> Option<Pose>;
    /// The integer `r0` of `instance` at whole state `n`, or `None` where it
    /// is absent.
    fn pose_int(&self, instance: usize, n: u32) -> Option<Mat>;
}

/// The stream's own set: the instances its on flags have on, at the replay's
/// poses.
#[derive(Clone, Copy, Debug)]
pub struct Stream<'a>(pub &'a Replay);

impl Stream<'_> {
    /// The stream has `instance` on at state `n`.
    pub fn on(&self, instance: usize, n: u32) -> bool {
        self.0.on[n as usize][instance]
    }
}

impl PoseSource for Stream<'_> {
    fn camera(&self, s: f64) -> CameraPose {
        camera_at(self.0, s)
    }

    fn camera_int(&self, n: u32) -> Mat {
        self.0.cam[n as usize]
    }

    /// `None` unless on at ⌊s⌋; lerped toward ⌊s⌋ + 1 only when that state
    /// has it on too (U2E spec §4.3).
    fn pose(&self, instance: usize, s: f64) -> Option<Pose> {
        let last = self.0.last_state();
        let s = s.clamp(0.0, f64::from(last));
        let n = s.floor();
        let (n, frac) = (n as u32, s - n);
        if !self.on(instance, n) {
            return None;
        }
        let at = |n: u32| Pose::from_mat(&self.0.r0[n as usize][instance]);
        let here = at(n);
        if frac > 0.0 && n < last && self.on(instance, n + 1) {
            Some(Pose::lerp(&here, &at(n + 1), frac))
        } else {
            Some(here)
        }
    }

    fn pose_int(&self, instance: usize, n: u32) -> Option<Mat> {
        self.on(instance, n)
            .then(|| self.0.r0[n as usize][instance])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A translation-only pose at `x`.
    fn at(x: i32) -> Mat {
        Mat {
            m: [16_384, 0, 0, 0, 16_384, 0, 0, 0, 16_384],
            x,
            y: 0,
            z: 0,
        }
    }

    #[test]
    fn stream_poses_skip_instances_that_are_off() {
        // States 0–3; instance 0 is the camera, 1 is on at 1–3, 2 is on at 1
        // and 3 and off at 2. A stale r0 stays where an instance is off.
        let replay = Replay {
            cam: vec![Mat::default(); 4],
            r0: (0..4)
                .map(|s| vec![Mat::default(), at(100 * s), at(1_000 + 100 * s)])
                .collect(),
            on: vec![
                vec![false, false, false],
                vec![false, true, true],
                vec![false, true, false],
                vec![false, true, true],
            ],
            fov: vec![0x22; 4],
        };
        let stream = Stream(&replay);

        // On at both neighbours: lerped.
        let mid = stream.pose(1, 1.5).unwrap();
        assert_eq!(mid.t, [150.0, 0.0, 0.0]);
        assert_eq!(stream.pose_int(1, 2), Some(at(200)));
        // Off at state 0: absent there, and state 1 is not blended back.
        assert_eq!(stream.pose(1, 0.5), None);
        assert_eq!(stream.pose(1, 1.0), Some(Pose::from_mat(&at(100))));

        // Instance 2 is absent at 2 and never blends toward it.
        assert_eq!(stream.pose(2, 2.0), None);
        assert_eq!(stream.pose(2, 2.5), None);
        assert_eq!(stream.pose_int(2, 2), None);
        assert_eq!(stream.pose(2, 1.5), Some(Pose::from_mat(&at(1_100))));
        assert_eq!(stream.pose(2, 3.0), Some(Pose::from_mat(&at(1_300))));
        assert_eq!(stream.pose_int(2, 3), Some(at(1_300)));
        // The camera, instance 0, is never on.
        assert_eq!(stream.pose(0, 1.0), None);
    }
}
