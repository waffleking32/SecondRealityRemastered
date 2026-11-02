//! U2A's pose source (spec §4.3): the stream's poses, a camera fixed at its
//! state-1 pose, and the lead-ins of ruling UA4, which extrapolate an
//! instance's first two on-states back to where it is wholly behind the
//! camera.
//!
//! The stream's poses are `visu::poses::Stream`'s, from the replay adapted
//! from the port's `bins/secondreality/src/parts/visu/mod.rs`
//! (`Scene::step_frame`); the lead-ins are the remaster's own.

use std::borrow::Cow;

use sr_assets::visu::ObjectData;
use visu::poses::{CameraPose, Pose, PoseSource, Stream, camera_at};
use visu::replay::{Mat, Replay};
use visu::scene::Scene;

/// The near plane: a camera-space Z at or past it is in front of the camera
/// (`vid_window`'s `512`, the original's `clipnear`).
pub const NEAR: f64 = 512.0;

/// The state whose camera every state shows: frame 0 sets it and no later
/// frame moves it (spec §3.1).
const CAMERA_STATE: u32 = 1;

/// One instance's lead-in: from state `b` up to its first on-state `a`, the
/// pose `at_a + (a − s)·step`.
#[derive(Clone, Copy, Debug)]
struct LeadIn {
    b: u32,
    a: u32,
    at_a: Pose,
    /// `r0(a) − r0(a + 1)`, in float.
    step: Pose,
}

impl LeadIn {
    fn pose(&self, s: f64) -> Pose {
        let k = f64::from(self.a) - s;
        Pose {
            m: std::array::from_fn(|i| self.at_a.m[i] + k * self.step.m[i]),
            t: std::array::from_fn(|i| self.at_a.t[i] + k * self.step.t[i]),
        }
    }
}

/// The stream's set plus the lead-ins, seen from the state-1 camera. It
/// borrows or owns its replay.
#[derive(Clone, Debug)]
pub struct U2aPoses<'a> {
    replay: Cow<'a, Replay>,
    camera: CameraPose,
    camera_int: Mat,
    /// Indexed by instance; `None` where there is no lead-in.
    lead_ins: Vec<Option<LeadIn>>,
}

impl<'a> U2aPoses<'a> {
    /// The poses of `replay`, a replay of `scene`, borrowed or owned, with
    /// each instance's lead-in measured on `scene`'s geometry.
    pub fn new(scene: &Scene, replay: Cow<'a, Replay>) -> U2aPoses<'a> {
        let camera = camera_at(&replay, f64::from(CAMERA_STATE));
        let camera_int = replay.cam[CAMERA_STATE as usize];
        let lead_ins = (0..scene.instances.len())
            .map(|instance| lead_in(scene, &replay, &camera, instance))
            .collect();
        U2aPoses {
            replay,
            camera,
            camera_int,
            lead_ins,
        }
    }

    /// The replay the poses come from.
    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    /// The stream's own set over the same replay.
    pub fn stream(&self) -> Stream<'_> {
        Stream(&self.replay)
    }

    /// `(b, a)`: `instance`'s lead-in runs from whole state `b` to its first
    /// on-state `a`. `None` when it has none (it is never on, or it is
    /// already wholly behind the camera at `a`).
    pub fn lead_in(&self, instance: usize) -> Option<(u32, u32)> {
        self.lead_ins
            .get(instance)
            .copied()
            .flatten()
            .map(|l| (l.b, l.a))
    }

    fn lead_in_at(&self, instance: usize, s: f64) -> Option<&LeadIn> {
        self.lead_ins
            .get(instance)?
            .as_ref()
            .filter(|l| s >= f64::from(l.b) && s < f64::from(l.a))
    }
}

impl PoseSource for U2aPoses<'_> {
    fn camera(&self, _s: f64) -> CameraPose {
        self.camera
    }

    fn camera_int(&self, _n: u32) -> Mat {
        self.camera_int
    }

    /// The lead-in on `[b, a)`, otherwise the stream's pose.
    fn pose(&self, instance: usize, s: f64) -> Option<Pose> {
        match self.lead_in_at(instance, s) {
            Some(l) => Some(l.pose(s)),
            None => self.stream().pose(instance, s),
        }
    }

    /// The lead-in rounded on `[b, a)`, otherwise the stream's `r0`.
    fn pose_int(&self, instance: usize, n: u32) -> Option<Mat> {
        match self.lead_in_at(instance, f64::from(n)) {
            Some(l) => Some(l.pose(f64::from(n)).round()),
            None => self.stream().pose_int(instance, n),
        }
    }
}

/// `instance`'s lead-in (spec §4.3): with `a` its first on-state, `b` is the
/// latest whole state `≤ a` at which no vertex is at Z ≥ [`NEAR`] (the lead-in
/// pose below `a`, the stream's at `a`), in the float pipeline. `None` when
/// `b = a`, or when the instance is never on, or is not on at `a + 1` to
/// extrapolate from.
fn lead_in(scene: &Scene, replay: &Replay, camera: &CameraPose, instance: usize) -> Option<LeadIn> {
    let object = scene.object(instance)?;
    let last = replay.last_state();
    let a = (0..=last).find(|&n| replay.on[n as usize][instance])?;
    if a == last || !replay.on[a as usize + 1][instance] {
        return None;
    }
    let at = |n: u32| Pose::from_mat(&replay.r0[n as usize][instance]);
    let (at_a, next) = (at(a), at(a + 1));
    let step = Pose {
        m: std::array::from_fn(|i| at_a.m[i] - next.m[i]),
        t: std::array::from_fn(|i| at_a.t[i] - next.t[i]),
    };
    let mut lead = LeadIn {
        b: a,
        a,
        at_a,
        step,
    };
    while lead.b > 0 && in_front(object, camera, &lead.pose(f64::from(lead.b))) {
        lead.b -= 1;
    }
    (lead.b < a).then_some(lead)
}

