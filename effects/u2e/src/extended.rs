//! The extended scene: what the original's camera never showed (spec §4.4).
//!
//! The stream turns an object on only where the exporter (`READVUE.C:126-176`)
//! saw a visible pixel of it in its own 320 × 200 frame, which is exactly the
//! 4:3 extent. Shapes that see beyond it draw this set instead: the static
//! instances always, the two held instances at their end poses, and the
//! vehicles bridged across short gaps, never inside the exporter's frame.
//! U2E-specific: the instance numbers and the excluded states are U2E's.

use srr_core::Framing;

use visu::poses::{CameraPose, Pose, PoseSource, Stream, camera_at};
use visu::replay::{Mat, Replay};
use visu::rotation::{det, from_quat, gram_schmidt, slerp, to_quat};

/// Which instances a shape draws, and with which poses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// The stream's on flags and the replay's poses.
    Stream,
    /// The extended set ([`Extended`]'s poses, spec §4.4).
    Extended,
}

/// How much wider than the exporter's 320 units a shape may be and still
/// draw the stream set: near-16:9 shapes such as 1366 × 768 or
/// 1920 × 1079 show at most a sliver beyond the on flags' frame.
const STREAM_WIDTH_SLACK: f64 = 1.02;

/// [`Set::Stream`] when the shape's `fit_inside(320, 180)` extent lies within
/// the exporter's 320 × 240 units, its width within [`STREAM_WIDTH_SLACK`],
/// else [`Set::Extended`].
pub fn set_for(frame: &Framing) -> Set {
    let (width, height) = frame.fit_inside(320.0, 180.0);
    if width <= 320.0 * STREAM_WIDTH_SLACK + 1e-9 && height <= 240.0 + 1e-9 {
        Set::Stream
    } else {
        Set::Extended
    }
}

/// How an instance moves while the stream has it on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `r0` never changes while on (the camera, instance 0, is also `Static`).
    Static,
    /// Moves within one span and holds its end poses outside it.
    Hold,
    /// A vehicle: bridged over short gaps, absent elsewhere.
    Vehicle,
}

/// `BuildingH` and `fcirto01`.
const HOLD: [usize; 2] = [2, 57];
/// `s01` and the three `Car02`s.
const VEHICLES: [usize; 4] = [28, 35, 51, 52];
/// The longest gap a bridge spans, in states.
const MAX_GAP: u32 = 160;
/// The bridged states that would enter the exporter's frame, as `(instance,
/// first, last)`. Spec §4.4's table lists 17, computed offline with an
/// entrywise-lerped rotation at whole states only. With the spec's slerp, `s01` also
/// enters it at 1634, one state before it reappears. The quarter states are
/// checked too with the interpolated camera: a hit between two whole
/// states excludes both where they are off the stream, which adds `s01`'s
/// 790 and 1499 and instance 51's 1288 and 1344.
const EXCLUDED: [(usize, u32, u32); 8] = [
    (28, 648, 648),
    (28, 790, 792),
    (28, 1_498, 1_499),
    (28, 1_634, 1_634),
    (51, 1_287, 1_288),
    (51, 1_344, 1_344),
    (52, 1_084, 1_091),
    (52, 1_097, 1_100),
];

/// The kind of every instance (the camera included, as `Static`). Panics
/// unless the instances whose `r0` changes while on are exactly [`HOLD`] and
/// [`VEHICLES`].
fn classify(replay: &Replay) -> Vec<Kind> {
    let count = replay.r0[0].len();
    let mut moving = Vec::new();
    let kinds = (0..count)
        .map(|i| {
            let mut poses = (1..replay.cam.len())
                .filter(|&s| replay.on[s][i])
                .map(|s| replay.r0[s][i]);
            let first = poses.next();
            let moves = i > 0 && first.is_some_and(|first| poses.any(|pose| pose != first));
            if moves {
                moving.push(i);
            }
            if !moves {
                Kind::Static
            } else if HOLD.contains(&i) {
                Kind::Hold
            } else {
                Kind::Vehicle
            }
        })
        .collect();
    let mut expected: Vec<usize> = HOLD.iter().chain(&VEHICLES).copied().collect();
    expected.sort_unstable();
    assert_eq!(moving, expected, "the moving instances are U2E's six");
    kinds
}

