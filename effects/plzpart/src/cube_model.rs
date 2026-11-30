//! The cube's model: its vertices and faces, the camera rotation, the light,
//! the per-face shade, the band palettes and the projection's field of view
//! (spec §4 "The cube").
//!
//! Adapted from the port's `bins/secondreality/src/parts/plzpart/cube.rs`:
//! `CUBE_POINTS` and `CUBE_FACES` (`VECT.C:74-92`), `initvect`'s bands
//! (`PLZFILL.C:37-55`), `calculate`'s light (`VECT.C:144-146`), `count_const`'s
//! matrix (the release's, image `0x12d40`), `sort_faces`'s shade
//! (`VECT.C:203-246`), `shadepal` (`PLZA.ASM:262-287`), and `rotate`'s
//! projection `x·256/z + 160`, `y·142/z + 66`.
//!
//! Conventions (the port's, in floating point with analytic sines):
//! - A point `v` goes to camera space as `R·v + offset`, with `R` from
//!   [`rotation`]; the rows are the port's `cx*`, `cy*`, `cz*`.
//! - A face's normal is the cross product `(p2 − p1) × (p3 − p1)` of its
//!   first three corners, as `sort_faces` takes it (it points into the cube).
//!   [`Face::normal`] is that direction, unit length; the cross product of the
//!   cube's 250-unit edges is 250² times it.
//! - The light [`light_vector`] stays in camera space; the normal is rotated.

use crate::spline::{Camera, Path};
use crate::timeline::{CUBE_LAST, CUBE_START};

/// `VECT.C:74-83`: the cube's eight corners.
pub const VERTICES: [[f64; 3]; 8] = [
    [125.0, 125.0, 125.0],
    [125.0, -125.0, 125.0],
    [-125.0, -125.0, 125.0],
    [-125.0, 125.0, 125.0],
    [125.0, 125.0, -125.0],
    [125.0, -125.0, -125.0],
    [-125.0, -125.0, -125.0],
    [-125.0, 125.0, -125.0],
];

/// The cube's edge, so a face's cross product is `EDGE² · normal`.
pub const EDGE: f64 = 250.0;

/// One quad: its corners into [`VERTICES`], its palette band, and its unit
/// normal (`(p2 − p1) × (p3 − p1)`, normalised).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub corners: [usize; 4],
    pub band: usize,
    pub normal: [f64; 3],
}

/// `VECT.C:85-92`: the six faces (`pg[0..4]` and the band in `pg[7]`).
pub const FACES: [Face; 6] = [
    Face {
        corners: [1, 2, 3, 0],
        band: 0,
        normal: [0.0, 0.0, -1.0],
    },
    Face {
        corners: [7, 6, 5, 4],
        band: 0,
        normal: [0.0, 0.0, 1.0],
    },
    Face {
        corners: [0, 4, 5, 1],
        band: 1,
        normal: [-1.0, 0.0, 0.0],
    },
    Face {
        corners: [1, 5, 6, 2],
        band: 2,
        normal: [0.0, 1.0, 0.0],
    },
    Face {
        corners: [2, 6, 7, 3],
        band: 1,
        normal: [1.0, 0.0, 0.0],
    },
    Face {
        corners: [3, 7, 4, 0],
        band: 2,
        normal: [0.0, -1.0, 0.0],
    },
];

/// The cube's per-frame state the shader consumes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubeState {
    pub camera: Camera,
    /// The ripple's row offset, `(f + 1) mod 64`, added to the texture row.
    pub ripple_row: f64,
    /// Each face's shade `s`, 0–64; the colour is `band[texel] · s/64`.
    pub shades: [f64; 6],
}

/// The release's `count_const` matrix for angles `[kx, ky, kz]` (radians):
/// `R = [[cy·cz, cy·sz, −sy], [sx·sy·cz − cx·sz, sx·sy·sz + cx·cz, cy·sx],
/// [cx·sy·cz + sx·sz, cx·sy·sz − sx·cz, cy·cx]]`. Camera-space `v' = R·v`.
pub fn rotation(rot: [f64; 3]) -> [[f64; 3]; 3] {
    let (sx, cx) = rot[0].sin_cos();
    let (sy, cy) = rot[1].sin_cos();
    let (sz, cz) = rot[2].sin_cos();
    [
        [cy * cz, cy * sz, -sy],
        [sx * sy * cz - cx * sz, sx * sy * sz + cx * cz, cy * sx],
        [cx * sy * cz + sx * sz, cx * sy * sz - sx * cz, cy * cx],
    ]
}

