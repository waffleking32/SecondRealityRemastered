//! The one-time replay of the animation stream: the camera, every
//! instance's `r0` and its `on` flag, and the field of vision at every state
//! (U2E spec §4.3, U2A spec §4.8).
//!
//! Adapted from the port's `bins/secondreality/src/parts/visu/mod.rs`
//! `Scene::step_frame` (`U2A.C:336-430`, `U2E.C:445-539`): the toggle first,
//! then the wrapping position and matrix deltas, object 0's to the camera.

use crate::scene::Scene;

/// The original's `rmatrix` (`CD.H:29-36`, `AD.INC:35-39`): the row-major
/// 3×3 1.14 rotation, then the position.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Mat {
    pub m: [i32; 9],
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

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
    /// The field of vision at each state, `fov << 8` being the angle
    /// (`vid_cameraangle`): state s keeps the fov of the last frame parsed
    /// into it, state 0 takes frame 0's. It steps at whole states.
    pub fov: Vec<u8>,
}

impl Replay {
    /// Replay `scene`'s stream. Panics unless the stream ends with its END
    /// frame.
    pub fn new(scene: &Scene) -> Replay {
        let count = scene.instances.len();
        let mut cam = Mat::default();
        let mut r0 = vec![Mat::default(); count];
        let mut on = vec![false; count];
        let frames = &scene.animation.frames;
        let mut replay = Replay {
            cam: vec![cam],
            r0: vec![r0.clone()],
            on: vec![on.clone()],
            fov: vec![frames.first().map_or(0, |frame| frame.fov)],
        };

        assert!(
            frames.last().is_some_and(|frame| frame.end),
            "the stream ends with its END frame"
        );
        for frame in frames.iter().take_while(|frame| !frame.end) {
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
            replay.fov.push(frame.fov);
        }
        replay
    }

    /// The last drawable state, 1801 for U2E.
    pub fn last_state(&self) -> u32 {
        (self.cam.len() - 1) as u32
    }
}
