//! The cube's camera: the release's 4-point spline over the 136 control points
//! of `PLZPART.EXE`, evaluated at a fractional position (spec §4 "The cube").
//!
//! Adapted from the port's `bins/secondreality/src/parts/plzpart/release.rs`
//! (`release_cube`: `buu` at image `0x13894`, the layout checks) and `cube.rs`
//! (`calculate`'s `getspl`, `:226-252`, and its keyframe test).
//!
//! `getspl` (`SPLINE.ASM`) sums four control points, each weighted by an entry
//! of the 1,024-word `splinecoef` table that follows `buu` in the image. Read
//! in order, that table is one weight kernel `W(k)`, `k` in 0..1024: at
//! position `P = segment + fraction/256`, control point `i` weighs
//! `W(256·(P − i + 3))`. The port samples the kernel at whole `k` (and the
//! cube's frames step `k` by 4); here it is read between samples with a
//! Catmull-Rom curve through them, so the camera is C¹-smooth and equals the
//! port's sum, before its `>> 15`, at whole frames.

use std::f64::consts::TAU;

use anyhow::{Context, bail, ensure};

/// `SPLINE.ASM:15-16`: `buu`, 136 rows of 8 words.
pub const POINTS: usize = 136;
const WORDS_PER_POINT: usize = 8;
/// `SPLINE.ASM:19-20`: `splinecoef`, 1,024 words.
const KERNEL_WORDS: usize = 1024;
/// Kernel samples per control point (one segment).
const SEGMENT: f64 = 256.0;
/// The release's angles are 13 bits (`and ax,1fffh`, image `0x12c93`).
pub const ANGLE_UNITS: f64 = 8192.0;

/// The unpacked image's length in this build (port `release.rs`).
const IMAGE_BYTES: usize = 223_376;
/// `getspl`'s code segment, `call far 1389h:1084h` (image `0x12c8a`).
const SPLINE_SEGMENT: usize = 0x1389 * 16;
const GETSPL_AT: usize = SPLINE_SEGMENT + 0x1084;
/// `enter 0,0; push ds bp si di; mov si,0004h; push cs; pop ds`: `0004h` is `buu`.
const GETSPL_PROLOGUE: [u8; 13] = [
    0xc8, 0x00, 0x00, 0x00, 0x1e, 0x55, 0x56, 0x57, 0xbe, 0x04, 0x00, 0x0e, 0x1f,
];
/// `buu`, image `0x13894`.
const BUU_AT: usize = SPLINE_SEGMENT + 0x0004;
/// `splinecoef`, right after `buu` (`imul word cs:[di+0884h]`, image `0x14937`).
const KERNEL_AT: usize = SPLINE_SEGMENT + 0x0884;

/// The shipped part, packed; [`Path::load`] unpacks it.
pub const PLZPART_EXE: &[u8] = include_bytes!("../../../assets/MAIN/DATA/PLZPART.EXE");

/// The camera at one instant. Angles are radians in `0..2π`, converted from
/// the release's 13-bit units after interpolation and the 13-bit mask.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// `kx, ky, kz`: the rotation angles (see `cube_model::rotation`).
    pub rot: [f64; 3],
    /// `tx, ty, dis`: the translation added after rotating, in object units.
    pub offset: [f64; 3],
    /// `ls_kx, ls_ky`: the light's two angles (see `cube_model::light_vector`).
    pub light: [f64; 2],
}

/// The release's camera path: `buu` and the spline kernel.
#[derive(Debug, Clone)]
pub struct Path {
    buu: Vec<i16>,
    kernel: Vec<i16>,
}

/// Little-endian words `bytes[from..from + 2·count]`.
fn words(bytes: &[u8], from: usize, count: usize) -> Vec<i16> {
    bytes[from..from + 2 * count]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&pair| i16::from_le_bytes(pair))
        .collect()
}