/// The table's peak after `>> 8`: `sinit`'s 32,759 is 127 (`VECT.C:144-146`).
const LIGHT_PEAK: f64 = 127.0;

/// `VECT.C:144-146` as the release builds it, in camera space:
/// `ls_x = S·sin(ls_kx)·S·sin(ls_ky)/128`, `ls_y = S·cos(ls_kx)`,
/// `ls_z = S·sin(ls_kx)·S·cos(ls_ky)/128`, with `S = 127`.
pub fn light_vector(camera: &Camera) -> [f64; 3] {
    let (s_kx, c_kx) = camera.light[0].sin_cos();
    let (s_ky, c_ky) = camera.light[1].sin_cos();
    let product = LIGHT_PEAK * LIGHT_PEAK / 128.0;
    [
        product * s_kx * s_ky,
        LIGHT_PEAK * c_kx,
        product * s_kx * c_ky,
    ]
}

/// A face's rotated cross-product normal (`EDGE²` long), as `sort_faces` has it.
pub fn rotated_normal(camera: &Camera, face: &Face) -> [f64; 3] {
    let r = rotation(camera.rot);
    let n = face.normal.map(|c| c * EDGE * EDGE);
    core::array::from_fn(|row| (0..3).map(|i| r[row][i] * n[i]).sum())
}

/// `sort_faces`'s shade: `s = (ls·n)/250000 + 32`, clamped to 0..64.
pub fn shade(camera: &Camera, face: &Face) -> f64 {
    let ls = light_vector(camera);
    let n = rotated_normal(camera, face);
    let dot: f64 = (0..3).map(|i| ls[i] * n[i]).sum();
    (dot / 250_000.0 + 32.0).clamp(0.0, 64.0)
}

/// `PLZFILL.C:37-55`: the three 64-entry bands, each two 32-entry ramps, as
/// 0–1 RGB from the VGA's six bits. These are display (sRGB-encoded) values,
/// as the DAC shows them, not linear. The shade scales these
/// display values, as `shadepal` scales the DAC's, and only then are they
/// decoded to linear (`cube.wgsl`), which matches the port's brightness. 0: black, blue, white;
/// 1: black, red, yellow; 2: dark violet, green.
pub fn bands() -> [[[f32; 3]; 64]; 3] {
    type Ramp = fn(u8) -> [u8; 3];
    let ramps: [[Ramp; 2]; 3] = [
        [|a| [0, 0, a * 2], |a| [a * 2, a * 2, 63]],
        [|a| [a * 2, 0, 0], |a| [63, a * 2, 0]],
        [|a| [a, 0, a * 2 / 3], |a| [31 - a, a * 2, 21]],
    ];
    let mut out = [[[0.0f32; 3]; 64]; 3];
    for (band, [first, second]) in ramps.iter().enumerate() {
        for a in 0..32u8 {
            out[band][usize::from(a)] = first(a).map(|c| f32::from(c) / 63.0);
            out[band][32 + usize::from(a)] = second(a).map(|c| f32::from(c) / 63.0);
        }
    }
    out
}

/// The horizontal and vertical fields of view, in radians: `x·256/z + 160` on
/// the 320-pixel width, `y·142/z + 66` on the 134-row screen (each row 1.5 of
/// the 200 lines). Their tangents' ratio is 1.325, the 4:3 frame's square pixels.
pub fn project_constants() -> (f64, f64) {
    let horizontal = 2.0 * (160.0f64 / 256.0).atan();
    let vertical = 2.0 * (67.0f64 / 142.0).atan();
    (horizontal, vertical)
}

