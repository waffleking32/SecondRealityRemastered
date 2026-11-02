//! The solids' transform, projection, facing and shade, in floating point
//! (spec §4.4 "Transform", "Projection", "Front, back and shade").
//!
//! Adapted from the port's `bins/secondreality/src/parts/glenz/math.rs`
//! (`matrix_yxz`, `rotate`, `project`, `clip_y`), `mod.rs` (`draw_objects`,
//! `draw_object`) and `poly.rs` (`cross`, `ColourState::visible_face`'s
//! shade). The source's axis layout is kept: `matrix_yxz` puts its second
//! angle in the X slot, `rotate` takes y from words 12/14/16 and z from
//! 6/8/10, and the diagonal scale matrix swaps them back, so the vertical
//! row is scaled by `zscale` and the depth row by `yscale`.

use srr_core::Style;

use crate::physics::MainFrame;

/// The transform's translation: `ypos + 1500` (`MAIN.C:606`).
const Y_OFFSET: f64 = 1500.0;
/// `zpos` (`MAIN.C:277`).
const ZPOS: f64 = 7500.0;
/// `ccliplist`'s floor (`MAIN.C:612`).
const FLOOR: f64 = 1500.0;
/// The first solid's clip ends at this frame (`frame<800`).
const CLIP_UNTIL: usize = 800;
/// The second solid's guard `frame>800` (`MAIN.C:618`).
const SECOND_FROM: usize = 800;
/// Smooth's `ypos` hold: over F 744–800 the replay hunts between −2799 and
/// −2815; smooth keeps −2799 (spec §4.4 "Smooth's one clean-up").
const HUNT: std::ops::RangeInclusive<usize> = 744..=800;
const HELD_YPOS: f64 = -2799.0;
/// `rx`, `ry` wrap at `3*3600` (`MAIN.C:419-421`).
const ANGLE_WRAP: f64 = 10800.0;

/// `(sin, cos)` of an angle in tenths of a degree.
fn sin_cos(tenths: f64) -> (f64, f64) {
    (tenths / 10.0).to_radians().sin_cos()
}

/// `[row_x, row_vert, row_depth]` of `matrix_yxz(a0, a1, a2)`: the X slot is
/// `a1`, the Y slot `a0`, the Z slot `a2`; angles in tenths of a degree.
/// Row 0 is the port's words 0/2/4, row 1 its 6/8/10, row 2 its 12/14/16.
pub fn rows(a0: f64, a1: f64, a2: f64) -> [[f64; 3]; 3] {
    let (sx, cx) = sin_cos(a1);
    let (sy, cy) = sin_cos(a0);
    let (sz, cz) = sin_cos(a2);
    [
        [cy * cz - sz * sx * sy, cz * sx * sy + cy * sz, -cx * sy],
        [-cx * sz, cx * cz, sx],
        [sx * cy * sz + sy * cz, sy * sz - cy * cz * sx, cx * cy],
    ]
}

/// One solid's placement at a (fractional) frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// `(a0, a1, a2)` for [`rows`], tenths of a degree.
    pub angles: [f64; 3],
    /// `(xscale, yscale, zscale)`: X takes `xscale`, the vertical row
    /// `zscale` and the depth row `yscale` (each `/512`).
    pub scale: [f64; 3],
    /// `(ox, ypos + 1500 + oy, 7500 + oz)`.
    pub offset: [f64; 3],
    /// `ccliplist`: `Y = min(Y, 1500)` per vertex.
    pub clip: bool,
}

/// The frame pair `(⌊f⌋, ⌊f⌋ + 1)` and the fraction between them, clamped
/// to the replay.
fn bracket(frames: &[MainFrame], f: f64) -> (usize, usize, f64) {
    let last = frames.len() - 1;
    let f = f.clamp(0.0, last as f64);
    let k = f.floor() as usize;
    (k, (k + 1).min(last), f - k as f64)
}

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// `ypos` at whole frame `k`, with smooth's hold over the hunt.
fn ypos(frames: &[MainFrame], k: usize, style: Style) -> f64 {
    if style == Style::Smooth && HUNT.contains(&k) {
        HELD_YPOS
    } else {
        f64::from(frames[k].ypos)
    }
}

/// Interpolate `pick` between the bracket's frames.
fn at(
    frames: &[MainFrame],
    (k0, k1, t): (usize, usize, f64),
    pick: impl Fn(&MainFrame) -> i16,
) -> f64 {
    lerp(
        f64::from(pick(&frames[k0])),
        f64::from(pick(&frames[k1])),
        t,
    )
}