/// A vehicle's bridge over the gap between its on states `a` and `b`.
#[derive(Clone, Debug)]
struct Bridge {
    a: u32,
    b: u32,
    /// The gap's states that stay absent.
    excluded: Vec<u32>,
    p0: [f64; 3],
    p1: [f64; 3],
    m0: [f64; 3],
    m1: [f64; 3],
    q0: [f64; 4],
    q1: [f64; 4],
    /// The end rotations are improper (`s01` is mirrored, det −1): the
    /// quaternions hold them with row 3 negated, which [`Bridge::at`] undoes.
    mirrored: bool,
}

/// Gram–Schmidt over `m`'s rows, then row 3 negated if the result is
/// improper: a proper rotation and whether it was mirrored.
fn proper(m: [f64; 9]) -> ([f64; 9], bool) {
    let mut q = gram_schmidt(m);
    let mirrored = det(&q) < 0.0;
    if mirrored {
        for v in &mut q[6..] {
            *v = -*v;
        }
    }
    (q, mirrored)
}

impl Bridge {
    fn new(replay: &Replay, instance: usize, a: u32, b: u32, excluded: Vec<u32>) -> Bridge {
        let at = |s: u32| Pose::from_mat(&replay.r0[s as usize][instance]);
        let on = |s: u32| (s as usize) < replay.on.len() && replay.on[s as usize][instance];
        let length = f64::from(b - a);
        let (pa, pb) = (at(a), at(b));
        // The one-state differences at both ends, scaled to the gap's length;
        // zero where the neighbour is not on.
        let m0 = if a > 0 && on(a - 1) {
            let before = at(a - 1);
            std::array::from_fn(|i| (pa.t[i] - before.t[i]) * length)
        } else {
            [0.0; 3]
        };
        let m1 = if on(b + 1) {
            let after = at(b + 1);
            std::array::from_fn(|i| (after.t[i] - pb.t[i]) * length)
        } else {
            [0.0; 3]
        };
        let (ra, mirrored) = proper(pa.m);
        let (rb, mirrored_b) = proper(pb.m);
        assert_eq!(
            mirrored, mirrored_b,
            "a bridge's ends have the same handedness"
        );
        Bridge {
            a,
            b,
            excluded,
            p0: pa.t,
            p1: pb.t,
            m0,
            m1,
            q0: to_quat(&ra),
            q1: to_quat(&rb),
            mirrored,
        }
    }

    /// The cubic Hermite translation and the slerped rotation at `s`.
    fn at(&self, s: f64) -> Pose {
        let u = (s - f64::from(self.a)) / f64::from(self.b - self.a);
        let (u2, u3) = (u * u, u * u * u);
        let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
        let h10 = u3 - 2.0 * u2 + u;
        let h01 = -2.0 * u3 + 3.0 * u2;
        let h11 = u3 - u2;
        let mut m = from_quat(slerp(self.q0, self.q1, u));
        if self.mirrored {
            for v in &mut m[6..] {
                *v = -*v;
            }
        }
        Pose {
            m,
            t: std::array::from_fn(|i| {
                h00 * self.p0[i] + h10 * self.m0[i] + h01 * self.p1[i] + h11 * self.m1[i]
            }),
        }
    }
}

/// The extended scene, built once from the replay, which it keeps.
#[derive(Clone, Debug)]
pub struct Extended {
    replay: Replay,
    kinds: Vec<Kind>,
    spans: Vec<Vec<(u32, u32)>>,
    statics: Vec<Option<Pose>>,
    bridges: Vec<Vec<Bridge>>,
}

impl Extended {
    pub fn new(replay: Replay) -> Extended {
        Extended::with_exclusions(replay, &EXCLUDED)
    }