/// The camera-space Z of every vertex of `object` at `pose`, seen from
/// `camera`: `R·(M·v + t − p)`, as `visu::mesh` places it.
pub fn vertex_depths<'o>(
    object: &'o ObjectData,
    camera: &CameraPose,
    pose: &Pose,
) -> impl Iterator<Item = f64> + 'o {
    let r = camera.r;
    let row = [r[6], r[7], r[8]];
    let (m, t, p) = (pose.m, pose.t, camera.p);
    object.vertices.iter().map(move |v| {
        let v = [v.x, v.y, v.z].map(f64::from);
        (0..3)
            .map(|l| {
                let world = (0..3).map(|j| m[l * 3 + j] * v[j]).sum::<f64>() + t[l];
                row[l] * (world - p[l])
            })
            .sum()
    })
}

/// Some vertex of `object` at `pose` is at Z ≥ [`NEAR`].
fn in_front(object: &ObjectData, camera: &CameraPose, pose: &Pose) -> bool {
    vertex_depths(object, camera, pose).any(|z| z >= NEAR)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::load;

    /// The states at which the stream has `instance` on, as inclusive spans.
    fn spans(replay: &Replay, instance: usize) -> Vec<(u32, u32)> {
        let mut out: Vec<(u32, u32)> = Vec::new();
        for n in 0..=replay.last_state() {
            if !replay.on[n as usize][instance] {
                continue;
            }
            match out.last_mut() {
                Some(span) if span.1 + 1 == n => span.1 = n,
                _ => out.push((n, n)),
            }
        }
        out
    }

    #[test]
    fn the_stream_has_the_measured_spans() {
        let scene = load().unwrap();
        let replay = Replay::new(&scene);
        assert_eq!(spans(&replay, 2), [(17, 521)]);
        assert_eq!(spans(&replay, 1), [(260, 514)]);
        assert_eq!(spans(&replay, 4), [(260, 519)]);
        assert_eq!(spans(&replay, 5), [(271, 517), (521, 521)]);
        assert_eq!(spans(&replay, 3), []);
        assert_eq!(replay.cam[1], replay.cam[521]);
        assert!(replay.cam[1..].iter().all(|cam| *cam == replay.cam[1]));
        assert_eq!(
            replay.cam[1],
            Mat {
                m: [-16385, 0, 0, 0, 10, -16384, 0, -16384, -10],
                x: -221,
                y: -323,
                z: 7088,
            }
        );
    }

    #[test]
    fn the_lead_ins_start_behind_the_camera() {
        let scene = load().unwrap();
        let replay = Replay::new(&scene);
        let poses = U2aPoses::new(&scene, Cow::Borrowed(&replay));
        assert_eq!(poses.lead_in(2), Some((2, 17)));
        assert_eq!(poses.lead_in(1), Some((253, 260)));
        assert_eq!(poses.lead_in(4), None);
        assert_eq!(poses.lead_in(5), None);
        assert_eq!(poses.lead_in(3), None);
        assert_eq!(poses.lead_in(0), None);

        let camera = poses.camera(0.0);
        let max_depth = |instance: usize, n: u32| {
            let pose = poses.pose(instance, f64::from(n)).unwrap();
            vertex_depths(scene.object(instance).unwrap(), &camera, &pose)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        for instance in [1, 2] {
            let (b, _) = poses.lead_in(instance).unwrap();
            assert!(max_depth(instance, b) < NEAR, "instance {instance} at b");
            assert!(
                max_depth(instance, b + 1) >= NEAR,
                "instance {instance} at b + 1"
            );
        }

        // Continuous at a: the lead-in ends on the stream's pose.
        let r0 = Pose::from_mat(&replay.r0[17][2]);
        assert_eq!(poses.pose(2, 17.0), Some(r0));
        assert_eq!(poses.pose_int(2, 17), Some(replay.r0[17][2]));
        assert_eq!(poses.pose(2, 1.9), None);
        assert_eq!(poses.pose_int(2, 1), None);
        assert!(poses.pose(2, 2.0).is_some());
        assert_eq!(poses.pose(4, 259.0), None);
        assert_eq!(poses.pose_int(4, 259), None);

        // The extrapolation is the straight line through a and a + 1.
        let (a, b) = (
            Pose::from_mat(&replay.r0[260][1]),
            Pose::from_mat(&replay.r0[261][1]),
        );
        let lead = poses.pose(1, 255.5).unwrap();
        for i in 0..3 {
            let expected = a.t[i] + 4.5 * (a.t[i] - b.t[i]);
            assert!((lead.t[i] - expected).abs() < 1e-9);
        }
        assert_eq!(
            poses.pose_int(1, 255),
            Some(poses.pose(1, 255.0).unwrap().round())
        );

        // The camera is state 1's at every state.
        assert_eq!(poses.camera_int(0), replay.cam[1]);
        assert_eq!(poses.camera(0.0), camera_at(&replay, 1.0));
        assert_eq!(poses.camera(300.5), camera_at(&replay, 1.0));
    }

    #[test]
    fn the_poses_own_or_borrow_the_replay() {
        let scene = load().unwrap();
        let replay = Replay::new(&scene);
        let owned: U2aPoses<'static> = U2aPoses::new(&scene, Cow::Owned(replay.clone()));
        let borrowed = U2aPoses::new(&scene, Cow::Borrowed(&replay));
        assert_eq!(owned.lead_in(2), borrowed.lead_in(2));
        assert_eq!(owned.pose(1, 256.25), borrowed.pose(1, 256.25));
    }
}
