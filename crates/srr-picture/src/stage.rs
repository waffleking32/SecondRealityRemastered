//! The ambient stage: what the smooth style shows where the original shows black around a
//! picture that is painted to its own edge (JPLOGO's was the first).
//!
//! The picture is drawn whole, its edge a hard edge one output pixel wide, and nothing of it is
//! extended past that edge. The frame around it is the picture's own light: its colours very
//! heavily blurred, stretched to cover the output, slightly desaturated and darkened to a fifth
//! of their display brightness.
//!
//! - [`build`] makes the blurred picture once, on the CPU: the colours in linear light,
//!   box-reduced to mip level [`LEVEL`], then a separable Gaussian of [`SIGMA`] picture texels
//!   (clamp-to-edge), stored sRGB-encoded as `Rgba8Unorm`.
//! - `picture_stage` in `picture.wgsl` maps an output position into it and tones it;
//!   [`Stage::display`] is that function on the CPU, for tests.
//!
//! JPLOGO's backdrop is this builder; its mapping follows the jelly (`logos.wgsl`). CRED's
//! backdrop (`effects/credscrl/src/backdrop.rs`) is its own, weighted by the artwork.

use srr_gpu::{Gpu, srgb};

/// The mip level the blur runs at: 2× box reduction per level.
pub const LEVEL: u32 = 1;
/// The Gaussian's standard deviation in picture texels.
pub const SIGMA: f64 = 16.0;
/// The stage's share of the blurred picture's display brightness (`PICTURE_STAGE_GAIN`).
pub const GAIN: f64 = 0.2;
/// The share of the blurred picture's chroma the stage keeps (`PICTURE_STAGE_SATURATION`).
pub const SATURATION: f64 = 0.7;

/// The blurred picture: `width × height` RGBA8 texels, sRGB-encoded. Texel `(i, j)` covers
/// picture texels `[i·2^L, (i+1)·2^L)` × `[j·2^L, (j+1)·2^L)`.
pub struct Stage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    /// The picture's size in its own texels.
    pub picture: (usize, usize),
}

/// Builds the stage of a `width × height` picture whose texel `(x, y)` has the linear colour
/// `linear(x, y)`.
pub fn build(width: usize, height: usize, linear: impl Fn(usize, usize) -> [f64; 3]) -> Stage {
    let step = 1usize << LEVEL;
    let (w, h) = (width.div_ceil(step), height.div_ceil(step));
    // The box reduction, clamping at the picture's right and bottom edges.
    let mut img = vec![[0.0f64; 3]; w * h];
    for j in 0..h {
        for i in 0..w {
            let mut sum = [0.0; 3];
            for dy in 0..step {
                for dx in 0..step {
                    let x = (i * step + dx).min(width - 1);
                    let y = (j * step + dy).min(height - 1);
                    let c = linear(x, y);
                    (0..3).for_each(|k| sum[k] += c[k]);
                }
            }
            img[j * w + i] = sum.map(|v| v / (step * step) as f64);
        }
    }
    let sigma = SIGMA / step as f64;
    let radius = (3.0 * sigma).ceil() as isize;
    let kernel: Vec<f64> = (-radius..=radius)
        .map(|d| (-(d * d) as f64 / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f64 = kernel.iter().sum();
    let kernel: Vec<f64> = kernel.iter().map(|k| k / total).collect();
    let img = blur_separable(&img, w, h, &kernel, &kernel);
    let rgba = img
        .iter()
        .flat_map(|c| {
            let e = c.map(|v| (255.0 * srgb::encode(v as f32)).round().clamp(0.0, 255.0) as u8);
            [e[0], e[1], e[2], 255]
        })
        .collect();
    Stage {
        width: w,
        height: h,
        rgba,
        picture: (width, height),
    }
}

impl Stage {
    /// The stage as an `Rgba8Unorm` texture view.
    pub fn upload(&self, gpu: &Gpu, label: &str) -> wgpu::TextureView {
        let size = wgpu::Extent3d {
            width: self.width as u32,
            height: self.height as u32,
            depth_or_array_layers: 1,
        };
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &self.rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * size.width),
                rows_per_image: Some(size.height),
            },
            size,
        );
        texture.create_view(&Default::default())
    }

    /// `picture_stage` on the CPU: the stage's display value (sRGB-encoded, 0–1) at `r`, for
    /// the picture's box centred on `centre` with half-size `half`, in a frame spanning `lo` to
    /// `hi` (all in the same units, x then y). The box is stretched about its centre, per axis,
    /// by the least factor ≥ 1 that makes it cover the frame; `r` maps through that into the
    /// blurred picture, read bilinearly with clamp-to-edge.
    pub fn display(
        &self,
        r: [f64; 2],
        centre: [f64; 2],
        half: [f64; 2],
        lo: [f64; 2],
        hi: [f64; 2],
    ) -> [f64; 3] {
        let step = f64::from(1u32 << LEVEL);
        let size = [self.picture.0 as f64, self.picture.1 as f64];
        let dims = [self.width as f64, self.height as f64];
        // The position in stage texels, texel centres at half-integers.
        let at: [f64; 2] = std::array::from_fn(|a| {
            let z = ((centre[a] - lo[a]).max(hi[a] - centre[a]) / half[a]).max(1.0);
            let uv = (0.5 + (r[a] - centre[a]) / (2.0 * half[a] * z)) * size[a] / (dims[a] * step);
            uv * dims[a] - 0.5
        });
        let texel = |i: f64, j: f64, c: usize| {
            let x = i.clamp(0.0, dims[0] - 1.0) as usize;
            let y = j.clamp(0.0, dims[1] - 1.0) as usize;
            f64::from(self.rgba[(y * self.width + x) * 4 + c]) / 255.0
        };
        let (i, j) = (at[0].floor(), at[1].floor());
        let (fx, fy) = (at[0] - i, at[1] - j);
        let s: [f64; 3] = std::array::from_fn(|c| {
            let top = texel(i, j, c) * (1.0 - fx) + texel(i + 1.0, j, c) * fx;
            let bottom = texel(i, j + 1.0, c) * (1.0 - fx) + texel(i + 1.0, j + 1.0, c) * fx;
            top * (1.0 - fy) + bottom * fy
        });
        let luma = 0.2126 * s[0] + 0.7152 * s[1] + 0.0722 * s[2];
        s.map(|v| (luma + (v - luma) * SATURATION) * GAIN)
    }
}

