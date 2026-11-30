//! Smooth's decals: faces the original paints over a larger face of the same
//! object that they do not quite lie on.
//!
//! The Sippi's underside is two large flat faces (a shallow V) with 65
//! lighter panels drawn after them in every list. The panels are not in the
//! underside's plane: tilted by about a degree, they sit up to ≈ 570 object
//! units outside it or inside it. The original's painter's order shows every
//! panel; smooth's depth test hides the ones inside the hull, about half of
//! them, and no coplanar layer (`visu::coplanar`, which pairs faces in one
//! plane) applies.
//!
//! Smooth therefore keeps each decal where the original draws it but gives
//! it the depth of its base's surface:
//!
//! - [`flattened`] is a copy of the scene in which each decal's vertices
//!   are moved along its base face's normal onto the base face's rendered
//!   surface (the fan triangle of the base under the vertex), then [`LIFT`]
//!   units out;
//! - [`depth_onto`] takes the frame's mesh from the original scene and the
//!   same mesh from the flattened one. Where a vertex moved, it intersects
//!   the camera ray through the original vertex with the flattened
//!   triangle's plane (the lifted base) and sets the vertex's coplanar
//!   layer, visu's relative depth nudge, so that its depth is that point's.
//!   Reversed-Z depth is linear in screen space over a plane, so the whole
//!   decal then has the lifted base's depth, and only a decal vertex behind
//!   that surface is moved (one already in front keeps its own depth, and so
//!   does one whose base is seen nearly edge-on, where the ray meets the
//!   plane far from the decal).
//!
//! Classic and the oracle keep the original's geometry and order.
//!
//! The cost (ruling UA-M3): a decal reaches only its base's surface plus
//! [`LIFT`] units, so it can overdraw only geometry within [`LIFT`] units in
//! front of the hull there.
//!
//! A face `f` is a decal of an earlier `ORD0` face `b` when their normals are
//! within [`DECAL_COS`], every vertex of `f` is within [`DECAL_DEPTH`] of
//! `b`'s plane and inside `b`'s outline (seen along `b`'s normal), and none
//! of `f`'s vertices belongs to a face that is not a decal.

use std::sync::Arc;

use sr_assets::visu::ObjectData;
use visu::coplanar::ord0;
use visu::fixed::light::face_sides;
use visu::mesh::Vertex;
use visu::objects::{LAYER_NUDGE, NEAR};
use visu::scene::Scene;

/// Decal and base normals agree within this cosine (about 3.6°).
pub const DECAL_COS: f64 = 0.998;
/// A decal's vertices lie within this many object units of its base's plane.
pub const DECAL_DEPTH: f64 = 1024.0;
/// How far out of the base's surface a flattened decal sits, in object units:
/// well above rounding to whole units (≤ 0.9) and far below anything visible
/// (the Sippi is ≈ 80,000 units long).
pub const LIFT: f64 = 8.0;

/// One decal: `face` drawn over `base`, both `polys` indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decal {
    pub face: usize,
    pub base: usize,
}

type V3 = [f64; 3];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn vertex(object: &ObjectData, i: u16) -> V3 {
    let v = &object.vertices[usize::from(i)];
    [v.x, v.y, v.z].map(f64::from)
}

/// `face`'s unit normal, if it has one.
fn normal(object: &ObjectData, face: usize) -> Option<V3> {
    let n = object
        .normals
        .get(usize::try_from(object.polys[face].normal).ok()?)?;
    let n = [n.x, n.y, n.z].map(f64::from);
    let length = dot(n, n).sqrt();
    (length > 0.0).then(|| n.map(|c| c / length))
}

/// `face`'s fan triangles (as the mesh draws them).
fn fan(object: &ObjectData, face: usize) -> Vec<[V3; 3]> {
    let poly = &object.polys[face];
    let points: Vec<V3> = poly.vertices[..face_sides(poly)]
        .iter()
        .map(|&i| vertex(object, i))
        .collect();
    (1..points.len().saturating_sub(1))
        .map(|k| [points[0], points[k], points[k + 1]])
        .collect()
}

/// Where the line `p + t·n` meets `tri`'s plane, if it passes inside `tri`
/// (within a unit): the `t` and the point.
fn hit(p: V3, n: V3, tri: &[V3; 3]) -> Option<(f64, V3)> {
    let plane = cross(sub(tri[1], tri[0]), sub(tri[2], tri[0]));
    let along = dot(plane, n);
    if along.abs() < 1e-9 {
        return None;
    }
    let t = dot(plane, sub(tri[0], p)) / along;
    let q = [p[0] + t * n[0], p[1] + t * n[1], p[2] + t * n[2]];
    // Inside: q is on the inner side of every edge (by at most a unit out).
    let unit = dot(plane, plane).sqrt();
    let inside = (0..3).all(|k| {
        let (a, b) = (tri[k], tri[(k + 1) % 3]);
        let edge = cross(sub(b, a), sub(q, a));
        dot(edge, plane) / unit / dot(sub(b, a), sub(b, a)).sqrt() >= -1.0
    });
    inside.then_some((t, q))
}