/// The cube at `ticks` (original ticks from the part's start), or `None`
/// outside its draws, ticks `CUBE_START + 1 ..= CUBE_LAST`. Its frame is
/// `f = ticks − CUBE_START`.
pub fn cube_at(ticks: f64) -> Option<CubeState> {
    if !(((CUBE_START + 1) as f64)..=(CUBE_LAST as f64)).contains(&ticks) {
        return None;
    }
    let f = ticks - CUBE_START as f64;
    let camera = Path::release().at(f);
    Some(CubeState {
        camera,
        ripple_row: (f + 1.0).rem_euclid(64.0),
        shades: FACES.map(|face| shade(&camera, &face)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spline::port;

    #[test]
    fn cube_runs_from_2642_to_4642() {
        assert!(cube_at(2641.0).is_none());
        assert!(cube_at(2641.5).is_none());
        let first = cube_at(2642.0).expect("the first draw");
        assert_eq!(first.camera, Path::release().at(1.0));
        assert_eq!(first.ripple_row, 2.0);
        assert!(cube_at(3000.25).is_some());
        let last = cube_at(4642.0).expect("the last draw");
        assert_eq!(last.ripple_row, (2001.0f64 + 1.0) % 64.0);
        assert!(cube_at(4642.5).is_none());
        assert!(cube_at(0.0).is_none());
    }

    #[test]
    fn shade_stays_in_0_to_64() {
        let path = Path::release();
        for f in 0..2001 {
            let camera = path.at(f64::from(f));
            for face in &FACES {
                let s = shade(&camera, face);
                assert!((0.0..=64.0).contains(&s), "frame {f}: {s}");
            }
        }
    }

    /// The normals are the port's `(p2 − p1) × (p3 − p1)`, `EDGE²` long.
    #[test]
    fn face_normals_are_the_ports_cross_products() {
        for face in &FACES {
            let p = face.corners.map(|c| VERTICES[c]);
            let a: [f64; 3] = core::array::from_fn(|i| p[1][i] - p[0][i]);
            let b: [f64; 3] = core::array::from_fn(|i| p[2][i] - p[0][i]);
            let n = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            assert_eq!(n, face.normal.map(|c| c * EDGE * EDGE), "{face:?}");
        }
    }

    #[test]
    fn rotation_is_orthonormal_and_the_identity_at_zero() {
        assert_eq!(
            rotation([0.0; 3]),
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
        );
        let r = rotation([0.3, 1.1, -2.0]);
        for i in 0..3 {
            for j in 0..3 {
                let dot: f64 = (0..3).map(|k| r[i][k] * r[j][k]).sum();
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((dot - want).abs() < 1e-12);
            }
        }
    }

    /// The port's `calculate` light and `count_const`, `rotate` and
    /// `sort_faces` shade (`cube.rs:253-391`), in its integers, for every face.
    fn port_shades(sinit: &[i16], words: [i32; 8]) -> [i32; 6] {
        let sine = |k: i32| i32::from(sinit[k as usize]);
        let cosine = |k: i32| i32::from(sinit[k as usize + 2048]);
        let [tx, ty, dis, kx, ky, kz, ls_kx, ls_ky] = words;
        let s_kx = sine(ls_kx) >> 8;
        let c_kx = cosine(ls_kx) >> 8;
        let s_ky = sine(ls_ky) >> 8;
        let c_ky = cosine(ls_ky) >> 8;
        let ls_y = c_kx;
        let ls_x = ((s_kx.wrapping_mul(s_ky) as i16) as i32) >> 7;
        let ls_z = ((s_kx.wrapping_mul(c_ky) as i16) as i32) >> 7;
        let (sx, cx, sy, cy, sz, cz) = (
            sine(kx),
            cosine(kx),
            sine(ky),
            cosine(ky),
            sine(kz),
            cosine(kz),
        );
        let word = |value: i32| -> i32 { (value as i16) as i32 };
        let m = [
            [
                word(cy.wrapping_mul(cz) >> 15),
                word(cy.wrapping_mul(sz) >> 15),
                word(sy.wrapping_neg()),
            ],
            [
                word(
                    ((sx.wrapping_mul(cz).wrapping_add(0x4000)) >> 15)
                        .wrapping_mul(sy)
                        .wrapping_sub(cx.wrapping_mul(sz))
                        >> 15,
                ),
                word(
                    ((sx.wrapping_mul(sy).wrapping_add(0x4000)) >> 15)
                        .wrapping_mul(sz)
                        .wrapping_add(cx.wrapping_mul(cz))
                        >> 15,
                ),
                word(cy.wrapping_mul(sx) >> 15),
            ],
            [
                word(
                    ((cx.wrapping_mul(cz).wrapping_add(0x4000)) >> 15)
                        .wrapping_mul(sy)
                        .wrapping_add(sx.wrapping_mul(sz))
                        >> 15,
                ),
                word(
                    ((cx.wrapping_mul(sy).wrapping_add(0x4000)) >> 15)
                        .wrapping_mul(sz)
                        .wrapping_sub(sx.wrapping_mul(cz))
                        >> 15,
                ),
                word(cy.wrapping_mul(cx) >> 15),
            ],
        ];
        let offsets = [tx, ty, dis];
        let xx: Vec<[i32; 3]> = VERTICES
            .iter()
            .map(|v| {
                let [x, y, z] = v.map(|c| c as i32);
                core::array::from_fn(|row| {
                    let sum = x
                        .wrapping_mul(m[row][0])
                        .wrapping_add(y.wrapping_mul(m[row][1]))
                        .wrapping_add(z.wrapping_mul(m[row][2]));
                    word((sum >> 11).wrapping_add(offsets[row] << 4)) >> 4
                })
            })
            .collect();
        FACES.map(|face| {
            let p1 = xx[face.corners[0]];
            let p2 = xx[face.corners[1]];
            let p3 = xx[face.corners[2]];
            let a: [i32; 3] = core::array::from_fn(|i| p2[i] - p1[i]);
            let b: [i32; 3] = core::array::from_fn(|i| p3[i] - p1[i]);
            let nx = a[1] * b[2] - a[2] * b[1];
            let ny = a[2] * b[0] - a[0] * b[2];
            let nz = a[0] * b[1] - a[1] * b[0];
            (ls_x * nx + ls_y * ny + ls_z * nz) / 250_000 + 32
        })
    }

    #[test]
    fn shade_matches_the_ports_integer_shade_at_whole_frames() {
        let path = Path::release();
        let sinit = port::release_sinit();
        // The port's close-up light (`cube.rs` `the_light_keeps_every_shade_inside_its_band`).
        let words = port::getspl(path, 1136);
        assert_eq!((words[6], words[7]), (2047, 0));
        let camera = path.at(1136.0);
        let ls = light_vector(&camera);
        assert!(ls[0].abs() < 1.0 && ls[1].abs() < 1.0, "{ls:?}");
        assert!((ls[2] - 126.0).abs() < 1.0, "{ls:?}");
        let mut checked = 0;
        let mut worst = 0.0f64;
        for frames in 0..=2001 {
            let expected = port_shades(&sinit, port::getspl(path, frames));
            let camera = path.at(f64::from(frames));
            for (face, &e) in FACES.iter().zip(&expected) {
                let e = f64::from(e.clamp(0, 64));
                let got = shade(&camera, face);
                // The port truncates `(ls·n)/250000` toward zero; so does
                // its integer form of the remaster's continuous shade.
                let as_port = ((got - 32.0).trunc() + 32.0).clamp(0.0, 64.0);
                assert!(
                    (as_port - e).abs() <= 1.0,
                    "frame {frames} {face:?}: port {e}, remaster {got}"
                );
                worst = worst.max((got - e).abs());
                checked += 1;
            }
        }
        assert_eq!(checked, 2002 * 6);
        // Before truncation, the continuous shade is within 1.5 of the port's.
        assert!(worst < 1.5, "worst {worst}");
    }

    /// Port `cube.rs` `initvect`'s ramps, and `shadepal`'s band layout.
    #[test]
    fn the_bands_are_the_ports_ramps() {
        let b = bands();
        let vga = |c: [f32; 3]| c.map(|x| (x * 63.0).round() as u8);
        assert_eq!(vga(b[0][0]), [0, 0, 0]);
        assert_eq!(vga(b[0][31]), [0, 0, 62]);
        assert_eq!(vga(b[0][32]), [0, 0, 63]);
        assert_eq!(vga(b[0][63]), [62, 62, 63]);
        assert_eq!(vga(b[1][31]), [62, 0, 0]);
        assert_eq!(vga(b[1][63]), [63, 62, 0]);
        assert_eq!(vga(b[2][30]), [30, 0, 20]);
        assert_eq!(vga(b[2][32]), [31, 0, 21]);
        assert_eq!(vga(b[2][63]), [0, 62, 21]);
    }

    #[test]
    fn the_projection_is_the_4_3_frames() {
        let (h, v) = project_constants();
        assert!((h - 2.0 * (0.625f64).atan()).abs() < 1e-12);
        assert!((v - 2.0 * (67.0f64 / 142.0).atan()).abs() < 1e-12);
        let aspect = (h / 2.0).tan() / (v / 2.0).tan();
        assert!((aspect - 4.0 / 3.0).abs() < 0.01, "{aspect}");
    }
}