    /// The extended scene with `excluded` in place of [`EXCLUDED`].
    pub(crate) fn with_exclusions(replay: Replay, excluded: &[(usize, u32, u32)]) -> Extended {
        let kinds = classify(&replay);
        let last = replay.last_state();
        let spans: Vec<Vec<(u32, u32)>> = (0..kinds.len())
            .map(|i| {
                let mut spans: Vec<(u32, u32)> = Vec::new();
                for s in 1..=last {
                    if !replay.on[s as usize][i] {
                        continue;
                    }
                    match spans.last_mut() {
                        Some(span) if span.1 + 1 == s => span.1 = s,
                        _ => spans.push((s, s)),
                    }
                }
                spans
            })
            .collect();
        let statics = (0..kinds.len())
            .map(|i| match (i, spans[i].first()) {
                (0, _) | (_, None) => None,
                (_, Some(&(first, _))) => Some(Pose::from_mat(&replay.r0[first as usize][i])),
            })
            .collect();
        let bridges = (0..kinds.len())
            .map(|i| {
                if kinds[i] == Kind::Hold {
                    assert_eq!(spans[i].len(), 1, "a held instance has one span");
                }
                if kinds[i] != Kind::Vehicle {
                    return Vec::new();
                }
                spans[i]
                    .windows(2)
                    .filter_map(|pair| {
                        let (a, b) = (pair[0].1, pair[1].0);
                        if b - a - 1 > MAX_GAP {
                            return None;
                        }
                        let gap: Vec<u32> = (a + 1..b)
                            .filter(|&s| {
                                excluded
                                    .iter()
                                    .any(|&(e, lo, hi)| e == i && (lo..=hi).contains(&s))
                            })
                            .collect();
                        if gap.len() as u32 == b - a - 1 {
                            return None;
                        }
                        Some(Bridge::new(&replay, i, a, b, gap))
                    })
                    .collect()
            })
            .collect();
        Extended {
            replay,
            kinds,
            spans,
            statics,
            bridges,
        }
    }

    /// The replay this scene was built from.
    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    /// The stream's own set over the same replay.
    pub fn stream(&self) -> Stream<'_> {
        Stream(&self.replay)
    }

    /// The whole state of `s`, clamped to the replay's states.
    fn whole(&self, s: f64) -> u32 {
        s.clamp(0.0, f64::from(self.replay.last_state())).floor() as u32
    }

    fn at(&self, instance: usize, n: u32) -> Pose {
        Pose::from_mat(&self.replay.r0[n as usize][instance])
    }
}

/// The extended set as a pose source, with the replay's camera.
impl PoseSource for Extended {
    fn camera(&self, s: f64) -> CameraPose {
        camera_at(&self.replay, s)
    }

    fn camera_int(&self, n: u32) -> Mat {
        self.replay.cam[n as usize]
    }

    /// The extended set's pose of `instance` at `s` (spec §4.4).
    fn pose(&self, instance: usize, s: f64) -> Option<Pose> {
        let n = self.whole(s);
        match self.kinds[instance] {
            Kind::Static => self.statics[instance],
            Kind::Hold => {
                let (first, last) = self.spans[instance][0];
                if n < first {
                    Some(self.at(instance, first))
                } else if n >= last {
                    Some(self.at(instance, last))
                } else {
                    self.stream().pose(instance, s)
                }
            }
            Kind::Vehicle => {
                if self.stream().on(instance, n) {
                    return self.stream().pose(instance, s);
                }
                self.bridges[instance]
                    .iter()
                    .find(|bridge| bridge.a < n && n < bridge.b && !bridge.excluded.contains(&n))
                    .map(|bridge| bridge.at(s))
            }
        }
    }

    /// The integer pose at whole state `n`: the replay's `r0` where the
    /// stream has the instance on, elsewhere the rounded float pose.
    fn pose_int(&self, instance: usize, n: u32) -> Option<Mat> {
        if self.stream().on(instance, n) {
            Some(self.replay.r0[n as usize][instance])
        } else {
            self.pose(instance, f64::from(n)).map(|pose| pose.round())
        }
    }
}