/// Where `p` lands on `base`'s rendered surface along its normal `n`: the
/// distance (positive outside) and the point.
fn onto(object: &ObjectData, base: usize, n: V3, p: V3) -> Option<(f64, V3)> {
    fan(object, base)
        .iter()
        .filter_map(|tri| hit(p, n, tri))
        .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
        .map(|(t, q)| (-t, q))
}

/// `object`'s decals, in `polys` order.
pub fn decals(object: &ObjectData) -> Vec<Decal> {
    let order = ord0(object);
    let mut found: Vec<Decal> = Vec::new();
    for (k, &face) in order.iter().enumerate() {
        let Some(nf) = normal(object, face) else {
            continue;
        };
        let poly = &object.polys[face];
        let points: Vec<V3> = poly.vertices[..face_sides(poly)]
            .iter()
            .map(|&i| vertex(object, i))
            .collect();
        if points.len() < 3 {
            continue;
        }
        let best = order[..k]
            .iter()
            .filter_map(|&base| {
                let nb = normal(object, base)?;
                if dot(nb, nf) < DECAL_COS {
                    return None;
                }
                let worst = points.iter().try_fold(0.0f64, |worst, &p| {
                    let (d, _) = onto(object, base, nb, p)?;
                    (d.abs() <= DECAL_DEPTH).then_some(worst.max(d.abs()))
                })?;
                Some((base, worst))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((base, _)) = best {
            found.push(Decal { face, base });
        }
    }
    // A decal keeps its vertices to itself and other decals on the same base.
    let base_of = |face: usize| found.iter().find(|d| d.face == face).map(|d| d.base);
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); object.vertices.len()];
    for (face, poly) in object.polys.iter().enumerate() {
        for &v in &poly.vertices[..face_sides(poly)] {
            users[usize::from(v)].push(face);
        }
    }
    let mut out: Vec<Decal> = found
        .iter()
        .copied()
        .filter(|d| {
            let poly = &object.polys[d.face];
            poly.vertices[..face_sides(poly)].iter().all(|&v| {
                users[usize::from(v)]
                    .iter()
                    .all(|&f| base_of(f) == Some(d.base))
            })
        })
        .collect();
    out.sort_by_key(|d| d.face);
    out
}

/// `object` with every decal's vertices on its base's surface, [`LIFT`] out.
pub fn flatten(object: &ObjectData) -> ObjectData {
    let mut out = object.clone();
    for d in decals(object) {
        let n = normal(object, d.base).expect("a decal's base has a normal");
        let poly = &object.polys[d.face];
        for &i in &poly.vertices[..face_sides(poly)] {
            let p = vertex(object, i);
            let (_, q) = onto(object, d.base, n, p).expect("a decal lies over its base");
            let v = &mut out.vertices[usize::from(i)];
            v.x = (q[0] + LIFT * n[0]).round() as i32;
            v.y = (q[1] + LIFT * n[1]).round() as i32;
            v.z = (q[2] + LIFT * n[2]).round() as i32;
        }
    }
    out
}

/// `scene` with every object [`flatten`]ed: smooth's geometry.
pub fn flattened(mut scene: Scene) -> Scene {
    for object in &mut scene.objects {
        *object = Arc::new(flatten(object));
    }
    scene
}

/// Coplanar layers per unit of relative depth: a vertex at camera Z with
/// layer L has reversed-Z depth `NEAR·(1 + L·LAYER_NUDGE) / Z` (visu's
/// [`NEAR`] and [`LAYER_NUDGE`]).
const LAYERS_PER_UNIT: f64 = 1.0 / LAYER_NUDGE;
/// The camera ray may meet the lifted base at most this many times the
/// vertex's own flattening distance away (a plane seen within ≈ 2.3° of
/// edge-on is left alone).
const REACH: f64 = 25.0;

