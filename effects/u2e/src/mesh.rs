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
    use visu::fixed::light::{F_GOURAUD, face_sides, poly_flags};
    use visu::fixed::{DrawFace, F_DEFAULT, draw_instances, draw_list};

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
}