/// Runs `f` with `set`'s pose source over `ext`: [`Stream`] over its replay,
/// or `ext` itself.
pub fn with_source<R>(ext: &Extended, set: Set, f: impl FnOnce(&dyn PoseSource) -> R) -> R {
    match set {
        Set::Stream => f(&ext.stream()),
        Set::Extended => f(ext),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::load;
    use visu::coplanar::{Planar, planar};
    use visu::scene::{NO_OBJECT, Scene};

    fn build() -> (Scene, Replay) {
        let scene = load().unwrap();
        let replay = Replay::new(&scene);
        (scene, replay)
    }

    #[test]
    fn six_instances_move() {
        let (_, replay) = build();
        let kinds = classify(&replay);
        assert_eq!(kinds.len(), 58);
        for (i, kind) in kinds.iter().enumerate().skip(1) {
            let expected = match i {
                2 | 57 => Kind::Hold,
                28 | 35 | 51 | 52 => Kind::Vehicle,
                _ => Kind::Static,
            };
            assert_eq!(*kind, expected, "instance {i}");
        }
        assert_eq!(
            kinds[1..].iter().filter(|k| **k == Kind::Static).count(),
            51
        );

        let ext = Extended::new(replay.clone());
        assert_eq!(ext.spans[28], [(14, 647), (793, 1_497), (1_635, 1_762)]);
        assert_eq!(ext.spans[2], [(602, 720)]);
        assert_eq!(ext.spans[57], [(167, 242)]);
        assert_eq!(ext.spans[35], [(191, 228), (1_353, 1_450)]);
        assert_eq!(ext.spans[51], [(177, 216), (1_271, 1_286), (1_345, 1_415)]);
        assert_eq!(
            ext.spans[52],
            [(596, 642), (1_051, 1_083), (1_092, 1_096), (1_101, 1_105)]
        );
    }

    /// A bridge's curve at `s` within its gap's ends, whatever the
    /// exclusions.
    fn bridge_at(ext: &Extended, instance: usize, s: f64) -> Option<Pose> {
        ext.bridges[instance]
            .iter()
            .find(|bridge| (f64::from(bridge.a)..=f64::from(bridge.b)).contains(&s))
            .map(|bridge| bridge.at(s))
    }

    #[test]
    fn bridges_pass_through_their_ends() {
        let (_, replay) = build();
        let ext = Extended::new(replay.clone());
        let at = |n: usize| Pose::from_mat(&replay.r0[n][28]);
        assert_eq!(ext.pose(28, 647.0), Some(at(647)));
        assert_eq!(ext.pose(28, 793.0), Some(at(793)));
        assert!(ext.pose(28, 720.0).is_some());
        for s in [13.0, 648.0, 792.0, 1_763.0] {
            assert_eq!(ext.pose(28, s), None, "s01 at {s}");
        }
        assert_eq!(ext.pose(35, 700.0), None);
        assert_eq!(ext.pose(52, 1_087.0), None);
        assert_eq!(ext.pose(51, 1_287.0), None);
        assert!(ext.pose(51, 1_300.0).is_some());
        assert_eq!(ext.pose(2, 100.0), ext.pose(2, 602.0));
        assert_eq!(ext.pose(2, 1_000.0), ext.pose(2, 720.0));

        // The bridge is continuous: just inside it, it is close to its ends.
        let near = |a: Option<Pose>, b: Option<Pose>| {
            let (a, b) = (a.unwrap(), b.unwrap());
            (0..3).map(|i| (a.t[i] - b.t[i]).abs()).fold(0.0, f64::max)
        };
        // The curves pass through their ends: the translation exactly, the
        // rotation within the integer matrices' normalisation (spec §4.4:
        // the slerp is of the rotations normalised from the integer matrices).
        // Measured worst entries: s01 7.7e-5 at 647, 1.2e-3 at 793, 8.7e-3 at
        // 1497 and 1.2e-2 at 1635, where its rows' norms are 0.998–1.002;
        // instance 51 1.3e-3 at both ends (a uniform 0.9987 scale). Every
        // s01 end is next to an absent state (648, 790–792, 1498–1499, 1634), so
        // its switch never shows between two drawn states.
        for (i, s) in [
            (28, 647.0),
            (28, 793.0),
            (28, 1_497.0),
            (28, 1_635.0),
            (51, 1_286.0),
            (51, 1_345.0),
        ] {
            let (end, exact) = (bridge_at(&ext, i, s).unwrap(), ext.pose(i, s).unwrap());
            assert!(
                (0..3).all(|k| (end.t[k] - exact.t[k]).abs() < 1e-9),
                "{i} at {s}"
            );
            let worst = (0..9)
                .map(|k| (end.m[k] - exact.m[k]).abs())
                .fold(0.0, f64::max);
            assert!(worst < 2e-2, "{i} at {s}: {worst}");
        }
        // One state into the gap moves about as far as s01's end speeds
        // (352 and 182 units a state).
        assert!(near(bridge_at(&ext, 28, 648.0), ext.pose(28, 647.0)) < 400.0);
        assert!(near(bridge_at(&ext, 28, 792.0), ext.pose(28, 793.0)) < 400.0);
        // Mid-bridge, s01's rotation stays mirrored and orthonormal.
        let mid = ext.pose(28, 720.0).unwrap();
        assert!((visu::rotation::det(&mid.m) + 1.0).abs() < 1e-9);
    }

    #[test]
    fn static_and_integer_poses() {
        let (_, replay) = build();
        let ext = Extended::new(replay.clone());
        // A static instance is present at every state with its first on pose.
        let first = (1..=1_801).find(|&n| replay.on[n][1]).unwrap();
        for s in [1.0, 500.5, 1_801.0] {
            assert_eq!(ext.pose(1, s), Some(Pose::from_mat(&replay.r0[first][1])));
        }
        assert_eq!(ext.pose(0, 10.0), None);
        for i in 1..58 {
            if ext.kinds[i] == Kind::Static {
                assert!(ext.pose(i, 1.0).is_some(), "static instance {i} is present");
            }
        }
        // Where the stream has the instance on, the integer pose is the replay's.
        assert_eq!(ext.pose_int(28, 100), Some(replay.r0[100][28]));
        assert!(ext.stream().on(28, 100));
        assert!(!ext.stream().on(28, 700));
        let bridged = ext.pose_int(28, 700).unwrap();
        assert_eq!(Some(bridged), ext.pose(28, 700.0).map(|p| p.round()));
        assert_eq!(ext.pose_int(28, 648), None);
        assert_eq!(ext.pose_int(2, 100), Some(replay.r0[602][2]));
    }

    #[test]
    fn the_stream_pose_lerps_only_between_on_states() {
        let (_, replay) = build();
        let ext = Extended::new(replay.clone());
        let a = Pose::from_mat(&replay.r0[100][28]);
        let b = Pose::from_mat(&replay.r0[101][28]);
        let mid = ext.stream().pose(28, 100.5).unwrap();
        for i in 0..3 {
            assert!((mid.t[i] - 0.5 * (a.t[i] + b.t[i])).abs() < 1e-9);
        }
        // 647 is on and 648 is off: the pose of 647, never blended.
        assert_eq!(
            ext.stream().pose(28, 647.5),
            Some(Pose::from_mat(&replay.r0[647][28]))
        );
        assert_eq!(ext.stream().pose(28, 700.0), None);
    }

    /// A world-to-camera transform.
    type View = Box<dyn Fn([f64; 3]) -> [f64; 3]>;

    /// The replay's integer camera at whole state `n`.
    fn whole_view(replay: &Replay, n: u32) -> View {
        let cam = replay.cam[n as usize];
        let c = visu::rotation::mat3(&cam);
        let ct = [cam.x as f64, cam.y as f64, cam.z as f64];
        Box::new(move |w| {
            std::array::from_fn(|r| (0..3).map(|j| c[r * 3 + j] * w[j]).sum::<f64>() + ct[r])
        })
    }

    /// The interpolated camera at `s` (spec §4.3): `X = r·(w − p)`.
    fn sub_view(replay: &Replay, s: f64) -> View {
        let pose = camera_at(replay, s);
        Box::new(move |w| {
            let d: [f64; 3] = std::array::from_fn(|j| w[j] - pose.p[j]);
            std::array::from_fn(|r| (0..3).map(|j| pose.r[r * 3 + j] * d[j]).sum())
        })
    }

    /// The vertices of `instance` with `pose` that `view` puts in the
    /// exporter's frame (spec §4.4): x′ = 446X/Z + 160, y′ = 391Y/Z + 100,
    /// Z > 256, x′ ∈ [0, 320), y′ ∈ [0, 200).
    fn hits(scene: &Scene, instance: usize, pose: &Pose, view: &View) -> usize {
        let object = scene.object(instance).expect("a vehicle has geometry");
        object
            .vertices
            .iter()
            .filter(|v| {
                let v = [v.x as f64, v.y as f64, v.z as f64];
                let w: [f64; 3] = std::array::from_fn(|r| {
                    (0..3).map(|j| pose.m[r * 3 + j] * v[j]).sum::<f64>() + pose.t[r]
                });
                let p = view(w);
                if p[2] <= 256.0 {
                    return false;
                }
                let x = 446.0 * p[0] / p[2] + 160.0;
                let y = 391.0 * p[1] / p[2] + 100.0;
                (0.0..320.0).contains(&x) && (0.0..200.0).contains(&y)
            })
            .count()
    }

    /// The quarter states between whole states, where smooth also draws.
    const QUARTERS: [f64; 3] = [0.25, 0.5, 0.75];

    /// The whole states where `ext` draws a vehicle off the stream inside the
    /// exporter's frame.
    fn hit_states(scene: &Scene, replay: &Replay, ext: &Extended) -> Vec<(usize, u32)> {
        let mut found = Vec::new();
        for &instance in &VEHICLES {
            assert_ne!(scene.instances[instance].object, NO_OBJECT);
            for n in 1..=1_801u32 {
                if ext.stream().on(instance, n) {
                    continue;
                }
                if let Some(pose) = ext.pose(instance, n as f64)
                    && hits(scene, instance, &pose, &whole_view(replay, n)) > 0
                {
                    found.push((instance, n));
                }
            }
        }
        found
    }

    /// The quarter states `n + q` where `ext` draws a vehicle off the stream
    /// inside the exporter's frame, as `(instance, n, q)`.
    fn drawn_sub_hits(scene: &Scene, replay: &Replay, ext: &Extended) -> Vec<(usize, u32, f64)> {
        let mut found = Vec::new();
        for &instance in &VEHICLES {
            for n in 1..1_801u32 {
                if ext.stream().on(instance, n) {
                    continue;
                }
                for q in QUARTERS {
                    let s = n as f64 + q;
                    if let Some(pose) = ext.pose(instance, s)
                        && hits(scene, instance, &pose, &sub_view(replay, s)) > 0
                    {
                        found.push((instance, n, q));
                    }
                }
            }
        }
        found
    }

    /// Every quarter state strictly inside a bridge whose curve enters the
    /// exporter's frame, whatever the exclusions, as `(instance, n, q)`.
    fn bridge_sub_hits(scene: &Scene, replay: &Replay, ext: &Extended) -> Vec<(usize, u32, f64)> {
        let mut found = Vec::new();
        for &instance in &VEHICLES {
            for bridge in &ext.bridges[instance] {
                for n in bridge.a..bridge.b {
                    for q in QUARTERS {
                        let s = n as f64 + q;
                        if hits(scene, instance, &bridge.at(s), &sub_view(replay, s)) > 0 {
                            found.push((instance, n, q));
                        }
                    }
                }
            }
        }
        found
    }

    fn excluded(instance: usize, n: u32) -> bool {
        EXCLUDED
            .iter()
            .any(|&(e, lo, hi)| e == instance && (lo..=hi).contains(&n))
    }

    #[test]
    fn bridges_stay_out_of_the_exporters_frame() {
        let (scene, replay) = build();
        let ext = Extended::new(replay.clone());
        assert_eq!(hit_states(&scene, &replay, &ext), []);
        // Nor at the quarter states, with the interpolated camera.
        assert_eq!(drawn_sub_hits(&scene, &replay, &ext), []);

        // Without the exclusions, the bridges enter the frame at whole states
        // and quarter states; each hit excludes its neighbouring whole states
        // that are not on. Spec §4.4's table (17 states, computed offline
        // with an entrywise-lerped rotation at whole states only) has 17. With the slerp, s01 also
        // hits at 1634, and instance 52 misses 1086 and 1087, which stay
        // excluded because spec §4.4 gives instance 52 no bridge.
        let unexcluded = Extended::with_exclusions(replay.clone(), &[]);
        let whole = hit_states(&scene, &replay, &unexcluded);
        let mut expected: Vec<(usize, u32)> = Vec::new();
        expected.extend([648, 791, 792, 1_498, 1_634].map(|n| (28, n)));
        expected.push((51, 1_287));
        expected.extend([1_084, 1_085].map(|n| (52, n)));
        expected.extend((1_088..=1_091).chain(1_097..=1_100).map(|n| (52, n)));
        assert_eq!(whole, expected);

        // The quarter-state hits: every quarter of the listed
        // states, and the single ones.
        let sub = bridge_sub_hits(&scene, &replay, &unexcluded);
        let every = |instance: usize, states: &[u32]| {
            states
                .iter()
                .flat_map(move |&n| QUARTERS.map(|q| (instance, n, q)))
                .collect::<Vec<_>>()
        };
        let mut expected = every(28, &[647, 790, 791, 792, 1_497, 1_498, 1_634]);
        expected.extend(every(51, &[1_286]));
        expected.push((51, 1_287, 0.25));
        expected.extend(every(51, &[1_344]));
        expected.extend(every(52, &[1_083, 1_084, 1_085]));
        expected.push((52, 1_087, 0.75));
        expected.extend(every(
            52,
            &[
                1_088, 1_089, 1_090, 1_091, 1_096, 1_097, 1_098, 1_099, 1_100,
            ],
        ));
        assert_eq!(sub, expected);

        let mut needed: Vec<(usize, u32)> = whole.clone();
        for &(instance, n, _) in &sub {
            for m in [n, n + 1] {
                if !replay.on[m as usize][instance] {
                    needed.push((instance, m));
                }
            }
        }
        needed.sort_unstable();
        needed.dedup();
        for &(instance, n) in &needed {
            assert!(excluded(instance, n), "{instance} at {n} is not excluded");
        }
        // EXCLUDED holds nothing else, except instance 52's 1086–1087.
        for &(instance, lo, hi) in &EXCLUDED {
            for n in lo..=hi {
                assert!(
                    needed.contains(&(instance, n))
                        || (instance == 52 && (1_086..=1_087).contains(&n)),
                    "{instance} at {n} is excluded without a hit"
                );
            }
        }
    }

    #[test]
    fn the_shape_picks_the_set() {
        let set = |width, height| set_for(&Framing::new(width, height));
        for (w, h) in [
            (320, 180),
            (1_920, 1_080),
            (320, 240),
            (320, 200),
            // Within 2% of 16:9's width.
            (1_366, 768),
            (1_920, 1_079),
            (1_958, 1_080),
        ] {
            assert_eq!(set(w, h), Set::Stream, "{w}x{h}");
        }
        for (w, h) in [(180, 320), (2_560, 1_080), (1_960, 1_080), (1_080, 1_081)] {
            assert_eq!(set(w, h), Set::Extended, "{w}x{h}");
        }
    }

    /// Between instances, which smooth's coplanar layers
    /// ([`visu::coplanar`]) do not separate, in world space at the extended poses of states
    /// 300, 800, 1000 and 1400: every pair of faces that overlap in nearly
    /// one plane (normals within 1e-2, offsets within 20 units) is at least
    /// 3 units apart, so depth separates them (at Z = 100,000, 3 units is
    /// 3e-5 of the depth, about 250 float steps). Measured, all horizontal
    /// with the later instance above: `puistotie` 8 units over
    /// `_platform0`'s face 4, and `katdetai03`'s two decals 3 and 13 units
    /// over `talokoe`'s roof (10 apart from each other).
    #[test]
    fn near_coplanar_faces_between_instances_are_apart() {
        let (scene, replay) = build();
        let ext = Extended::new(replay);
        let mut close = 0;
        for s in [300.0, 800.0, 1_000.0, 1_400.0] {
            let mut world: Vec<(usize, Planar)> = Vec::new();
            for instance in 1..scene.instances.len() {
                let (Some(object), Some(pose)) = (scene.object(instance), ext.pose(instance, s))
                else {
                    continue;
                };
                for face in 0..object.polys.len() {
                    if let Some(planar) = planar(object, face, Some(&pose)) {
                        world.push((instance, planar));
                    }
                }
            }
            for b in 0..world.len() {
                for a in 0..b {
                    let ((ia, pa), (ib, pb)) = (&world[a], &world[b]);
                    let dn = pa.normal_distance(pb);
                    let gap = (pa.offset - pb.offset).abs();
                    if dn <= 1e-2 && gap <= 20.0 && pa.overlaps(pb) {
                        close += 1;
                        assert!(
                            gap >= 3.0,
                            "state {s}: instances {ia} and {ib}, {gap} apart"
                        );
                    }
                }
            }
        }
        assert!(close > 0, "the measured pairs are found");
    }
}
