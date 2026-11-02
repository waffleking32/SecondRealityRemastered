//! The object mesh one frame draws (spec §4.5, §4.8): the faces of the
//! integer pipeline's draw list at ⌊s⌋, in its painter's order, placed at the
//! interpolated float poses at s, culled by their float facing at s, and
//! fan-triangulated into camera-space vertices.

use sr_assets::visu::ObjectData;

use crate::extended::{Extended, Pose, Set};
use crate::fixed::light::{F_2SIDE, F_SHADE8, F_SHADE16, F_SHADE32, poly_flags};
use crate::fixed::{F_DEFAULT, draw_list};
use crate::timeline::{CameraPose, Timeline, U2eState};

/// `newlight` (`ADRAW.ASM:46-72`) in 1.14 units, fixed in camera space.
pub const LIGHT: [f64; 3] = [12118.0, 10603.0, 3030.0];

/// One corner of a drawn triangle.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    /// Camera space (X right, Y down, Z forward).
    pub pos: [f32; 3],
    /// Classic's 8.8 colour index: `flat << 8` on a flat face, the
    /// pipeline's per-vertex `(base + light) << 8` on a Gouraud face.
    pub colour: f32,
    /// The rotated normal in 1.14 units, not renormalised: the face's on a
    /// flat face, the vertex's on a Gouraud face (for smooth).
    pub normal: [f32; 3],
    /// `[base, ramp end, flags, layer]`: the palette base (the face's
    /// colour byte), the last ramp offset the face may read (7, 15 or 30 by
    /// its shade bits, 1 with none), the combined polygon flags
    /// ([`poly_flags`], `F_GOURAUD` marks a Gouraud face) and smooth's
    /// coplanar layer, `16 · object layer + face layer`
    /// ([`crate::coplanar::Layers::of`]; classic ignores it).
    pub face: [u32; 4],
    /// Smooth's continuous flat shade, `clamp(b / 2^k, 1, 30)` with
    /// `b = 128 + n·L / 2²¹` (spec §4.6); 1 with no shade bits.
    pub flat_shade: f32,
}

/// The last ramp offset a face with combined `flags` reads.
pub fn ramp_end(flags: u16) -> u32 {
    match flags & F_SHADE32 {
        F_SHADE8 => 7,
        F_SHADE16 => 15,
        F_SHADE32 => 30,
        _ => 1,
    }
}

/// The original's light in float (spec §4.6): the shade for rotated normal
/// `n` (1.14 units) under combined `flags`.
pub fn shade(n: [f64; 3], flags: u16) -> f64 {
    let bits = flags & F_SHADE32;
    if bits == 0 {
        return 1.0;
    }
    let dot: f64 = (0..3).map(|i| n[i] * LIGHT[i]).sum();
    let b = (128.0 + dot / 2_097_152.0).clamp(0.0, 255.0);
    let shift = 6 - i32::from(bits >> 10);
    (b / 2f64.powi(shift)).clamp(1.0, 30.0)
}

/// An instance's object-to-camera transform: `camera = a·v + b`.
struct Placed {
    a: [f64; 9],
    b: [f64; 3],
}

impl Placed {
    /// `R·(M0·v + t0 − p)` (spec §4.3), with `M0` the pose's matrix, already
    /// divided by 16384 (1.0 = unit).
    fn new(camera: &CameraPose, pose: &Pose) -> Placed {
        let r = &camera.r;
        let m = &pose.m;
        let a = std::array::from_fn(|k| {
            let (i, j) = (k / 3, k % 3);
            (0..3).map(|l| r[i * 3 + l] * m[l * 3 + j]).sum()
        });
        let d: [f64; 3] = std::array::from_fn(|l| pose.t[l] - camera.p[l]);
        let b = std::array::from_fn(|i| (0..3).map(|l| r[i * 3 + l] * d[l]).sum());
        Placed { a, b }
    }

    fn point(&self, v: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| (0..3).map(|j| self.a[i * 3 + j] * v[j]).sum::<f64>() + self.b[i])
    }

    /// A 1.14 normal rotated by the same matrix, as `calc_nrotate` does.
    fn normal(&self, n: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|i| (0..3).map(|j| self.a[i * 3 + j] * n[j]).sum())
    }
}

/// The float pose of `instance` at `s` in `set`.
fn pose(ext: &Extended, instance: usize, s: f64, set: Set) -> Option<Pose> {
    match set {
        Set::Stream => ext.stream_pose(instance, s),
        Set::Extended => ext.pose(instance, s),
    }
}