/// Unpack `exe` and check it is this build's layout (port `release_cube`).
fn unpacked(exe: &[u8]) -> anyhow::Result<sr_assets::exe::LoadImage> {
    let image = sr_assets::exe::unpack(exe)
        .map_err(|e| anyhow::anyhow!("{e}"))
        .context("unpacking PLZPART.EXE")?;
    let bytes = &image.image;
    ensure!(
        bytes.len() == IMAGE_BYTES,
        "the image is {} bytes; this build's is {IMAGE_BYTES}",
        bytes.len()
    );
    if bytes[GETSPL_AT..GETSPL_AT + GETSPL_PROLOGUE.len()] != GETSPL_PROLOGUE {
        bail!("getspl at {GETSPL_AT:#x} is not this build's");
    }
    Ok(image)
}

/// A relocation inside `from..to` would be a segment word, not data.
fn check_no_relocation(
    image: &sr_assets::exe::LoadImage,
    from: usize,
    to: usize,
) -> anyhow::Result<()> {
    if let Some(at) = image
        .relocations
        .iter()
        .map(|&at| at as usize)
        .find(|at| (from..to).contains(at))
    {
        bail!("a relocation at {at:#x} lies inside the data read");
    }
    Ok(())
}

/// One Catmull-Rom segment through `p0..p3`, at `t` in 0..1 between `p1` and `p2`.
fn catmull_rom(p0: f64, p1: f64, p2: f64, p3: f64, t: f64) -> f64 {
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * (2.0 * p1
        + (p2 - p0) * t
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t3)
}

/// 13-bit angle units (any range) to radians in `0..2π`.
pub fn angle_to_radians(units: f64) -> f64 {
    units.rem_euclid(ANGLE_UNITS) * TAU / ANGLE_UNITS
}

impl Path {
    /// Read `buu` (136 × 8 words at image `0x13894`) and `splinecoef` out of
    /// the packed `PLZPART.EXE`.
    pub fn load(exe: &[u8]) -> anyhow::Result<Path> {
        let image = unpacked(exe)?;
        let buu_end = BUU_AT + 2 * POINTS * WORDS_PER_POINT;
        let kernel_end = KERNEL_AT + 2 * KERNEL_WORDS;
        check_no_relocation(&image, BUU_AT, buu_end)?;
        check_no_relocation(&image, KERNEL_AT, kernel_end)?;
        Ok(Path {
            buu: words(&image.image, BUU_AT, POINTS * WORDS_PER_POINT),
            kernel: words(&image.image, KERNEL_AT, KERNEL_WORDS),
        })
    }

    /// The path read from the embedded `PLZPART.EXE`, loaded once.
    pub fn release() -> &'static Path {
        static PATH: std::sync::OnceLock<Path> = std::sync::OnceLock::new();
        PATH.get_or_init(|| Path::load(PLZPART_EXE).expect("the embedded PLZPART.EXE loads"))
    }

    /// The number of control points.
    pub fn len(&self) -> usize {
        self.buu.len() / WORDS_PER_POINT
    }

    /// Never: a loaded path holds 136 points.
    pub fn is_empty(&self) -> bool {
        self.buu.is_empty()
    }

    /// Control point `i`'s eight words: `tx, ty, dis, kx, ky, kz, ls_kx, ls_ky`.
    pub fn point(&self, i: usize) -> [i16; 8] {
        core::array::from_fn(|w| self.buu[i * WORDS_PER_POINT + w])
    }

    /// The kernel `W(k)` between its samples; zero outside `0..1024`.
    fn weight(&self, k: f64) -> f64 {
        let sample = |i: i64| -> f64 {
            if (0..KERNEL_WORDS as i64).contains(&i) {
                f64::from(self.kernel[i as usize])
            } else {
                0.0
            }
        };
        let base = k.floor();
        let i = base as i64;
        catmull_rom(
            sample(i - 1),
            sample(i),
            sample(i + 1),
            sample(i + 2),
            k - base,
        )
    }

    /// The eight interpolated words at cube frame `f` (`p = 4 + f/64`), before
    /// the angles are masked: `getspl`'s sums divided by 32,768 (the port takes
    /// `>> 15`, so at whole frames its word is the floor of this).
    pub fn words_at(&self, f: f64) -> [f64; 8] {
        let p = (4.0 + f / 64.0).clamp(0.0, (self.len() - 4) as f64);
        let segment = (p.floor() as usize).min(self.len() - 4);
        let u = p - segment as f64;
        let weights: [f64; 4] =
            core::array::from_fn(|j| self.weight(SEGMENT * (u + 3.0 - j as f64)));
        core::array::from_fn(|w| {
            (0..4)
                .map(|j| f64::from(self.point(segment + j)[w]) * weights[j])
                .sum::<f64>()
                / 32768.0
        })
    }

    /// The camera at cube frame `f` (`f = tick − 2641`).
    pub fn at(&self, f: f64) -> Camera {
        let w = self.words_at(f);
        Camera {
            rot: [
                angle_to_radians(w[3]),
                angle_to_radians(w[4]),
                angle_to_radians(w[5]),
            ],
            offset: [w[0], w[1], w[2]],
            light: [angle_to_radians(w[6]), angle_to_radians(w[7])],
        }
    }
}

