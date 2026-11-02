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
//! This is an approximation: the original draws the list `pick_list` chose,
//! one of up to nine per object, and that list may order a coplanar pair
//! differently from `ORD0` (`coplanar_order_agrees_with_the_picked_lists`
//! records the cases).

use sr_assets::visu::ObjectData;

use crate::fixed::light::face_sides;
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
struct Planar {
    normal: [f64; 3],
    offset: f64,
    triangles: Vec<[[f64; 2]; 3]>,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn planar(object: &ObjectData, face: usize) -> Option<Planar> {
    let poly = &object.polys[face];
    let n = object.normals.get(usize::try_from(poly.normal).ok()?)?;
    let n = [n.x, n.y, n.z].map(f64::from);
    let length = dot(n, n).sqrt();
    if length == 0.0 {
        return None;
    }
    let normal = n.map(|c| c / length);
    let sides = face_sides(poly);
    let points: Vec<[f64; 3]> = poly.vertices[..sides]
        .iter()
        .map(|&v| {
            object
                .vertices
                .get(usize::from(v))
                .map(|v| [v.x, v.y, v.z].map(f64::from))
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

/// Whether two triangles' interiors overlap by more than [`OVERLAP_MARGIN`]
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
    let d: f64 = (0..3)
        .map(|k| (a.normal[k] - b.normal[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    if d > NORMAL_TOLERANCE || (a.offset - b.offset).abs() > OFFSET_TOLERANCE {
        return false;
    }
    a.triangles
        .iter()
        .any(|ta| b.triangles.iter().any(|tb| triangles_overlap(ta, tb)))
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
    let planes: Vec<Option<Planar>> = order.iter().map(|&f| planar(object, f)).collect();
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
    use crate::extended::{Extended, Set};
    use crate::fixed::draw_instances;
    use crate::fixed::order::pick_list;
    use crate::replay::Replay;
    use sr_assets::visu::{Face, FaceList, Normal, Vertex};

    fn instance_named(scene: &Scene, name: &[u8]) -> usize {
        scene
            .instances
            .iter()
            .position(|info| info.name == name)
            .unwrap()
    }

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

    /// Spec §4.6 names `kulmatalot` as an object with overlapping coplanar
    /// faces; it is not one. Its 24 faces form four disjoint boxes: the roofs
    /// (one colour 16, three colour 96) share the plane z = 6752 and two
    /// walls share y = −33500, 8,000 units apart, so no face overlaps another
    /// in its plane. No object of the scene has such a pair (measured), so
    /// every face layer is 0; the plan's "kulmatalot has a face with layer ≥
    /// 1" holds only without the overlap condition (ruling candidate, Task 5
    /// report).
    #[test]
    fn coplanar_layers_follow_the_list_order() {
        let scene = Scene::load().unwrap();
        let kulmatalot = scene
            .object(instance_named(&scene, b"\"kulmatalot\""))
            .unwrap();
        let order = ord0(kulmatalot);
        let planes: Vec<Planar> = order
            .iter()
            .map(|&f| planar(kulmatalot, f).unwrap())
            .collect();
        let coplanar = (0..planes.len())
            .flat_map(|b| (0..b).map(move |a| (a, b)))
            .filter(|&(a, b)| {
                let (pa, pb) = (&planes[a], &planes[b]);
                dot(pa.normal, pb.normal) > 1.0 - 1e-9 && (pa.offset - pb.offset).abs() < 1.0
            })
            .count();
        assert_eq!(coplanar, 13, "kulmatalot's coplanar pairs");
        assert!(layers(kulmatalot).iter().all(|&l| l == 0));
        let building08 = scene
            .object(instance_named(&scene, b"\"Building08\""))
            .unwrap();
        assert!(layers(building08).iter().all(|&l| l == 0));
        for object in &scene.objects {
            assert_eq!(
                pairs(object),
                vec![],
                "{}",
                String::from_utf8_lossy(&object.name)
            );
        }
    }

    #[test]
    fn the_underscore_instances_get_object_layers_in_instance_order() {
        let scene = Scene::load().unwrap();
        let l = Layers::new(&scene);
        let under: Vec<usize> = (0..scene.instances.len())
            .filter(|&i| scene.instances[i].name.get(1) == Some(&b'_'))
            .collect();
        assert_eq!(under.len(), 9);
        for (k, &i) in under.iter().enumerate() {
            assert_eq!(l.object(i), k as u8);
            assert_eq!(l.of(i, 0), 16 * k as u32);
        }
        assert_eq!(l.object(instance_named(&scene, b"\"s01\"")), 0);
    }

    /// The pairs (object, earlier face, later face) whose `ORD0` order the
    /// picked list reverses at states 300, 800, 1000 and 1400 over the stream
    /// set: the layers' known approximations. None, because the scene has no
    /// overlapping coplanar pair ([`coplanar_layers_follow_the_list_order`]).
    const REVERSED: &[(&str, usize, usize)] = &[];

    #[test]
    fn coplanar_order_agrees_with_the_picked_lists() {
        let scene = Scene::load().unwrap();
        let ext = Extended::new(&Replay::new(&scene));
        let mut reversed: Vec<(String, usize, usize)> = Vec::new();
        let mut drawn_objects = 0;
        for n in [300u32, 800, 1_000, 1_400] {
            for drawn in draw_instances(&scene, &ext, n, Set::Stream, None) {
                drawn_objects += 1;
                let object = scene.object(drawn.instance).unwrap();
                let list = &object.lists[pick_list(object, &drawn.rotated)];
                let position = |face: usize| {
                    let offset = object.polys[face].offset;
                    list.offsets.iter().position(|&o| o == offset)
                };
                for (a, b) in pairs(object) {
                    if let (Some(pa), Some(pb)) = (position(a), position(b))
                        && pa > pb
                    {
                        let name = String::from_utf8_lossy(&object.name).into_owned();
                        if !reversed.contains(&(name.clone(), a, b)) {
                            reversed.push((name, a, b));
                        }
                    }
                }
            }
        }
        // 36 instances drawn over the four states.
        assert!(drawn_objects >= 30, "{drawn_objects}");
        let known: Vec<(String, usize, usize)> = REVERSED
            .iter()
            .map(|&(n, a, b)| (n.to_owned(), a, b))
            .collect();
        assert_eq!(reversed, known, "pairs the picked lists reverse");
    }

    /// Between instances, in world space at the extended poses of states
    /// 300, 800, 1000 and 1400: every pair of faces that overlap in nearly
    /// one plane (normals within 1e-2, offsets within 20 units) is at least
    /// 3 units apart, so depth separates them (at Z = 100,000, 3 units is
    /// 3e-5 of the depth, about 250 float steps). Measured, all horizontal
    /// with the later instance above: `puistotie` 8 units over
    /// `_platform0`'s face 4, and `katdetai03`'s two decals 3 and 13 units
    /// over `talokoe`'s roof (10 apart from each other).
    #[test]
    fn near_coplanar_faces_between_instances_are_apart() {
        let scene = Scene::load().unwrap();
        let ext = Extended::new(&Replay::new(&scene));
        for s in [300.0, 800.0, 1_000.0, 1_400.0] {
            let mut world: Vec<(usize, Planar)> = Vec::new();
            for instance in 1..scene.instances.len() {
                let (Some(object), Some(pose)) = (scene.object(instance), ext.pose(instance, s))
                else {
                    continue;
                };
                let place = |v: [f64; 3]| -> [f64; 3] {
                    std::array::from_fn(|i| {
                        (0..3).map(|j| pose.m[i * 3 + j] * v[j]).sum::<f64>() + pose.t[i]
                    })
                };
                for poly in &object.polys {
                    let n = object.normals[poly.normal as usize];
                    let n = [n.x, n.y, n.z].map(f64::from);
                    let wn: [f64; 3] =
                        std::array::from_fn(|i| (0..3).map(|j| pose.m[i * 3 + j] * n[j]).sum());
                    let length = dot(wn, wn).sqrt();
                    let wn = wn.map(|c| c / length);
                    let points: Vec<[f64; 3]> = poly.vertices[..face_sides(poly)]
                        .iter()
                        .map(|&v| {
                            let v = object.vertices[usize::from(v)];
                            place([v.x, v.y, v.z].map(f64::from))
                        })
                        .collect();
                    let axis = (0..3)
                        .max_by(|&a, &b| wn[a].abs().total_cmp(&wn[b].abs()))
                        .unwrap();
                    let (i, j) = ((axis + 1) % 3, (axis + 2) % 3);
                    let flat: Vec<[f64; 2]> = points.iter().map(|p| [p[i], p[j]]).collect();
                    let triangles = (1..flat.len() - 1)
                        .map(|k| [flat[0], flat[k], flat[k + 1]])
                        .collect();
                    world.push((
                        instance,
                        Planar {
                            normal: wn,
                            offset: dot(wn, points[0]),
                            triangles,
                        },
                    ));
                }
            }
            for b in 0..world.len() {
                for a in 0..b {
                    let ((ia, pa), (ib, pb)) = (&world[a], &world[b]);
                    let dn: f64 = (0..3)
                        .map(|k| (pa.normal[k] - pb.normal[k]).powi(2))
                        .sum::<f64>()
                        .sqrt();
                    let gap = (pa.offset - pb.offset).abs();
                    if dn <= 1e-2
                        && gap <= 20.0
                        && pa
                            .triangles
                            .iter()
                            .any(|ta| pb.triangles.iter().any(|tb| triangles_overlap(ta, tb)))
                    {
                        assert!(
                            gap >= 3.0,
                            "state {s}: instances {ia} and {ib}, {gap} apart"
                        );
                    }
                }
            }
        }
    }
}
