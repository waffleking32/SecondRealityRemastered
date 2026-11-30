//! Smooth's coplanar layers (spec §4.6): the order the original's lists give
//! overlapping faces in one plane, as a depth nudge.
//!
//! Smooth draws with a depth buffer, so faces that lie in the same plane and
//! overlap would z-fight. The original resolves them by list order: the later
//! face is painted over the earlier one. Each face gets a layer that is
//! higher than every earlier `ORD0` face it overlaps in its plane, and the
//! nine `_` instances (always drawn first, in instance order, by the stable
//! sort at distance 1e9) get object layers 0–8.
//!
//! The face layers are a safeguard: no object of U2E's or U2A's scene has an
//! overlapping coplanar pair, so every shipped face layer is 0 and only the
//! object layers nudge. Were there one, the layers would be an
//! approximation: the original draws the list `pick_list` chose, one of up
//! to nine per object, which may order the pair differently from `ORD0`.

use sr_assets::visu::ObjectData;

use crate::fixed::light::face_sides;
use crate::poses::Pose;
use crate::rotation::dot;
use crate::scene::Scene;

/// Normals within this (Euclidean, after normalising) share a direction.
pub const NORMAL_TOLERANCE: f64 = 1e-3;
/// Plane offsets within this many object units share a plane.
pub const OFFSET_TOLERANCE: f64 = 2.0;
/// Two polygons overlap when their interiors do by more than this many units
/// along every separating axis (touching edges do not count).
const OVERLAP_MARGIN: f64 = 0.5;
/// The largest face layer: 16 face layers per object layer.
pub const MAX_FACE_LAYER: u8 = 15;

/// One face's plane and its fan triangles in the plane's 2D basis.
pub struct Planar {
    /// The unit normal.
    pub normal: [f64; 3],
    /// The plane's offset along the normal.
    pub offset: f64,
    triangles: Vec<[[f64; 2]; 3]>,
}

impl Planar {
    /// Whether the two faces' interiors overlap in the plane (by more than
    /// `OVERLAP_MARGIN`), whatever their planes.
    pub fn overlaps(&self, other: &Planar) -> bool {
        self.triangles
            .iter()
            .any(|ta| other.triangles.iter().any(|tb| triangles_overlap(ta, tb)))
    }

    /// The Euclidean distance between the two unit normals.
    pub fn normal_distance(&self, other: &Planar) -> f64 {
        (0..3)
            .map(|k| (self.normal[k] - other.normal[k]).powi(2))
            .sum::<f64>()
            .sqrt()
    }
}

/// `face`'s normal as stored (1.14 units), if it has one.
fn face_normal(object: &ObjectData, face: usize) -> Option<[f64; 3]> {
    let n = object
        .normals
        .get(usize::try_from(object.polys[face].normal).ok()?)?;
    Some([n.x, n.y, n.z].map(f64::from))
}

/// `n` scaled to unit length; `None` for the zero vector.
fn normalised(n: [f64; 3]) -> Option<[f64; 3]> {
    let length = dot(n, n).sqrt();
    (length > 0.0).then(|| n.map(|c| c / length))
}

/// `face`'s unit normal in object space, if it has one.
pub fn unit_normal(object: &ObjectData, face: usize) -> Option<[f64; 3]> {
    normalised(face_normal(object, face)?)
}

/// `object`'s `face` as a [`Planar`], in object space or, with `pose`, in
/// world space; `None` for a face with no normal or fewer than three sides.
pub fn planar(object: &ObjectData, face: usize, pose: Option<&Pose>) -> Option<Planar> {
    let place = |v: [f64; 3]| pose.map_or(v, |pose| pose.apply(v));
    let poly = &object.polys[face];
    let n = face_normal(object, face)?;
    let normal = normalised(pose.map_or(n, |pose| pose.rotate(n)))?;
    let sides = face_sides(poly);
    let points: Vec<[f64; 3]> = poly.vertices[..sides]
        .iter()
        .map(|&v| {
            object
                .vertices
                .get(usize::from(v))
                .map(|v| place([v.x, v.y, v.z].map(f64::from)))
        })
        .collect::<Option<_>>()?;
    if points.len() < 3 {
        return None;
    }
    // A 2D basis in the plane: drop the normal's dominant axis.
    let axis = (0..3)
        .max_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs()))
        .unwrap_or(2);
    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
    let flat: Vec<[f64; 2]> = points.iter().map(|p| [p[i], p[j]]).collect();
    let triangles = (1..flat.len() - 1)
        .map(|k| [flat[0], flat[k], flat[k + 1]])
        .collect();
    Some(Planar {
        normal,
        offset: dot(normal, points[0]),
        triangles,
    })
}

/// Whether two triangles' interiors overlap by more than `OVERLAP_MARGIN`
/// (separating axes over both triangles' edges).
fn triangles_overlap(a: &[[f64; 2]; 3], b: &[[f64; 2]; 3]) -> bool {
    for tri in [a, b] {
        for k in 0..3 {
            let (p, q) = (tri[k], tri[(k + 1) % 3]);
            let edge = [q[0] - p[0], q[1] - p[1]];
            let length = (edge[0] * edge[0] + edge[1] * edge[1]).sqrt();
            if length == 0.0 {
                continue;
            }
            let axis = [-edge[1] / length, edge[0] / length];
            let span = |t: &[[f64; 2]; 3]| {
                t.iter()
                    .map(|v| v[0] * axis[0] + v[1] * axis[1])
                    .fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
            };
            let ((a0, a1), (b0, b1)) = (span(a), span(b));
            if a1.min(b1) - a0.max(b0) <= OVERLAP_MARGIN {
                return false;
            }
        }
    }
    true
}

