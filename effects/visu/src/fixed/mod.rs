//! `fixed`: the VISU integer pipeline, bit-exact with the port (spec §4.5).
//!
//! For a whole state and a pose source it gives the draw list: the
//! instances in painter's order, each one's picked face list, and per kept
//! face its flat colour and, for Gouraud faces, its per-vertex colours.
//! Classic takes its decisions from it; the CPU reference
//! ([`crate::reference`]) fills it. The projection (the state's field of
//! vision) and the part's order hacks come in a [`DrawConfig`].
//!
//! Adapted from the port's `bins/secondreality/src/parts/visu/mod.rs`
//! (`Driver::draw_instance`, `F_DEFAULT`); the maths is [`math`], the face
//! decisions [`mod@light`] and the order [`order`].

pub mod light;
pub mod math;
pub mod order;

pub use order::OrderHacks;

use crate::poses::PoseSource;
use crate::replay::Replay;
use crate::scene::Scene;
use light::{F_GOURAUD, MAX_FACE_SIDES, cull, face_sides, light, poly_flags};
use math::{
    Matrix, PVert, Projection, Rotated, RotatedNormal, project_all, rotate_normals, rotate_vertices,
};
use order::{Candidate, order_instances, pick_list};

/// `F_DEFAULT` (`AD.INC:66`, `CD.H:123`): the flags `vis_loadobject` gives
/// every object (`VISU.C:19`). U2E never changes them, so every object is
/// visible and carries `F_GOURAUD`. U2A does not change them either.
pub const F_DEFAULT: u16 = 0xF001;

/// `_projaspect` as `AVIDM1.ASM` sets it (`:40`, `:67`, `:94`).
pub const ASPECT: i32 = 225;

/// The window U2E and U2A install, `vid_window(0,319,25,174,512,9999999)`
/// (`U2E.C:351`), with `vid_cameraangle(fov << 8)`'s multipliers
/// (`U2E.C:397`).
pub fn projection(fov: u8) -> Projection {
    let mut p = math::window(0, 319, 25, 174, 512, 9_999_999);
    (p.mul_x, p.mul_y) = math::camera_angle(u16::from(fov) << 8, ASPECT);
    p
}

/// How a whole state is drawn: the projection and the order hacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawConfig {
    pub projection: Projection,
    pub hacks: OrderHacks,
}

impl DrawConfig {
    /// The projection of `replay`'s field of vision at state `n`.
    pub fn at(replay: &Replay, n: u32, hacks: OrderHacks) -> DrawConfig {
        DrawConfig {
            projection: projection(replay.fov[n as usize]),
            hacks,
        }
    }
}

/// One face the pipeline draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawFace {
    /// The instance (`co[]` index).
    pub instance: usize,
    /// The index into the instance's object's `polys`.
    pub face: usize,
    /// `base + light(face normal)`, for every face. For a Gouraud face this
    /// is lit too, and is NOT the port's unlit `base` that its Gouraud path
    /// carries: GPU code must draw Gouraud faces from [`DrawFace::gouraud`]
    /// and never from `flat`.
    pub flat: u8,
    /// For a Gouraud face, `(base + light(vertex normal)) << 8` per vertex;
    /// entries from `sides` on are 0.
    pub gouraud: Option<[u16; 16]>,
    /// The vertices the pipeline copies ([`light::face_sides`]).
    pub sides: u8,
}

/// One instance as the pipeline draws it: `r = cam ∘ r0`, the rotated
/// vertices and normals, the projected vertices (empty unless the outcode
/// culls were asked for) and the kept faces in list order.
#[derive(Clone, Debug)]
pub struct DrawnInstance {
    pub instance: usize,
    pub r: Matrix,
    pub rotated: Vec<Rotated>,
    pub normals: Vec<RotatedNormal>,
    pub pverts: Vec<PVert>,
    pub faces: Vec<DrawFace>,
}

/// The integer `r0`s of `poses` at whole state `n`, the camera excluded:
/// every instance with geometry that [`PoseSource::pose_int`] has present.
fn candidates<'a>(scene: &'a Scene, poses: &dyn PoseSource, n: u32) -> Vec<Candidate<'a>> {
    (1..scene.instances.len())
        .filter_map(|instance| {
            let object = scene.object(instance)?;
            let r0 = poses.pose_int(instance, n)?;
            Some(Candidate {
                instance,
                object,
                r0,
            })
        })
        .collect()
}

