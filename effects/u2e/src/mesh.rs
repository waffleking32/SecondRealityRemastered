//! U2E's frame mesh: [`visu::mesh::build`] at a [`U2eState`] over a [`Set`],
//! with U2E's projection and order hacks.

pub use visu::mesh::*;

use visu::fixed::{DrawConfig, OrderHacks};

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
    use crate::fixed::draw_list;
    use crate::fixed::light::F_GOURAUD;
    use srr_core::Style;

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