/// A separable blur of the `w × h` image `img` (row-major, `C` channels), clamp-to-edge: the
/// kernel `kx` across, then `ky` down, each of odd length and centred on its middle tap.
pub fn blur_separable<const C: usize>(
    img: &[[f64; C]],
    w: usize,
    h: usize,
    kx: &[f64],
    ky: &[f64],
) -> Vec<[f64; C]> {
    let pass = |src: &[[f64; C]], kernel: &[f64], horizontal: bool| -> Vec<[f64; C]> {
        let radius = (kernel.len() / 2) as isize;
        let mut out = vec![[0.0; C]; w * h];
        for j in 0..h {
            for i in 0..w {
                let mut sum = [0.0; C];
                for (n, k) in kernel.iter().enumerate() {
                    let d = n as isize - radius;
                    let (x, y) = if horizontal {
                        ((i as isize + d).clamp(0, w as isize - 1) as usize, j)
                    } else {
                        (i, (j as isize + d).clamp(0, h as isize - 1) as usize)
                    };
                    let c = src[y * w + x];
                    (0..C).for_each(|ch| sum[ch] += k * c[ch]);
                }
                out[j * w + i] = sum;
            }
        }
        out
    };
    pass(&pass(img, kx, true), ky, false)
}

/// The stage's sampler: linear, clamp-to-edge.
pub fn sampler(gpu: &Gpu, label: &str) -> wgpu::Sampler {
    gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 40 × 24 picture: the left half white, the right half black.
    fn halves() -> Stage {
        build(40, 24, |x, _| if x < 20 { [1.0; 3] } else { [0.0; 3] })
    }

    #[test]
    fn the_stage_is_the_picture_blurred_at_half_size() {
        let s = halves();
        assert_eq!((s.width, s.height, s.picture), (20, 12, (40, 24)));
        assert_eq!(s.rgba.len(), 20 * 12 * 4);
        let at = |i: usize, j: usize| s.rgba[(j * s.width + i) * 4];
        // A ramp from the white side to the black side, the same on every row, with no hard
        // edge: σ is 8 stage texels, wider than the edge's 10 texels to either side.
        for j in 0..12 {
            for i in 1..20 {
                assert!(at(i, j) <= at(i - 1, j), "({i}, {j}) rises");
                assert!(at(i - 1, j) - at(i, j) <= 16, "({i}, {j}) steps");
                assert_eq!(at(i, j), at(i, 0), "({i}, {j}) differs down the column");
            }
        }
        assert!(
            at(0, 0) > 200 && at(19, 0) < 130,
            "{} {}",
            at(0, 0),
            at(19, 0)
        );
        assert!(
            s.rgba
                .chunks(4)
                .all(|p| p[0] == p[1] && p[1] == p[2] && p[3] == 255)
        );
    }

    /// `picture_stage` in `picture.wgsl` tones with the same constants as [`Stage::display`].
    #[test]
    fn the_wgsl_uses_the_same_constants() {
        for line in [
            format!("const PICTURE_STAGE_GAIN: f32 = {GAIN:?};"),
            format!("const PICTURE_STAGE_SATURATION: f32 = {SATURATION:?};"),
            format!(
                "const PICTURE_STAGE_STEP: f32 = {:?};",
                f64::from(1u32 << LEVEL)
            ),
        ] {
            assert!(crate::WGSL.contains(&line), "{line}");
        }
    }

    #[test]
    fn a_flat_picture_gives_a_flat_stage() {
        let s = build(9, 5, |_, _| [0.25, 0.5, 0.75]);
        assert_eq!((s.width, s.height), (5, 3));
        let want = [0.25f32, 0.5, 0.75].map(|v| (255.0 * srgb::encode(v)).round() as u8);
        for p in s.rgba.chunks(4) {
            assert_eq!(p[..3], want);
        }
    }

    /// `display` is a fifth of the blurred picture's display value, a grey picture's grey.
    #[test]
    fn display_tones_the_blurred_picture() {
        let s = halves();
        let (centre, half) = ([20.0, 12.0], [20.0, 12.0]);
        // A frame that is the picture's own box: no stretch. A texel centre reads that texel.
        let (lo, hi) = ([0.0, 0.0], [40.0, 24.0]);
        for i in [0usize, 7, 19] {
            let d = s.display([2.0 * i as f64 + 1.0, 5.0], centre, half, lo, hi);
            let want = f64::from(s.rgba[i * 4]) / 255.0 * GAIN;
            for c in d {
                assert!((c - want).abs() < 1e-12, "texel {i}: {c} against {want}");
            }
        }
        // Outside the picture the edge texel continues.
        let d = s.display([-30.0, -9.0], centre, half, lo, hi);
        assert!((d[0] - f64::from(s.rgba[0]) / 255.0 * GAIN).abs() < 1e-12);
        // A frame three times as wide stretches the box three times about its centre: the
        // frame's left edge reads the picture's left edge, and r = 20 still reads the middle.
        let (lo, hi) = ([-40.0, 0.0], [80.0, 24.0]);
        let edge = s.display([-39.0, 5.0], centre, half, lo, hi);
        let near = s.display(
            [1.0 / 3.0, 5.0],
            [20.0, 12.0],
            half,
            [0.0, 0.0],
            [40.0, 24.0],
        );
        assert!((edge[0] - near[0]).abs() < 1e-12, "{edge:?} {near:?}");
        let middle = s.display([20.0, 5.0], centre, half, lo, hi);
        let want = (f64::from(s.rgba[9 * 4]) + f64::from(s.rgba[10 * 4])) / 2.0 / 255.0 * GAIN;
        assert!((middle[0] - want).abs() < 1e-12);
    }

    /// A coloured stage keeps `SATURATION` of its chroma about its luma.
    #[test]
    fn display_desaturates() {
        let s = build(8, 8, |_, _| [1.0, 0.0, 0.0]);
        let d = s.display([4.0, 4.0], [4.0, 4.0], [4.0, 4.0], [0.0, 0.0], [8.0, 8.0]);
        let luma = 0.2126;
        assert!((d[0] - (luma + (1.0 - luma) * SATURATION) * GAIN).abs() < 1e-9);
        assert!((d[1] - (luma - luma * SATURATION) * GAIN).abs() < 1e-9);
        assert_eq!(d[1], d[2]);
    }
}