/// `rx = 32f`, `ry = 7f` (`rz` is 0), wrapped at 10800 as the source keeps them.
fn spin(f: f64) -> (f64, f64) {
    (
        (32.0 * f).rem_euclid(ANGLE_WRAP),
        (7.0 * f).rem_euclid(ANGLE_WRAP),
    )
}

/// The first solid at fractional frame `f`, `None` while `xscale <= 4` at
/// `⌊f⌋` (`MAIN.C:595`). Angles `(rx, ry, 0)`; offsets `(oxp, oyp, ozp)`;
/// clipped to the floor while `⌊f⌋ < 800`.
pub fn pose1(frames: &[MainFrame], f: f64, style: Style) -> Option<Pose> {
    let b = bracket(frames, f);
    if frames[b.0].xscale <= 4 {
        return None;
    }
    let (rx, ry) = spin(f);
    let ypos = lerp(ypos(frames, b.0, style), ypos(frames, b.1, style), b.2);
    Some(Pose {
        angles: [rx, ry, 0.0],
        scale: [
            at(frames, b, |m| m.xscale),
            at(frames, b, |m| m.yscale),
            at(frames, b, |m| m.zscale),
        ],
        offset: [
            at(frames, b, |m| m.oxp),
            ypos + Y_OFFSET + at(frames, b, |m| m.oyp),
            ZPOS + at(frames, b, |m| m.ozp),
        ],
        clip: b.0 < CLIP_UNTIL,
    })
}

/// The second solid at fractional frame `f`, `None` unless `⌊f⌋ > 800` and
/// `bscale > 4` there (`MAIN.C:618`). Angles `3600 − r/3` per axis (classic:
/// `⌊r mod 10800⌋` divided in integers, as `3600-rx/3`); uniform `bscale`;
/// offsets `(oxb, oyb, ozb)`; no clip.
pub fn pose2(frames: &[MainFrame], f: f64, style: Style) -> Option<Pose> {
    let b = bracket(frames, f);
    if b.0 <= SECOND_FROM || frames[b.0].bscale <= 4 {
        return None;
    }
    let (rx, ry) = spin(f);
    let third = |r: f64| match style {
        Style::Classic => 3600.0 - f64::from(r.floor() as i32 / 3),
        Style::Smooth => 3600.0 - r / 3.0,
    };
    let ypos = lerp(ypos(frames, b.0, style), ypos(frames, b.1, style), b.2);
    let scale = at(frames, b, |m| m.bscale);
    Some(Pose {
        angles: [third(rx), third(ry), third(0.0)],
        scale: [scale; 3],
        offset: [
            at(frames, b, |m| m.oxb),
            ypos + Y_OFFSET + at(frames, b, |m| m.oyb),
            ZPOS + at(frames, b, |m| m.ozb),
        ],
        clip: false,
    })
}

/// Transform and project a solid: `(sx, row, Z)` in reference pixels, with
/// `sx = 160 + 256·X/Z`, `row = 130 + 213·Y/Z` (`INIT_320X200`).
pub fn project(points: &[[f64; 3]; 14], pose: &Pose) -> [[f64; 3]; 14] {
    let [row_x, row_vert, row_depth] = rows(pose.angles[0], pose.angles[1], pose.angles[2]);
    let dot = |r: [f64; 3], p: [f64; 3]| r[0] * p[0] + r[1] * p[1] + r[2] * p[2];
    points.map(|p| {
        let x = pose.scale[0] / 512.0 * dot(row_x, p) + pose.offset[0];
        let mut y = pose.scale[2] / 512.0 * dot(row_vert, p) + pose.offset[1];
        if pose.clip {
            y = y.min(FLOOR);
        }
        let z = pose.scale[1] / 512.0 * dot(row_depth, p) + pose.offset[2];
        [160.0 + 256.0 * x / z, 130.0 + 213.0 * y / z, z]
    })
}

/// `checkhiddenbx`: `(x0−x1)(y0−y2) − (y0−y1)(x0−x2)` over the projected
/// `(sx, row)`, twice the signed area; negative is a back face.
pub fn cross(p: &[[f64; 3]; 14], tri: [usize; 3]) -> f64 {
    let ([x0, y0, _], [x1, y1, _], [x2, y2, _]) = (p[tri[0]], p[tri[1]], p[tri[2]]);
    (x0 - x1) * (y0 - y2) - (y0 - y1) * (x0 - x2)
}

