//! The one-time replay of the animation stream: the camera, every
//! instance's `r0` and its `on` flag at every state (spec §4.3).
//!
//! Adapted from the port's `bins/secondreality/src/parts/visu/mod.rs`
//! `Scene::step_frame` (`U2A.C:336-430`, `U2E.C:445-539`): the toggle first,
//! then the wrapping position and matrix deltas, object 0's to the camera.

use crate::scene::Scene;

/// The original's `rmatrix` (`CD.H:29-36`): the row-major 3×3 1.14 rotation,
/// then the position.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Mat {
    pub m: [i32; 9],
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

/// U2E's field of vision, `0x1c` (`<< 8`) in every drawable frame.
pub const FOV: u8 = 0x1c;

/// The scene at every state s in `0..=last_state()`: state 0 is the reset
/// scene, state s the scene after s frames have been parsed. The END frame,
/// which resets the scene, is never applied.
#[derive(Clone, Debug)]
pub struct Replay {
    /// `cam` at each state.
    pub cam: Vec<Mat>,
    /// `co[i].r0` at each state, indexed `[s][i]` (the camera's stays zero).
    pub r0: Vec<Vec<Mat>>,
    /// `co[i].on` at each state, indexed `[s][i]`.
    pub on: Vec<Vec<bool>>,
}

impl Replay {
    /// Replay `scene`'s stream. Panics unless every drawable frame's field of
    /// vision is [`FOV`] and the stream ends with its END frame.
    pub fn new(scene: &Scene) -> Replay {
        let count = scene.instances.len();
        let mut cam = Mat::default();
        let mut r0 = vec![Mat::default(); count];
        let mut on = vec![false; count];
        let mut replay = Replay {
            cam: vec![cam],
            r0: vec![r0.clone()],
            on: vec![on.clone()],
        };

        let frames = &scene.animation.frames;
        assert!(
            frames.last().is_some_and(|frame| frame.end),
            "the stream ends with its END frame"
        );
        for frame in frames.iter().take_while(|frame| !frame.end) {
            assert_eq!(frame.fov, FOV, "U2E's field of vision is constant");
            for op in &frame.ops {
                if let (Some(toggle), Some(flag)) = (op.toggle, on.get_mut(op.object)) {
                    *flag = toggle;
                }
                let target = if op.object == 0 {
                    &mut cam
                } else if let Some(matrix) = r0.get_mut(op.object) {
                    matrix
                } else {
                    continue;
                };
                target.x = target.x.wrapping_add(op.dx);
                target.y = target.y.wrapping_add(op.dy);
                target.z = target.z.wrapping_add(op.dz);
                for (entry, delta) in target.m.iter_mut().zip(op.dm.iter()) {
                    if let Some(delta) = delta {
                        *entry = entry.wrapping_add(*delta);
                    }
                }
            }
            replay.cam.push(cam);
            replay.r0.push(r0.clone());
            replay.on.push(on.clone());
        }
        replay
    }

    /// The last drawable state, 1801 for U2E.
    pub fn last_state(&self) -> u32 {
        (self.cam.len() - 1) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rotation::{angle_between, from_quat, gram_schmidt, mat3, slerp, to_quat};
    use crate::scene::Scene;

    fn replay() -> Replay {
        Replay::new(&Scene::load().unwrap())
    }

    #[test]
    fn state_zero_is_the_reset_scene_and_the_end_is_not_applied() {
        let r = replay();
        assert_eq!(r.cam.len(), 1_802);
        assert_eq!(r.r0.len(), 1_802);
        assert_eq!(r.on.len(), 1_802);
        assert_eq!(r.last_state(), 1_801);
        assert_eq!(r.cam[0], Mat::default());
        assert!(r.on[0].iter().all(|on| !on));
        // The END frame resets the scene; the replay never applies it.
        assert_ne!(r.cam[1_801], Mat::default());
    }

    /// The camera's world position `p = -Rᵀ·t` at state `n`.
    fn position(cam: &Mat) -> [f64; 3] {
        let r = mat3(cam);
        let t = [cam.x as f64, cam.y as f64, cam.z as f64];
        let mut p = [0.0; 3];
        for (j, pj) in p.iter_mut().enumerate() {
            *pj = -(0..3).map(|i| r[i * 3 + j] * t[i]).sum::<f64>();
        }
        p
    }

    #[test]
    fn the_replay_has_1801_states_and_a_smooth_camera() {
        let r = replay();
        assert_eq!(r.cam.len(), 1_802);

        let mut worst = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
        for n in 1..1_801 {
            let (a, b) = (&r.cam[n], &r.cam[n + 1]);
            let (pa, pb) = (position(a), position(b));
            let step = (0..3).map(|i| (pb[i] - pa[i]).powi(2)).sum::<f64>().sqrt();
            let (ra, rb) = (gram_schmidt(mat3(a)), gram_schmidt(mat3(b)));
            let forward = (0..3).map(|i| ra[6 + i] * rb[6 + i]).sum::<f64>();
            let forward = forward.clamp(-1.0, 1.0).acos().to_degrees();
            let full = angle_between(&ra, &rb).to_degrees();

            // The midpoint: an entrywise lerp then Gram–Schmidt, against a slerp.
            let (ma, mb) = (mat3(a), mat3(b));
            let mut mid = [0.0; 9];
            for i in 0..9 {
                mid[i] = 0.5 * (ma[i] + mb[i]);
            }
            let lerped = gram_schmidt(mid);
            let slerped = from_quat(slerp(to_quat(&ra), to_quat(&rb), 0.5));
            let error = angle_between(&lerped, &slerped);

            worst.0 = worst.0.max(step);
            worst.1 = worst.1.max(forward);
            worst.2 = worst.2.max(full);
            worst.3 = worst.3.max(error);
        }
        eprintln!(
            "worst step {:.1}, forward {:.3}°, full {:.3}°, lerp error {:.2e} rad",
            worst.0, worst.1, worst.2, worst.3
        );
        assert!(worst.0 <= 802.0, "{worst:?}");
        assert!(worst.1 <= 3.2, "{worst:?}");
        assert!(worst.2 <= 4.5, "{worst:?}");
        assert!(worst.3 <= 1e-3, "{worst:?}");

        let z1 = position(&r.cam[1])[2];
        assert!((z1 - 1_250.0).abs() <= 50.0, "z at state 1 is {z1}");
        let (at, zmin) = (1..=1_801)
            .map(|n| (n, position(&r.cam[n])[2]))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        assert_eq!(at, 1_515);
        assert!((zmin - 241.0).abs() <= 5.0, "minimum z is {zmin}");
    }
}
