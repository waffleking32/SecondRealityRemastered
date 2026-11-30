//! smooth's comets (spec §4.7) on the CPU: the mirror of the
//! compute pass `cs_comets` in `ddstars.wgsl`, in `f32` and in the shader's
//! order of operations, so that [`on_screen`] counts the survivors the GPU
//! draws. A member's star is culled when its pass is absent, it respawns,
//! the gate hides it (opacity 0), it is below the horizon (`ρ ≥ 100`, that is
//! `Y ≥ 0`: the half-screen the original keeps), or its comet's box (the head
//! and the tail, widened by the radius and one output pixel) misses the
//! output.

use srr_core::Framing;

use crate::frame::Family;
use crate::grid::{extent, tiles};
use crate::stars::{STARS, depth, kind, life, limit, respawns, walks};
use crate::timeline::{DdstarsState, Timeline};

/// The comet radius `RADIUS_FAR + RADIUS_NEAR · (1 - z_c / 255)` units
/// (spec §4.7), as `ddstars.wgsl` has it: cores of about half an original
/// pixel, so the field does not read as noise and smooth's mean brightness
/// stays within 15% of classic's.
pub const RADIUS_FAR: f32 = 0.37;
pub const RADIUS_NEAR: f32 = 0.10;

/// The output's extent in reference units `[left, top, right, bottom]` and
/// one output pixel in reference units, as the uniforms carry them.
pub fn output_extent(frame: &Framing) -> ([f32; 4], f32) {
    let (left, top, right, bottom) = extent(frame);
    (
        [left as f32, top as f32, right as f32, bottom as f32],
        ((right - left) / f64::from(frame.width)) as f32,
    )
}

/// One comet: the head at `z_c`, the tail at `z_c + 2`, in reference units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Comet {
    pub head: [f32; 2],
    pub tail: [f32; 2],
    pub radius: f32,
    pub z: f32,
    pub opacity: f32,
}

/// `limit` interpolated `f` of a pass toward the next one, except across the
/// rise at 1499, which stays a hard cut.
fn limit_c(s: i32, f: f32) -> f32 {
    let (a, b) = (f32::from(limit(s)), f32::from(limit(s + 1)));
    if b > a { a } else { a + f * (b - a) }
}

/// The comet of slot `i` in member `(s, family)` and tile `(a, b)` at the
/// fraction `f`, if it survives every cull but the box.
pub fn comet(
    lives: &crate::stars::Lives,
    s: i32,
    family: Family,
    tile: (i32, i32),
    i: usize,
    f: f32,
) -> Option<Comet> {
    let n = kind(s)?.entries();
    if i >= n {
        return None;
    }
    let w = walks(i, s);
    if respawns(i, w) {
        return None;
    }
    let opacity = ((n - i + 1) as f32 - limit_c(s, f)).clamp(0.0, 1.0);
    if opacity <= 0.0 {
        return None;
    }
    let [x, y] = lives.at(i, life(i, w));
    let x = i32::from(x) + 1024 * tile.0;
    let y = i32::from(y) - 1024 * tile.1;
    if y >= 0 {
        return None;
    }
    let (xf, yf) = (x as f32, y as f32);
    let z = f32::from(depth(i, s)) - 2.0 * f;
    let at = |d: f32| {
        let rho = 100.0 + 216.0 * yf / d;
        let y = if family.bottom() {
            239.7 - 1.2 * rho
        } else {
            1.2 * rho - 0.3
        };
        [160.0 + 288.0 * xf / d, y]
    };
    let d = 150.0 + 4.0 * z;
    Some(Comet {
        head: at(d),
        tail: at(d + 8.0),
        radius: RADIUS_FAR + RADIUS_NEAR * (1.0 - z / 255.0),
        z,
        opacity,
    })
}

/// The comet's box, widened by its radius and one output pixel `px`, meets
/// the extent `[left, top, right, bottom]`.
pub fn meets(c: &Comet, extent: [f32; 4], px: f32) -> bool {
    let e = c.radius + px;
    let lo = [c.head[0].min(c.tail[0]) - e, c.head[1].min(c.tail[1]) - e];
    let hi = [c.head[0].max(c.tail[0]) + e, c.head[1].max(c.tail[1]) + e];
    hi[0] > extent[0] && lo[0] < extent[2] && hi[1] > extent[1] && lo[1] < extent[3]
}