/// Gives `mesh`'s decal vertices the depth of their lifted base (see the
/// module doc). `flat` is the same frame's mesh from the [`flattened`]
/// scene. Returns false, changing nothing, when the two meshes are not the
/// same faces in the same order (a facing or clipping decision that the
/// flattening changed), so the caller can draw `flat` instead.
pub fn depth_onto(mesh: &mut [Vertex], flat: &[Vertex]) -> bool {
    let aligned = mesh.len() == flat.len()
        && mesh
            .iter()
            .zip(flat)
            .all(|(a, b)| a.face == b.face && a.colour == b.colour);
    if !aligned {
        return false;
    }
    for (tri, ftri) in mesh
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(flat.as_chunks::<3>().0)
    {
        if tri.iter().zip(ftri).all(|(a, b)| a.pos == b.pos) {
            continue;
        }
        let f: [V3; 3] = std::array::from_fn(|k| ftri[k].pos.map(f64::from));
        let plane = cross(sub(f[1], f[0]), sub(f[2], f[0]));
        let c = dot(plane, f[0]);
        for (v, moved) in tri.iter_mut().zip(f) {
            let p = v.pos.map(f64::from);
            let along = dot(plane, p);
            if along.abs() < 1e-12 || p[2] <= 0.0 {
                continue;
            }
            let t = c / along;
            let hull_z = t * p[2];
            // Seen nearly edge-on the ray meets the base's plane far from the
            // decal: keep the vertex's own depth there.
            let hit = p.map(|x| x * t);
            let reach = dot(sub(hit, p), sub(hit, p)).sqrt();
            let offset = dot(sub(moved, p), sub(moved, p)).sqrt();
            if hull_z <= 0.0 || reach > REACH * offset {
                continue;
            }
            // NEAR·(1 + L·LAYER_NUDGE)/Z = NEAR/hull_z, kept on the near side of
            // the near plane (depth ≤ 1) and never behind the vertex's own.
            let wanted = (p[2] / hull_z - 1.0) * LAYERS_PER_UNIT;
            let limit = (p[2] / NEAR - 1.0) * LAYERS_PER_UNIT;
            let layer = wanted.ceil().min(limit.floor());
            if layer > f64::from(v.face[3]) {
                v.face[3] = layer as u32;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene::load;

    /// The Sippi's 65 panels (faces 10–74) are decals of the underside's two
    /// halves (faces 1 and 2); no other object has any.
    #[test]
    fn the_sippis_panels_are_its_decals() {
        let scene = load().unwrap();
        let sippi = scene.object(2).unwrap();
        let found = decals(sippi);
        assert_eq!(
            found.iter().map(|d| d.face).collect::<Vec<_>>(),
            (10..=74).collect::<Vec<_>>()
        );
        assert!(found.iter().all(|d| d.base == 1 || d.base == 2));
        for instance in [1, 3] {
            assert_eq!(decals(scene.object(instance).unwrap()), []);
        }
    }

    /// Flattened, every decal vertex sits LIFT (± rounding) outside its
    /// base's surface; the inside ones were up to hundreds of units in.
    #[test]
    fn flattened_decals_sit_on_their_base() {
        let scene = load().unwrap();
        let sippi = scene.object(2).unwrap();
        let flat = flatten(sippi);
        let mut deepest = 0.0f64;
        for d in decals(sippi) {
            let n = normal(sippi, d.base).unwrap();
            for &i in &sippi.polys[d.face].vertices[..4] {
                let (before, _) = onto(sippi, d.base, n, vertex(sippi, i)).unwrap();
                deepest = deepest.min(before);
                let (after, _) = onto(&flat, d.base, n, vertex(&flat, i)).unwrap();
                assert!((after - LIFT).abs() < 1.0, "face {}: {after}", d.face);
            }
        }
        assert!(deepest < -400.0, "the deepest panel vertex was {deepest}");
        // Only decal vertices move.
        let moved: Vec<usize> = (0..sippi.vertices.len())
            .filter(|&i| sippi.vertices[i] != flat.vertices[i])
            .collect();
        let decal_vertices: std::collections::BTreeSet<usize> = decals(sippi)
            .iter()
            .flat_map(|d| {
                sippi.polys[d.face].vertices[..4]
                    .iter()
                    .map(|&v| usize::from(v))
            })
            .collect();
        assert!(moved.iter().all(|i| decal_vertices.contains(i)));
    }

    /// Over the whole flight, at every quarter state, the original and the
    /// flattened meshes are the same faces (so smooth never falls back to
    /// the flattened geometry), and the decal nudge stays where f32 holds
    /// whole numbers exactly.
    #[test]
    fn the_meshes_align_over_the_flight() {
        use visu::coplanar::Layers;
        use visu::fixed::{DrawConfig, OrderHacks};
        let tl = crate::timeline::Timeline::new();
        let flat = flattened(load().unwrap());
        let (layers, flat_layers) = (Layers::new(tl.scene()), Layers::new(&flat));
        let mut nudged = 0;
        for k in 0..503 * 4 {
            let s = f64::from(k) / 4.0;
            let n = s as u32;
            let cfg = DrawConfig::at(tl.replay(), n, OrderHacks::None);
            let mut mesh = visu::mesh::build(tl.scene(), tl.poses(), s, n, &cfg, &layers);
            let other = visu::mesh::build(&flat, tl.poses(), s, n, &cfg, &flat_layers);
            let before: Vec<u32> = mesh.iter().map(|v| v.face[3]).collect();
            assert!(depth_onto(&mut mesh, &other), "s {s}");
            // A raised vertex stays on the near side of the near plane.
            for (v, &layer) in mesh.iter().zip(&before) {
                if v.face[3] != layer {
                    let depth =
                        NEAR * (1.0 + f64::from(v.face[3]) * LAYER_NUDGE) / f64::from(v.pos[2]);
                    assert!(depth <= 1.0, "s {s}: depth {depth} at {:?}", v.pos);
                }
            }
            let top = mesh.iter().map(|v| v.face[3]).max().unwrap_or(0);
            assert!(top < 1 << 24, "s {s}: layer {top}");
            nudged += usize::from(top > 15);
        }
        // The Sippi's underside faces the camera for most of its flight.
        assert!(nudged > 300, "{nudged} quarter states nudge a decal");
    }
}
