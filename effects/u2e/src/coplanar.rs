//! U2E's check of the extended scene's near-coplanar faces, which smooth's
//! coplanar layers ([`visu::coplanar`]) do not separate.

use visu::coplanar::{Planar, planar};
use visu::replay::Replay;

use crate::extended::Extended;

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
    let ext = Extended::new(Replay::new(&scene));
    let mut close = 0;
    for s in [300.0, 800.0, 1_000.0, 1_400.0] {
        let mut world: Vec<(usize, Planar)> = Vec::new();
        for instance in 1..scene.instances.len() {
            let (Some(object), Some(pose)) = (scene.object(instance), ext.pose(instance, s)) else {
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
                let dn: f64 = (0..3)
                    .map(|k| (pa.normal[k] - pb.normal[k]).powi(2))
                    .sum::<f64>()
                    .sqrt();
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
