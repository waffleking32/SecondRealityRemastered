//! U2E's view of the VISU integer pipeline ([`visu::fixed`]): its constant
//! projection, and the draw list over a [`Set`] of the extended scene, with
//! U2E's order hacks.

pub use visu::fixed::*;

pub use crate::extended::Set;

use crate::extended::{Extended, with_source};
use crate::replay::FOV;
use crate::scene::Scene;

/// U2E's `fov << 8` in every drawable frame.
pub const ANGLE: u16 = (FOV as u16) << 8;

/// The window U2E installs, `vid_window(0,319,25,174,512,9999999)`
/// (`U2E.C:351`), with `vid_cameraangle(0x1c00)`'s multipliers
/// (`U2E.C:397`): [`visu::fixed::projection`] at [`FOV`].
pub fn projection() -> math::Projection {
    visu::fixed::projection(FOV)
}

/// U2E's draw config at state `n`: the replay's field of vision (always
/// [`FOV`]) and [`OrderHacks::U2e`].
fn config(ext: &Extended, n: u32) -> DrawConfig {
    DrawConfig::at(ext.replay(), n, OrderHacks::U2e)
}

/// [`visu::fixed::draw_instances`] over `set`, with U2E's hacks; with
/// `outcodes`, culled against that projection.
pub fn draw_instances(
    scene: &Scene,
    ext: &Extended,
    n: u32,
    set: Set,
    outcodes: Option<&math::Projection>,
) -> Vec<DrawnInstance> {
    let mut cfg = config(ext, n);
    if let Some(projection) = outcodes {
        cfg.projection = *projection;
    }
    with_source(ext, set, |poses| {
        visu::fixed::draw_instances(scene, poses, n, &cfg, outcodes.is_some())
    })
}

/// [`visu::fixed::draw_list`] over `set`, with U2E's hacks.
pub fn draw_list(scene: &Scene, ext: &Extended, n: u32, set: Set) -> Vec<DrawFace> {
    let cfg = config(ext, n);
    with_source(ext, set, |poses| {
        visu::fixed::draw_list(scene, poses, n, &cfg)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::replay::Replay;
    use light::{F_GOURAUD, face_sides, poly_flags};

    fn build() -> (Scene, Extended) {
        let scene = crate::scene::load().unwrap();
        let ext = Extended::new(&Replay::new(&scene));
        (scene, ext)
    }

    #[test]
    fn the_draw_list_keeps_what_the_outcodes_would_drop() {
        let (scene, ext) = build();
        let projection = projection();
        for n in [1u32, 451, 1_000, 1_801] {
            let all = draw_list(&scene, &ext, n, Set::Stream);
            let culled: Vec<DrawFace> =
                draw_instances(&scene, &ext, n, Set::Stream, Some(&projection))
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
            let mut v: Vec<usize> = draw_list(&scene, &ext, 1, set)
                .iter()
                .map(|f| f.instance)
                .collect();
            v.dedup();
            v.len()
        };
        assert!(instances(Set::Extended) > instances(Set::Stream));
    }
}
