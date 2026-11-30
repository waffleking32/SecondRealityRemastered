//! U2E's frame mesh: [`visu::mesh::build`] at a [`U2eState`] over a [`Set`],
//! with U2E's order hacks.

use visu::fixed::{DrawConfig, OrderHacks};
use visu::mesh::Vertex;

use crate::extended::{Set, with_source};
use crate::timeline::{Timeline, U2eState};

/// The frame's triangles (spec §4.5): the draw list of `state.whole` over
/// `set`, in its order, at the float poses at `state.s`
/// ([`visu::mesh::build`]).
pub fn build(tl: &Timeline, state: &U2eState, set: Set) -> Vec<Vertex> {
    let cfg = DrawConfig::at(tl.replay(), state.whole, OrderHacks::U2e);
    with_source(tl.extended(), set, |poses| {
        visu::mesh::build(tl.scene(), poses, state.s, state.whole, &cfg, tl.layers())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use srr_core::Style;
    use visu::coplanar::{Layers, Planar, ord0, pairs, planar};
    use visu::fixed::light::{F_GOURAUD, face_sides, poly_flags};
    use visu::fixed::math::{apply_matrix, single_z};
    use visu::fixed::order::{Ordered, order_instances};
    use visu::fixed::{DrawFace, F_DEFAULT, candidates, draw_instances, draw_list};
    use visu::poses::Stream;
    use visu::replay::Replay;
    use visu::scene::Scene;

    /// The draw list of `set` at whole state `n`, with U2E's hacks.
    fn list(tl: &Timeline, n: u32, set: Set) -> Vec<DrawFace> {
        let cfg = DrawConfig::at(tl.replay(), n, OrderHacks::U2e);
        with_source(tl.extended(), set, |poses| {
            draw_list(tl.scene(), poses, n, &cfg)
        })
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
            let list = list(&tl, s, Set::Stream);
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

    #[test]
    fn the_draw_list_keeps_what_the_outcodes_would_drop() {
        let tl = Timeline::new();
        let scene = tl.scene();
        for n in [1u32, 451, 1_000, 1_801] {
            let all = list(&tl, n, Set::Stream);
            let cfg = DrawConfig::at(tl.replay(), n, OrderHacks::U2e);
            let culled: Vec<DrawFace> = with_source(tl.extended(), Set::Stream, |poses| {
                draw_instances(scene, poses, n, &cfg, true)
            })
            .into_iter()
            .flat_map(|instance| instance.faces)
            .collect();
            assert!(!culled.is_empty(), "state {n}");
            // The outcode-culled list is a subsequence of the full one.
            let mut rest = all.iter();
            for face in &culled {
                assert!(rest.any(|f| f == face), "state {n}");
            }
            assert!(all.len() >= culled.len());
            for face in &all {
                let poly = &scene.object(face.instance).unwrap().polys[face.face];
                assert_ne!(poly.color, -1);
                assert_eq!(usize::from(face.sides), face_sides(poly));
                let gouraud = poly_flags(poly.flags, F_DEFAULT) & F_GOURAUD != 0;
                assert_eq!(face.gouraud.is_some(), gouraud);
                if let Some(colors) = face.gouraud {
                    assert!(colors[usize::from(face.sides)..].iter().all(|&c| c == 0));
                    assert!(
                        colors[..usize::from(face.sides)]
                            .iter()
                            .all(|&c| c & 0xFF == 0)
                    );
                }
            }
        }
        // The extended set draws more instances than the stream at state 1.
        let instances = |set| {
            let mut v: Vec<usize> = list(&tl, 1, set).iter().map(|f| f.instance).collect();
            v.dedup();
            v.len()
        };
        assert!(instances(Set::Extended) > instances(Set::Stream));
    }

    fn instance_named(scene: &Scene, name: &[u8]) -> usize {
        scene
            .instances
            .iter()
            .position(|info| info.name == name)
            .unwrap_or_else(|| panic!("no instance {}", String::from_utf8_lossy(name)))
    }

    /// Spec §4.6 names `kulmatalot` as an object with overlapping coplanar
    /// faces; it is not one. Its 24 faces form four disjoint boxes: the roofs
    /// (one colour 16, three colour 96) share the plane z = 6752 and two
    /// walls share y = −33500, 8,000 units apart, so no face overlaps another
    /// in its plane. No object of the scene has such a pair, so every face
    /// layer is 0.
    #[test]
    fn no_u2e_object_has_an_overlapping_coplanar_pair() {
        let scene = crate::scene::load().unwrap();
        let kulmatalot = scene
            .object(instance_named(&scene, b"\"kulmatalot\""))
            .unwrap();
        let planes: Vec<Planar> = ord0(kulmatalot)
            .iter()
            .map(|&f| planar(kulmatalot, f, None).unwrap())
            .collect();
        let coplanar = (0..planes.len())
            .flat_map(|b| (0..b).map(move |a| (a, b)))
            .filter(|&(a, b)| {
                let (pa, pb) = (&planes[a], &planes[b]);
                let cos: f64 = (0..3).map(|k| pa.normal[k] * pb.normal[k]).sum();
                cos > 1.0 - 1e-9 && (pa.offset - pb.offset).abs() < 1.0
            })
            .count();
        assert_eq!(coplanar, 13, "kulmatalot's coplanar pairs");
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
        let scene = crate::scene::load().unwrap();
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

    /// The sorted order at state `n` with the stream set.
    fn sorted(scene: &Scene, replay: &Replay, n: u32) -> Vec<Ordered> {
        order_instances(
            &candidates(scene, &Stream(replay), n),
            &replay.cam[n as usize],
            OrderHacks::U2e,
            2 * n as i32,
        )
    }

    #[test]
    fn the_name_hack_forces_s01s_distance_only_in_its_window() {
        let scene = crate::scene::load().unwrap();
        let replay = Replay::new(&scene);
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
            apply_matrix(&mut r, &replay.cam[n as usize]);
            let z = single_z(&object.vertices, center, &r);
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