/// The frame's triangles (spec §4.5): the draw list of `state.whole` over
/// `set`, in its order, at the float poses at `state.s`; a face whose float
/// facing at s is a back face (`normal · first vertex ≥ 0`, unless
/// `F_2SIDE`) is dropped; every polygon is fan-triangulated.
pub fn build(tl: &Timeline, state: &U2eState, set: Set) -> Vec<Vertex> {
    let (scene, ext) = (tl.scene(), tl.extended());
    let mut placed: Vec<Option<Option<Placed>>> =
        (0..scene.instances.len()).map(|_| None).collect();
    let mut out = Vec::new();
    for face in draw_list(scene, ext, state.whole, set) {
        let Some(object) = scene.object(face.instance) else {
            continue;
        };
        let slot = placed[face.instance].get_or_insert_with(|| {
            pose(ext, face.instance, state.s, set).map(|p| Placed::new(&state.camera, &p))
        });
        let Some(place) = slot.as_ref() else {
            continue;
        };
        let layer = tl.layers().of(face.instance, face.face);
        push_face(&mut out, object, place, &face, layer);
    }
    out
}

fn push_face(
    out: &mut Vec<Vertex>,
    object: &ObjectData,
    place: &Placed,
    face: &crate::fixed::DrawFace,
    layer: u32,
) {
    let poly = &object.polys[face.face];
    let sides = usize::from(face.sides);
    if sides < 3 {
        return;
    }
    let flags = poly_flags(poly.flags, F_DEFAULT);
    let normal_of = |index: i64| {
        usize::try_from(index)
            .ok()
            .and_then(|i| object.normals.get(i))
            .map_or([0.0; 3], |n| place.normal([n.x, n.y, n.z].map(f64::from)))
    };
    let mut corners = Vec::with_capacity(sides);
    for &index in &poly.vertices[..sides] {
        let Some(v) = object.vertices.get(usize::from(index)) else {
            return;
        };
        corners.push((place.point([v.x, v.y, v.z].map(f64::from)), v.normal));
    }
    let face_normal = normal_of(i64::from(poly.normal));
    if flags & F_2SIDE == 0 {
        let first = corners[0].0;
        let dot: f64 = (0..3).map(|i| face_normal[i] * first[i]).sum();
        if dot >= 0.0 {
            return;
        }
    }
    let words = [
        u32::from(poly.color as u8),
        ramp_end(flags),
        u32::from(flags),
        layer,
    ];
    let flat_shade = shade(face_normal, flags) as f32;
    let vertex = |k: usize| {
        let (pos, normal_index) = corners[k];
        let (colour, normal) = match &face.gouraud {
            Some(colours) => (f32::from(colours[k]), normal_of(i64::from(normal_index))),
            None => (f32::from(u16::from(face.flat) << 8), face_normal),
        };
        Vertex {
            pos: pos.map(|c| c as f32),
            colour,
            normal: normal.map(|c| c as f32),
            face: words,
            flat_shade,
        }
    };
    for k in 1..sides - 1 {
        out.extend([vertex(0), vertex(k), vertex(k + 1)]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixed::light::{F_GOURAUD, light};
    use crate::fixed::math::RotatedNormal;
    use srr_core::Style;

    #[test]
    fn the_vertex_is_48_bytes_without_padding() {
        assert_eq!(std::mem::size_of::<Vertex>(), 48);
    }

    #[test]
    fn the_float_shade_brackets_the_integer_light() {
        for flags in [0, F_SHADE8, F_SHADE16, F_SHADE32] {
            for n in [
                [16384, 0, 0],
                [0, -16384, 0],
                [9000, 9000, 9000],
                [0, 0, 16384],
            ] {
                let int = light(
                    &RotatedNormal {
                        x: n[0],
                        y: n[1],
                        z: n[2],
                    },
                    flags,
                );
                let float = shade(n.map(f64::from), flags);
                assert!(
                    float >= f64::from(int) - 1e-9 && float < f64::from(int) + 1.0 + 1e-9,
                    "{flags:#x} {n:?}: {int} vs {float}"
                );
            }
        }
    }

    #[test]
    fn the_mesh_follows_the_draw_list_at_whole_states() {
        let tl = Timeline::new();
        for s in [1u32, 451, 1_000, 1_801] {
            let state = tl.at(280.0 + 2.0 * f64::from(s), Style::Classic);
            assert_eq!(state.whole, s);
            let mesh = build(&tl, &state, Set::Stream);
            assert!(!mesh.is_empty(), "state {s}");
            assert_eq!(mesh.len() % 3, 0);
            let list = draw_list(tl.scene(), tl.extended(), s, Set::Stream);
            // Every flat colour on the mesh comes from the list, and
            // Gouraud faces carry their per-vertex colours.
            for v in &mesh {
                let gouraud = v.face[2] & u32::from(F_GOURAUD) != 0;
                if !gouraud {
                    let index = (v.colour / 256.0) as u8;
                    assert!(list.iter().any(|f| f.gouraud.is_none() && f.flat == index));
                }
                assert!(v.pos.iter().all(|c| c.is_finite()));
            }
            // Extended draws at least as much as the stream.
            assert!(build(&tl, &state, Set::Extended).len() >= mesh.len());
        }
    }
}