/// A front face's shade, 0..=63 (`VEC.ASM:430-446`): `cross/128` with
/// `lightshift` 9, else `cross/256 + cross/512`. Classic takes the integer
/// shifts of `⌊cross⌋`; smooth keeps the fractions.
pub fn shade(cross: f64, lightshift: i16, style: Style) -> f64 {
    match style {
        Style::Classic => {
            let c = cross.floor() as i64;
            let s = if lightshift == 9 {
                c >> 7
            } else {
                (c >> 8) + (c >> 9)
            };
            s.clamp(0, 63) as f64
        }
        Style::Smooth => {
            let s = if lightshift == 9 {
                cross / 128.0
            } else {
                cross / 256.0 + cross / 512.0
            };
            s.clamp(0.0, 63.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{POINTS, POINTSB, TRIANGLES};
    use crate::physics::{MainFrame, replay};

    const FC_BACKPAL: [[u8; 3]; 16] = [
        [0, 0, 0],
        [13, 9, 13],
        [16, 11, 16],
        [18, 13, 18],
        [20, 15, 20],
        [22, 16, 22],
        [24, 18, 24],
        [26, 20, 27],
        [24, 18, 27],
        [22, 16, 25],
        [20, 15, 23],
        [18, 14, 21],
        [16, 13, 19],
        [14, 11, 17],
        [12, 10, 15],
        [11, 9, 13],
    ];

    fn frames() -> Vec<MainFrame> {
        replay(FC_BACKPAL)
    }

    fn words(m: [[f64; 3]; 3]) -> [f64; 9] {
        let mut out = [0.0; 9];
        for (i, w) in out.iter_mut().enumerate() {
            *w = m[i / 3][i % 3] * 32768.0;
        }
        out
    }

    fn assert_words(got: [f64; 9], port: [i16; 9]) {
        for (i, (&g, &p)) in got.iter().zip(port.iter()).enumerate() {
            assert!(
                (g - f64::from(p)).abs() <= 4.0,
                "word {i}: {g} vs the port's {p}"
            );
        }
    }

    #[test]
    fn rows_match_the_ports_matrix_words() {
        assert_words(
            words(rows(300.0, 700.0, 1100.0)),
            [
                -24170, 21399, -5603, -10530, -3833, 30791, 19452, 24514, 9705,
            ],
        );
        assert_words(
            words(rows(0.0, 900.0, 0.0)),
            [32766, 0, 0, 0, 0, 32767, 0, -32765, 0],
        );
    }

    fn first_solid(frames: &[MainFrame], f: f64) -> [[f64; 3]; 14] {
        project(
            &POINTS,
            &pose1(frames, f, Style::Classic).expect("the first solid is on"),
        )
    }

    #[test]
    fn the_first_solid_enters_on_frame_44() {
        let frames = frames();
        for style in [Style::Classic, Style::Smooth] {
            let lowest = |f: f64| {
                project(&POINTS, &pose1(&frames, f, style).unwrap())
                    .iter()
                    .map(|p| p[1])
                    .fold(f64::MIN, f64::max)
            };
            let (at43, at44) = (lowest(43.0), lowest(44.0));
            assert!(at43 > -1.0 && at43 < 0.0, "{style:?} F 43: {at43}");
            assert!((0.0..1.0).contains(&at44), "{style:?} F 44: {at44}");
        }
    }

    #[test]
    fn frame_141_matches_the_ports_picture() {
        let p = first_solid(&frames(), 141.0);
        let span = |axis: usize| {
            let lo = p.iter().map(|q| q[axis]).fold(f64::MAX, f64::min);
            let hi = p.iter().map(|q| q[axis]).fold(f64::MIN, f64::max);
            (lo, hi)
        };
        let near = |a: f64, b: f64| (a - b).abs() <= 0.5;
        let (x0, x1) = span(0);
        let (r0, r1) = span(1);
        assert!(near(x0, 92.4) && near(x1, 226.8), "sx {x0}..{x1}");
        assert!(near(r0, 79.4) && near(r1, 180.7), "row {r0}..{r1}");
    }

    #[test]
    fn the_pool_never_runs_out_and_z_stays_far() {
        let frames = frames();
        for f in 1..=2153 {
            let f = f64::from(f);
            if let Some(pose) = pose1(&frames, f, Style::Classic) {
                let p = project(&POINTS, &pose);
                let front = TRIANGLES.iter().filter(|&&t| cross(&p, t) >= 0.0).count();
                assert!(front <= 12, "F {f}: {front} front faces");
                assert!(p.iter().all(|q| q[2] > 3000.0), "F {f}: first solid's Z");
            }
            if let Some(pose) = pose2(&frames, f, Style::Classic) {
                let p = project(&POINTSB, &pose);
                assert!(p.iter().all(|q| q[2] > 3000.0), "F {f}: second solid's Z");
            }
        }
    }

    #[test]
    fn interpolation_is_continuous_across_the_angle_wrap() {
        let frames = frames();
        for style in [Style::Classic, Style::Smooth] {
            let angles: Vec<[f64; 3]> = [337.4, 337.5, 337.6]
                .iter()
                .map(|&f| pose1(&frames, f, style).unwrap().angles)
                .collect();
            for pair in angles.windows(2) {
                for axis in 0..3 {
                    let d = (pair[1][axis] - pair[0][axis]).rem_euclid(3600.0);
                    let d = d.min(3600.0 - d);
                    assert!(d < 4.0, "{style:?} axis {axis}: {pair:?}");
                }
            }
        }
    }

    #[test]
    fn the_solids_switch_on_and_off_at_the_replays_frames() {
        let frames = frames();
        for style in [Style::Classic, Style::Smooth] {
            assert!(pose1(&frames, 2119.9, style).is_some());
            assert!(pose1(&frames, 2120.0, style).is_none());
            assert!(pose2(&frames, 802.9, style).is_none());
            assert!(pose2(&frames, 803.0, style).is_some());
            assert!(pose2(&frames, 2184.9, style).is_some());
            assert!(pose2(&frames, 2185.0, style).is_none());
            assert!(pose1(&frames, 799.9, style).unwrap().clip);
            assert!(!pose1(&frames, 800.0, style).unwrap().clip);
        }
        // The second solid's classic angles are the port's `3600 - rx/3`
        // with `rx = 32F mod 10800`: at F 1000, rx 10400 and ry 7000.
        let pose = pose2(&frames, 1000.0, Style::Classic).unwrap();
        assert_eq!(pose.angles, [3600.0 - 3466.0, 3600.0 - 2333.0, 3600.0]);
        assert_eq!(pose.scale, [180.0; 3]);
    }

    #[test]
    fn smooth_holds_ypos_over_the_hunt_and_classic_keeps_it() {
        let frames = frames();
        let y = |f: f64, style| pose1(&frames, f, style).unwrap().offset[1];
        let classic: Vec<f64> = (744..=800)
            .map(|f| y(f64::from(f), Style::Classic))
            .collect();
        assert!(classic.contains(&(-2815.0 + 1500.0)), "the hunt");
        assert!((744..=800).all(|f| y(f64::from(f), Style::Smooth) == -2799.0 + 1500.0));
        assert_eq!(y(800.0, Style::Classic), -2799.0 + 1500.0);
        assert_eq!(y(743.0, Style::Smooth), y(743.0, Style::Classic));
        // Between frames, the offset is the linear mix.
        let mid = y(150.5, Style::Classic);
        assert_eq!(
            mid,
            (y(150.0, Style::Classic) + y(151.0, Style::Classic)) / 2.0
        );
    }

    #[test]
    fn shade_has_the_sources_shifts_in_classic_and_fractions_in_smooth() {
        assert_eq!(shade(256.0, 9, Style::Classic), 2.0);
        assert_eq!(shade(383.9, 9, Style::Classic), 2.0);
        assert_eq!(shade(1000.0, 10, Style::Classic), 3.0 + 1.0);
        assert_eq!(shade(320.0, 9, Style::Smooth), 2.5);
        assert_eq!(shade(1024.0, 10, Style::Smooth), 6.0);
        for style in [Style::Classic, Style::Smooth] {
            assert_eq!(shade(-50.0, 9, style), 0.0);
            assert_eq!(shade(1.0e6, 9, style), 63.0);
            assert_eq!(shade(1.0e6, 10, style), 63.0);
        }
    }

    /// The source's axis layout at zero angles: the vertical row takes
    /// `zscale` and the depth row `yscale` (the port's `rotate` reads y from
    /// words 12/14/16 and the scale matrix swaps it back), and the clip
    /// caps Y at the floor before the divide.
    #[test]
    fn project_scales_the_vertical_by_zscale_and_the_depth_by_yscale() {
        let pose = Pose {
            angles: [0.0; 3],
            scale: [128.0, 256.0, 512.0],
            offset: [0.0, 0.0, 10000.0],
            clip: false,
        };
        let p = project(&POINTS, &pose);
        // +x apex: X = 128/512·8500 = 2125.
        assert_eq!(p[10], [160.0 + 256.0 * 2125.0 / 10000.0, 130.0, 10000.0]);
        // +y apex: Y = 512/512·8500.
        assert_eq!(p[12], [160.0, 130.0 + 213.0 * 8500.0 / 10000.0, 10000.0]);
        // +z apex: Z = 256/512·8500 + 10000.
        assert_eq!(p[9], [160.0, 130.0, 14250.0]);
        let clipped = project(&POINTS, &Pose { clip: true, ..pose });
        assert_eq!(clipped[12][1], 130.0 + 213.0 * 1500.0 / 10000.0);
        assert_eq!(clipped[13], p[13], "only Y above the floor is capped");
    }
}
