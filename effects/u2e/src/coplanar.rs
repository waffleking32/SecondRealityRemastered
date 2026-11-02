//! Smooth's coplanar layers: [`visu::coplanar`], and U2E's check of the
//! extended scene's near-coplanar faces.

pub use visu::coplanar::*;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extended::Extended;
    use crate::fixed::light::face_sides;
    use crate::replay::Replay;

    fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    /// One face's plane and its fan triangles in the plane's 2D basis.
    struct Planar {
        normal: [f64; 3],
        offset: f64,
        triangles: Vec<[[f64; 2]; 3]>,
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
        let scene = crate::scene::load().unwrap();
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