/// The number of smooth comets `cs_comets` keeps for `state` on `frame`.
pub fn on_screen(timeline: &Timeline, state: &DdstarsState, frame: &Framing) -> u32 {
    if frame.width == 0 || frame.height == 0 {
        return 0;
    }
    let (extent, px) = output_extent(frame);
    let (ta, tb) = tiles(frame);
    let f = state.f as f32;
    let lives = timeline.lives();
    let mut count = 0;
    for &(s, family) in &state.members {
        for b in 0..=tb {
            for a in -ta..=ta {
                for i in 0..STARS {
                    if comet(lives, s, family, (a, b), i, f).is_some_and(|c| meets(&c, extent, px))
                    {
                        count += 1;
                    }
                }
            }
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::members;
    use crate::stars::{FIRST_PASS, LAST_PASS, Lives};
    use std::sync::OnceLock;

    fn timeline() -> &'static Timeline {
        static T: OnceLock<Timeline> = OnceLock::new();
        T.get_or_init(Timeline::new)
    }

    #[test]
    fn the_survivors_at_the_end() {
        let tl = timeline();
        let state = tl.at(5169.0, srr_core::Style::Smooth);
        assert_eq!(state.members, members(5169));
        // Before the box: the gate, respawn and ρ tests (spec §4.8).
        let frame = Framing {
            width: 320,
            height: 180,
        };
        let (ta, tb) = tiles(&frame);
        let mut alive = 0;
        for &(s, family) in &state.members {
            for b in 0..=tb {
                for a in -ta..=ta {
                    alive += (0..STARS)
                        .filter(|&i| comet(tl.lives(), s, family, (a, b), i, 0.0).is_some())
                        .count();
                }
            }
        }
        assert_eq!(alive, 1_158_219);
        let wide = on_screen(tl, &state, &frame);
        let tall = on_screen(
            tl,
            &state,
            &Framing {
                width: 180,
                height: 320,
            },
        );
        // The quad's box, widened by the radius and a pixel (spec §4.8).
        assert_eq!((wide, tall), (91_450, 160_815));
        assert_eq!(
            on_screen(tl, &tl.at(0.0, srr_core::Style::Smooth), &frame),
            0
        );
    }

    #[test]
    fn smooth_members_meet_at_the_tick() {
        let lives = timeline().lives();
        // A pass's comet at the end of its tick is the next pass's at the
        // start of its own; tiles below the first (b ≥ 1) are above the
        // horizon for every life.
        let (i, s) = (0, 2899);
        assert!(!respawns(i, walks(i, s + 1)));
        for tile in [(0, 1), (-1, 1), (1, 2)] {
            let a = comet(lives, s, Family::Top, tile, i, 1.0 - 1e-9).unwrap();
            let b = comet(lives, s + 1, Family::Top, tile, i, 0.0).unwrap();
            for (p, q) in [(a.head, b.head), (a.tail, b.tail)] {
                assert!(
                    (p[0] - q[0]).abs() < 1e-3 && (p[1] - q[1]).abs() < 1e-3,
                    "{a:?} {b:?}"
                );
            }
        }
        // At f = 0 the head is the continuous projection at the pass's
        // depth: a star at z 0 and (511, -1) is at D = 150; the tail is at
        // D + 8; a tile moves it by (1024a, -1024b).
        let one = Lives {
            offset: (0..=STARS as u32).map(|k| 64 * k).collect(),
            xy: vec![[511, -1]; 64 * STARS],
        };
        let j = (0..STARS)
            .find(|&j| depth(j, 2000) == 0 && !respawns(j, walks(j, 2000)))
            .unwrap();
        let near = |a: [f32; 2], b: [f64; 2]| {
            (f64::from(a[0]) - b[0]).abs() < 1e-3 && (f64::from(a[1]) - b[1]).abs() < 1e-3
        };
        let at =
            |x: f64, y: f64, d: f64| [160.0 + 288.0 * x / d, 1.2 * (100.0 + 216.0 * y / d) - 0.3];
        let c = comet(&one, 2000, Family::Top, (0, 0), j, 0.0).unwrap();
        assert!(near(c.head, at(511.0, -1.0, 150.0)), "{c:?}");
        assert!(near(c.tail, at(511.0, -1.0, 158.0)), "{c:?}");
        let c = comet(&one, 2000, Family::Top, (1, 1), j, 0.0).unwrap();
        assert!(near(c.head, at(1535.0, -1025.0, 150.0)), "{c:?}");
        // The bottom half mirrors the top about 119.7.
        let m = comet(&one, 2000, Family::Bottom, (0, 0), j, 0.0).unwrap();
        assert!((m.head[1] - (239.4 - at(511.0, -1.0, 150.0)[1] as f32)).abs() < 1e-3);
        // No pass, no comet; a slot past the pass's entries or respawning,
        // no comet.
        assert!(comet(lives, 1000, Family::Top, (0, 1), 0, 0.0).is_none());
        assert!(comet(lives, 500, Family::Top, (0, 1), 600, 0.0).is_none());
        let r = (FIRST_PASS..=LAST_PASS)
            .find(|&s| kind(s).is_some() && respawns(5, walks(5, s)))
            .unwrap();
        assert!(comet(lives, r, Family::Top, (0, 1), 5, 0.0).is_none());
    }

    #[test]
    fn the_gate_fades_in_over_a_pass() {
        // Pass 1600: limit 1024 - 4·102 = 616, next 612.
        assert_eq!((limit(1600), limit(1601)), (616, 612));
        assert_eq!(limit_c(1600, 0.5), 614.0);
        // The rise at 1499 is a hard cut.
        assert_eq!(limit_c(1498, 0.9), 0.0);
    }
}