fn overlap(a: &Planar, b: &Planar) -> bool {
    a.normal_distance(b) <= NORMAL_TOLERANCE
        && (a.offset - b.offset).abs() <= OFFSET_TOLERANCE
        && a.overlaps(b)
}

/// The `polys` indices of `object`'s `ORD0` list, in order.
pub fn ord0(object: &ObjectData) -> Vec<usize> {
    object.lists.first().map_or_else(Vec::new, |list| {
        list.offsets
            .iter()
            .filter_map(|&offset| object.polys.iter().position(|f| f.offset == offset))
            .collect()
    })
}

/// Every pair `(earlier, later)` of `polys` indices, in `ORD0` order, that
/// lies in one plane (normals within [`NORMAL_TOLERANCE`], offsets within
/// [`OFFSET_TOLERANCE`]) and overlaps.
pub fn pairs(object: &ObjectData) -> Vec<(usize, usize)> {
    let order = ord0(object);
    let planes: Vec<Option<Planar>> = order.iter().map(|&f| planar(object, f, None)).collect();
    let mut out = Vec::new();
    for later in 0..order.len() {
        let Some(b) = &planes[later] else { continue };
        for earlier in 0..later {
            if let Some(a) = &planes[earlier]
                && overlap(a, b)
            {
                out.push((order[earlier], order[later]));
            }
        }
    }
    out
}

/// Each face's coplanar layer, indexed like `object.polys`: one more than
/// the highest layer among the earlier `ORD0` faces it overlaps in its plane
/// (so every overlapping pair keeps its order), at most [`MAX_FACE_LAYER`];
/// 0 for a face with none, or not in `ORD0`.
pub fn layers(object: &ObjectData) -> Vec<u8> {
    let mut layer = vec![0u8; object.polys.len()];
    // `pairs` lists each later face's pairs after every earlier face's.
    for (earlier, later) in pairs(object) {
        layer[later] = layer[later].max((layer[earlier] + 1).min(MAX_FACE_LAYER));
    }
    layer
}

/// The scene's layers, built once: per object its face layers, per instance
/// its object layer.
#[derive(Clone, Debug)]
pub struct Layers {
    faces: Vec<Vec<u8>>,
    instances: Vec<(usize, u8)>,
}

impl Layers {
    pub fn new(scene: &Scene) -> Layers {
        let faces = scene.objects.iter().map(|o| layers(o)).collect();
        let mut underscore = 0u8;
        let instances = scene
            .instances
            .iter()
            .map(|info| {
                let layer = if info.name.get(1) == Some(&b'_') {
                    underscore += 1;
                    underscore - 1
                } else {
                    0
                };
                (info.object, layer)
            })
            .collect();
        Layers { faces, instances }
    }

    /// The object layer of `instance`: 0–8 for the `_` instances in instance
    /// order, 0 for every other.
    pub fn object(&self, instance: usize) -> u8 {
        self.instances.get(instance).map_or(0, |i| i.1)
    }

    /// `16 · object layer + face layer` (spec §4.6).
    pub fn of(&self, instance: usize, face: usize) -> u32 {
        let face_layer = self
            .instances
            .get(instance)
            .and_then(|&(object, _)| self.faces.get(object))
            .and_then(|faces| faces.get(face))
            .copied()
            .unwrap_or(0);
        16 * u32::from(self.object(instance)) + u32::from(face_layer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sr_assets::visu::{Face, FaceList, Normal, Vertex};

    /// Two squares in the plane z = 0, the second shifted by `dx`, in `ORD0`
    /// order.
    fn two_squares(dx: i32) -> ObjectData {
        let square = |x0: i32| {
            [(0, 0), (100, 0), (100, 100), (0, 100)].map(|(x, y)| Vertex {
                x: x0 + x,
                y,
                z: 0,
                normal: 0,
            })
        };
        let face = |first: u16, offset: u16| Face {
            sides: 4,
            flags: 0,
            color: 16,
            normal: 0,
            vertices: (first..first + 4).collect(),
            offset,
        };
        ObjectData {
            version: 0x0100,
            name: b"\"test\"".to_vec(),
            vertices: [square(0), square(dx)].concat(),
            normals: vec![Normal {
                x: 0,
                y: 0,
                z: 16384,
            }],
            polys: vec![face(0, 0), face(4, 20)],
            lists: vec![FaceList {
                center: 0,
                offsets: vec![20, 0],
            }],
        }
    }

    #[test]
    fn an_overlapping_coplanar_pair_takes_the_later_layer() {
        // ORD0 draws face 1 first, then face 0 over it.
        assert_eq!(layers(&two_squares(50)), vec![1, 0]);
        assert_eq!(pairs(&two_squares(50)), vec![(1, 0)]);
        // Touching or apart: no layer.
        assert_eq!(layers(&two_squares(100)), vec![0, 0]);
        assert_eq!(layers(&two_squares(300)), vec![0, 0]);
    }
}
