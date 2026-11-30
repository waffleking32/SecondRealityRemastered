//! The painter's order and the face-list choice: `order_instances` with
//! U2E's name hacks or none, and `pick_list`.
//!
//! Adapted from the port's `bins/secondreality/src/parts/visu/mod.rs`
//! (`Driver::order_instances`, `pick_list`), which transliterate
//! `U2E.C:399-424` and `VISU.C:113-123`. U2A's city hacks are not here.

use sr_assets::visu::ObjectData;

use super::math::{Rotated, apply_matrix, single_z};
use crate::replay::Mat;

/// One instance the stream (or the extended set) has on, with its `r0`.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    pub instance: usize,
    pub object: &'a ObjectData,
    pub r0: Mat,
}

/// One entry of the sorted `order[]`: the instance, `r = cam ∘ r0` and its
/// sort distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ordered {
    pub instance: usize,
    pub r: Mat,
    pub distance: i32,
}

/// The part-specific distance overrides `order_instances` applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrderHacks {
    /// Every candidate at its `single_z` distance.
    None,
    /// U2E's (`U2E.C:405-416`): a quoted name starting `"_` at 1e9, and
    /// `s01` at 1 while `1800 < currframe < 2200`.
    U2e,
}

/// The distance `name[1] == '_'` forces (`U2E.C:408`).
pub const UNDERSCORE_DISTANCE: i32 = 1_000_000_000;