/// Test helpers shared with `cube_model`: the port's integer code paths.
#[cfg(test)]
pub(crate) mod port {
    use super::*;

    /// The release's 8,192-entry sine table with `kosinit` (10,240 words at
    /// image `0x28b10`, port `release.rs`).
    pub(crate) fn release_sinit() -> Vec<i16> {
        let image = unpacked(PLZPART_EXE).unwrap();
        words(&image.image, 0x28b1 * 16, 8192 + 2048)
    }

    /// The port's `calculate` words (`cube.rs:226-252`): `getspl` at
    /// `frames`, `>> 15` to a word, the five angles masked to 13 bits.
    pub(crate) fn getspl(path: &Path, frames: i32) -> [i32; 8] {
        let position = ((4 * 256 + frames * 4) & 0xFFFF) as usize;
        let segment = position >> 8;
        let fraction = position & 255;
        let mut out = [0i32; 8];
        for (word, value) in out.iter_mut().enumerate() {
            let control = |offset: usize| path.buu[segment * 8 + offset] as i32;
            let coefficient = |offset: usize| path.kernel[fraction + offset] as i32;
            let sum = control(24 + word)
                .wrapping_mul(coefficient(0))
                .wrapping_add(control(16 + word).wrapping_mul(coefficient(256)))
                .wrapping_add(control(8 + word).wrapping_mul(coefficient(512)))
                .wrapping_add(control(word).wrapping_mul(coefficient(768)));
            *value = ((sum >> 15) as i16) as i32;
        }
        for angle in &mut out[3..] {
            *angle &= 0x1fff;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path() -> &'static Path {
        Path::release()
    }

    /// Radians back to 13-bit units.
    fn units(radians: f64) -> f64 {
        radians * ANGLE_UNITS / TAU
    }

    /// The circular difference of two 13-bit angles.
    fn angle_diff(a: f64, b: f64) -> f64 {
        let d = (a - b).rem_euclid(ANGLE_UNITS);
        d.min(ANGLE_UNITS - d)
    }

    /// The camera as the port's eight words (angles in 13-bit units).
    fn as_words(camera: &Camera) -> [f64; 8] {
        [
            camera.offset[0],
            camera.offset[1],
            camera.offset[2],
            units(camera.rot[0]),
            units(camera.rot[1]),
            units(camera.rot[2]),
            units(camera.light[0]),
            units(camera.light[1]),
        ]
    }

    /// Port `release.rs` `the_release_camera_table_is_read_from_the_image`.
    #[test]
    fn the_spline_loads_136_points_from_the_release_exe() {
        let path = path();
        assert_eq!(path.len(), 136);
        assert_eq!(path.point(0), [0, 2000, 500, 0, 3200, 4800, 0, 0]);
        assert_eq!(path.point(15), [0, 0, 300, 800, 2400, 4000, 2048, 0]);
        assert_eq!(path.point(35), [0, 0, 500, 800, 800, 800, 1536, 4096]);
        for i in 36..136 {
            assert_eq!(path.point(i), [0, 0, 500, 0, 0, 0, 2048, 4096], "tail {i}");
        }
        // The kernel is the tree's SPLINE.INC: it starts 0, 0, 0, 0, 2, 3.
        assert_eq!(&path.kernel[..6], &[0, 0, 0, 0, 2, 3]);
        assert_eq!(path.kernel[768 + 255], 0);
    }

    #[test]
    fn a_file_that_is_not_the_release_is_refused() {
        assert!(Path::load(b"MZ not really").is_err());
        assert!(Path::load(&[]).is_err());
    }

    /// Port `cube.rs` `getspl_interpolates_the_release_camera_spline_at_the_keyframes`,
    /// then every whole frame of the run against the port's integer `getspl`.
    #[test]
    fn the_spline_matches_the_ports_getspl_at_whole_frames() {
        let path = path();
        // The port's keyframes: its integer path reproduces them.
        assert_eq!(port::getspl(path, 0), [0, 432, 499, 3999, 5599, 3999, 0, 0]);
        assert_eq!(
            port::getspl(path, 136),
            [0, 0, 499, 5676, 3914, 2314, 79, 0]
        );
        assert_eq!(
            port::getspl(path, 1136),
            [0, 0, 349, 5416, 4181, 2582, 2047, 0]
        );
        assert_eq!(port::getspl(path, 3000), [0, 0, 499, 0, 0, 0, 2047, 4095]);
        for frames in (0..=2001).chain([3000]) {
            let expected = port::getspl(path, frames);
            let got = as_words(&path.at(f64::from(frames)));
            for w in 0..8 {
                let e = f64::from(expected[w]);
                let d = if w >= 3 {
                    angle_diff(got[w], e)
                } else {
                    (got[w] - e).abs()
                };
                assert!(
                    d <= 1.0,
                    "frame {frames} word {w}: port {e}, remaster {}",
                    got[w]
                );
            }
        }
    }

    /// The spline's ripple between kernel samples, relative to the value.
    const WOBBLE: f64 = 1e-4;

    #[test]
    fn the_spline_is_continuous_between_frames() {
        let path = path();
        for f in (0..2000).step_by(97) {
            let f = f64::from(f);
            let wa = as_words(&path.at(f));
            let wm = as_words(&path.at(f + 0.5));
            let wb = as_words(&path.at(f + 1.0));
            for w in 0..8 {
                let (a, m, b) = (wa[w], wm[w], wb[w]);
                let (a, m, b) = if w >= 3 {
                    // Unwrap m and b to lie within half a turn of a.
                    let near = |x: f64| {
                        a + (x - a + ANGLE_UNITS / 2.0).rem_euclid(ANGLE_UNITS) - ANGLE_UNITS / 2.0
                    };
                    (a, near(m), near(b))
                } else {
                    (a, m, b)
                };
                let (lo, hi) = (a.min(b), a.max(b));
                // The kernel's samples are whole words that sum to 32,763-32,765
                // rather than 32,768, so a flat stretch wobbles by up to a
                // ten-thousandth of the value between samples.
                let slack = WOBBLE * a.abs().max(b.abs()) + 1e-9;
                assert!(
                    m >= lo - slack && m <= hi + slack,
                    "frame {f} word {w}: {a} .. {m} .. {b}"
                );
            }
        }
    }

    #[test]
    fn angles_are_radians_in_one_turn() {
        assert_eq!(angle_to_radians(0.0), 0.0);
        assert!((angle_to_radians(2048.0) - TAU / 4.0).abs() < 1e-12);
        assert!((angle_to_radians(-2048.0) - 3.0 * TAU / 4.0).abs() < 1e-12);
        assert!((angle_to_radians(8192.0 + 4096.0) - TAU / 2.0).abs() < 1e-12);
    }
}