/// The pipeline at whole state `n` (`U2E.C:394-431`, `VISU.C:101-125`,
/// `ADRAW.ASM:437-604`), ordered with `cfg.hacks` (U2E's at currframe `2n`).
/// With `outcodes`, an instance whose vertices, projected with
/// `cfg.projection`, all share a `VF_*` flag is dropped (`VISU.C:111-112`)
/// and so is a face whose vertices do, as the port's `draw_frame` does;
/// without, only `cull`'s colour and facing tests drop.
pub fn draw_instances(
    scene: &Scene,
    poses: &dyn PoseSource,
    n: u32,
    cfg: &DrawConfig,
    outcodes: bool,
) -> Vec<DrawnInstance> {
    let cam = poses.camera_int(n);
    let candidates = candidates(scene, poses, n);
    let currframe = 2 * n as i32;
    let mut drawn = Vec::new();
    for entry in order_instances(&candidates, &cam, cfg.hacks, currframe) {
        let Some(object) = scene.object(entry.instance) else {
            continue;
        };
        let mut rotated = vec![Rotated::default(); object.vertices.len()];
        rotate_vertices(&mut rotated, &object.vertices, &entry.r);
        let mut normals = vec![RotatedNormal::default(); object.normals.len()];
        rotate_normals(&mut normals, &object.normals, &entry.r);

        let mut pverts = Vec::new();
        if outcodes {
            pverts = vec![PVert::default(); rotated.len()];
            if project_all(&rotated, &mut pverts, &cfg.projection) != 0 {
                continue;
            }
        }

        let Some(list) = object.lists.get(pick_list(object, &rotated)) else {
            continue;
        };
        let mut faces = Vec::new();
        for &offset in &list.offsets {
            let Some(index) = object.polys.iter().position(|face| face.offset == offset) else {
                continue;
            };
            let face = &object.polys[index];
            let combined = poly_flags(face.flags, F_DEFAULT);
            let sides = face_sides(face);
            let screen_flags = if outcodes {
                face.vertices[..sides]
                    .iter()
                    .filter_map(|&vertex| pverts.get(vertex as usize))
                    .fold(0xFFFF, |flags, projected| flags & projected.vf)
            } else {
                0
            };
            if cull(face, F_DEFAULT, &normals, &rotated, screen_flags) {
                continue;
            }

            let base = face.color as u8;
            let face_normal = normals
                .get(face.normal as usize)
                .copied()
                .unwrap_or_default();
            let flat = base.wrapping_add(light(&face_normal, combined));
            // Each vertex uses its own rotated normal (`ADRAW.ASM:545-556`).
            let gouraud = (combined & F_GOURAUD != 0).then(|| {
                let mut colors = [0u16; MAX_FACE_SIDES];
                for (color, &vertex) in colors.iter_mut().zip(&face.vertices[..sides]) {
                    let normal = rotated
                        .get(vertex as usize)
                        .map_or(0, |rotated| rotated.normal);
                    let normal = normals.get(normal as usize).copied().unwrap_or_default();
                    *color = u16::from(base.wrapping_add(light(&normal, combined))) << 8;
                }
                colors
            });
            faces.push(DrawFace {
                instance: entry.instance,
                face: index,
                flat,
                gouraud,
                sides: sides as u8,
            });
        }
        drawn.push(DrawnInstance {
            instance: entry.instance,
            r: entry.r,
            rotated,
            normals,
            pverts,
            faces,
        });
    }
    drawn
}

/// The draw list at whole state `n` from `poses`: every kept face of every
/// instance, in painter's order. No outcode culls (U2E spec §4.1).
pub fn draw_list(scene: &Scene, poses: &dyn PoseSource, n: u32, cfg: &DrawConfig) -> Vec<DrawFace> {
    draw_instances(scene, poses, n, cfg, false)
        .into_iter()
        .flat_map(|instance| instance.faces)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::poses::Stream;
    use crate::testdata;

    fn build() -> (Scene, Replay) {
        let scene = testdata::u2e_scene();
        let replay = Replay::new(&scene);
        (scene, replay)
    }

    fn instance_named(scene: &Scene, name: &[u8]) -> usize {
        scene
            .instances
            .iter()
            .position(|info| info.name == name)
            .unwrap_or_else(|| panic!("no instance {}", String::from_utf8_lossy(name)))
    }

    /// The sorted order at state `n` with the stream set.
    fn sorted(scene: &Scene, replay: &Replay, n: u32) -> Vec<order::Ordered> {
        let cam = replay.cam[n as usize];
        order_instances(
            &candidates(scene, &Stream(replay), n),
            &cam,
            OrderHacks::U2e,
            2 * n as i32,
        )
    }

    #[test]
    fn the_name_hack_forces_s01s_distance_only_in_its_window() {
        let (scene, replay) = build();
        let s01 = instance_named(&scene, b"\"s01\"");
        assert_eq!(s01, 28);
        let object = scene.object(s01).unwrap();
        let center = object.lists[0].center;
        for n in [900u32, 1_000, 1_100] {
            assert!(replay.on[n as usize][s01], "s01 is on at {n}");
            let entry = *sorted(&scene, &replay, n)
                .iter()
                .find(|entry| entry.instance == s01)
                .unwrap();
            let mut r = replay.r0[n as usize][s01];
            math::apply_matrix(&mut r, &replay.cam[n as usize]);
            let z = math::single_z(&object.vertices, center, &r);
            if n == 1_000 {
                assert_eq!(entry.distance, 1);
                assert_ne!(z, 1);
            } else {
                assert_eq!(entry.distance, z, "state {n}");
            }
        }

        // At 1000, s01 is drawn after every object farther than 1.
        let order = sorted(&scene, &replay, 1_000);
        let at = order.iter().position(|e| e.instance == s01).unwrap();
        assert!(order[..at].iter().all(|e| e.distance > 1));
        assert!(order[at + 1..].iter().all(|e| e.distance <= 1));

        // talot01 (1063–1072) and plushouse (1076–1082) still sort after it.
        for (name, states) in [
            (&b"\"talot01\""[..], 1_063..=1_072u32),
            (&b"\"plushouse\""[..], 1_076..=1_082),
        ] {
            let other = instance_named(&scene, name);
            for n in states {
                let order = sorted(&scene, &replay, n);
                let position = |i| order.iter().position(|e| e.instance == i);
                let (a, b) = (position(s01).unwrap(), position(other));
                assert!(
                    b.is_some_and(|b| b > a),
                    "{} after s01 at {n}",
                    String::from_utf8_lossy(name)
                );
            }
        }
    }
}