/// `order[]` (`U2E.C:399-424`): each candidate's `r` is `r0` after
/// `calc_applyrmatrix(r, &cam)`, its distance the `single_z` of its `ORD0`
/// centre vertex; with [`OrderHacks::U2e`], 1e9 for a quoted name starting
/// `"_`, and while `1800 < currframe < 2200` an `s01` gets distance 1. Then
/// a stable descending insertion sort. `candidates` are in instance order,
/// the camera excluded.
pub fn order_instances(
    candidates: &[Candidate<'_>],
    cam: &Mat,
    hacks: OrderHacks,
    currframe: i32,
) -> Vec<Ordered> {
    let u2e = hacks == OrderHacks::U2e;
    let mut order: Vec<Ordered> = candidates
        .iter()
        .map(|candidate| {
            let mut r = candidate.r0;
            apply_matrix(&mut r, cam);
            let object = candidate.object;
            let distance = if u2e && object.name.get(1) == Some(&b'_') {
                // The stored name keeps its opening quote.
                UNDERSCORE_DISTANCE
            } else {
                let center = object.lists.first().map_or(0, |list| list.center);
                if usize::from(center) < object.vertices.len() {
                    single_z(&object.vertices, center, &r)
                } else {
                    0
                }
            };
            Ordered {
                instance: candidate.instance,
                r,
                distance,
            }
        })
        .collect();

    if u2e && currframe > 900 * 2 && currframe < 1100 * 2 {
        // `U2E.C:410-416`: the quoted name's `s01`, after the `_` hack.
        for (entry, candidate) in order.iter_mut().zip(candidates) {
            if candidate.object.name.get(1..4) == Some(b"s01") {
                entry.distance = 1;
            }
        }
    }

    // `for(a=0..) { dis=...; for(b=a-1;b>=0 && dis>...;b--) ... }`: a stable
    // descending insertion sort.
    for a in 0..order.len() {
        let entry = order[a];
        let mut b = a;
        while b > 0 && entry.distance > order[b - 1].distance {
            order[b] = order[b - 1];
            b -= 1;
        }
        order[b] = entry;
    }
    order
}

/// The `pl[a]` choice (`VISU.C:113-123`): list 0 unless an `ORDE` list's
/// centre vertex has a smaller rotated z. List 0's own centre is only the
/// default and is never compared.
pub fn pick_list(object: &ObjectData, rotated: &[Rotated]) -> usize {
    let mut best = 0usize;
    let mut best_z = i32::MAX;
    for (index, list) in object.lists.iter().enumerate().skip(1) {
        let z = rotated
            .get(list.center as usize)
            .map_or(i32::MAX, |vertex| vertex.z);
        if z < best_z {
            best_z = z;
            best = index;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixed::math::UNIT;
    use sr_assets::visu::{FaceList, Normal, Vertex};

    fn identity() -> Mat {
        Mat {
            m: [UNIT, 0, 0, 0, UNIT, 0, 0, 0, UNIT],
            ..Default::default()
        }
    }

    /// One vertex and one `ORD0` list, enough for `single_z` and the order.
    fn plane_object_named(name: &[u8], z: i32) -> ObjectData {
        ObjectData {
            version: 0x100,
            name: name.to_vec(),
            vertices: vec![Vertex {
                x: 0,
                y: 0,
                z,
                normal: 0,
            }],
            normals: vec![Normal { x: 0, y: 0, z: 0 }],
            polys: Vec::new(),
            lists: vec![FaceList {
                center: 0,
                offsets: Vec::new(),
            }],
        }
    }

    fn plane_object(z: i32) -> ObjectData {
        plane_object_named(b"\"plane\"", z)
    }

    /// Instances 1.. with identity `r0`s and an identity camera.
    fn order(objects: &[ObjectData], currframe: i32) -> Vec<usize> {
        let candidates: Vec<Candidate> = objects
            .iter()
            .enumerate()
            .map(|(i, object)| Candidate {
                instance: i + 1,
                object,
                r0: identity(),
            })
            .collect();
        order_instances(&candidates, &identity(), OrderHacks::U2e, currframe)
            .iter()
            .map(|entry| entry.instance)
            .collect()
    }

    #[test]
    fn order_instances_sorts_by_descending_distance() {
        // single_z on the ORD0 centre vertex with an identity camera and
        // r0: the distances are the local z.
        assert_eq!(order(&[plane_object(100), plane_object(50)], 0), [1, 2]);
        assert_eq!(order(&[plane_object(10), plane_object(40)], 0), [2, 1]);
        // Equal distances keep their order (the comparison is strict).
        assert_eq!(order(&[plane_object(50), plane_object(50)], 0), [1, 2]);
        // Distances equal to the instance numbers sort descending.
        let objects: Vec<ObjectData> = (1..=14).map(plane_object).collect();
        assert_eq!(
            order(&objects, 0),
            [14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]
        );
    }

    #[test]
    fn order_instances_applies_the_camera() {
        // `r = cam ∘ r0`: the camera's z translation adds to the distance,
        // and the entry carries the applied matrix.
        let object = plane_object(10);
        let cam = Mat {
            z: 1_000,
            ..identity()
        };
        let ordered = order_instances(
            &[Candidate {
                instance: 3,
                object: &object,
                r0: identity(),
            }],
            &cam,
            OrderHacks::U2e,
            0,
        );
        assert_eq!(ordered.len(), 1);
        assert_eq!(ordered[0].instance, 3);
        assert_eq!(ordered[0].distance, 1_010);
        assert_eq!(ordered[0].r, cam);
    }

    #[test]
    fn pick_list_chooses_the_nearest_center_and_ignores_ord0_s_center() {
        let with_lists = |centers: &[u16]| ObjectData {
            lists: centers
                .iter()
                .map(|&center| FaceList {
                    center,
                    offsets: Vec::new(),
                })
                .collect(),
            ..plane_object(0)
        };
        let at_z = |z| Rotated {
            z,
            ..Default::default()
        };
        // ORD0's centre is never compared, so its -100 does not win.
        let rotated = [at_z(-100), at_z(5), at_z(40)];
        assert_eq!(pick_list(&with_lists(&[0, 1, 2]), &rotated), 1);
        // With no ORDE the default list 0.
        assert_eq!(pick_list(&with_lists(&[0]), &rotated), 0);
        // `bl < al` is strict: a tie keeps the first.
        let tied = [at_z(0), at_z(5), at_z(5)];
        assert_eq!(pick_list(&with_lists(&[0, 1, 2]), &tied), 1);
    }

    #[test]
    fn the_u2e_name_hacks_read_the_quoted_name() {
        // `"_p"` has `name[1] == b'_'`: distance 1e9 instead of its z.
        assert_eq!(
            order(&[plane_object_named(b"\"_p\"", 10), plane_object(100)], 0),
            [1, 2]
        );
        // `s01` is forced to 1 only strictly inside 1800 < currframe < 2200.
        let objects = [plane_object_named(b"\"s01\"", 100), plane_object(50)];
        assert_eq!(order(&objects, 1_800), [1, 2]);
        assert_eq!(order(&objects, 1_801), [2, 1]);
        assert_eq!(order(&objects, 2_199), [2, 1]);
        assert_eq!(order(&objects, 2_200), [1, 2]);
        // A short name must not be indexed past its end.
        assert_eq!(
            order(&[plane_object_named(b"\"", 10), plane_object(100)], 2_000),
            [2, 1]
        );
    }
}
