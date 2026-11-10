//! The CPU reference upscaler and the PNG and montage helpers.

use std::{fs::File, io::BufWriter, path::Path};

use anyhow::Context;

/// An 8-bit RGB image.
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    pub data: Vec<u8>,
}

impl Rgb {
    /// Writes an 8-bit RGB PNG with the sRGB intent (as `srr_gpu::golden` does).
    pub fn write(&self, path: &Path) -> anyhow::Result<()> {
        write_png(path, self.w, self.h, png::ColorType::Rgb, &self.data)
    }

    /// The `w` x `h` window at (`x`, `y`), clipped to the image.
    pub fn crop(&self, x: usize, y: usize, w: usize, h: usize) -> Rgb {
        let (w, h) = (
            w.min(self.w.saturating_sub(x)),
            h.min(self.h.saturating_sub(y)),
        );
        let mut data = Vec::with_capacity(w * h * 3);
        for row in y..y + h {
            data.extend_from_slice(&self.data[(row * self.w + x) * 3..(row * self.w + x + w) * 3]);
        }
        Rgb { w, h, data }
    }

    /// Nearest-neighbour enlargement by the integer `k`.
    pub fn zoom(&self, k: usize) -> Rgb {
        let mut data = Vec::with_capacity(self.data.len() * k * k);
        for y in 0..self.h * k {
            for x in 0..self.w * k {
                let i = ((y / k) * self.w + x / k) * 3;
                data.extend_from_slice(&self.data[i..i + 3]);
            }
        }
        Rgb {
            w: self.w * k,
            h: self.h * k,
            data,
        }
    }

    /// `self` left, `right` right, with a 16-pixel black gutter.
    pub fn beside(&self, right: &Rgb) -> Rgb {
        const GUTTER: usize = 16;
        let (w, h) = (self.w + GUTTER + right.w, self.h.max(right.h));
        let mut data = vec![0u8; w * h * 3];
        for (img, x0) in [(self, 0), (right, self.w + GUTTER)] {
            for y in 0..img.h {
                let dst = (y * w + x0) * 3;
                data[dst..dst + img.w * 3]
                    .copy_from_slice(&img.data[y * img.w * 3..(y + 1) * img.w * 3]);
            }
        }
        Rgb { w, h, data }
    }
}

/// A grey 8-bit PNG.
pub fn write_grey(path: &Path, w: usize, h: usize, grey: &[u8]) -> anyhow::Result<()> {
    write_png(path, w, h, png::ColorType::Grayscale, grey)
}

fn write_png(
    path: &Path,
    w: usize,
    h: usize,
    color: png::ColorType,
    data: &[u8],
) -> anyhow::Result<()> {
    let file = File::create(path).with_context(|| format!("create {}", path.display()))?;
    let mut enc = png::Encoder::new(BufWriter::new(file), w as u32, h as u32);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    enc.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = enc.write_header()?;
    writer.write_image_data(data)?;
    writer.finish()?;
    Ok(())
}

/// Catmull-Rom weights of the four taps around a point `t` past the second.
fn weights(t: f32) -> [f32; 4] {
    let (t2, t3) = (t * t, t * t * t);
    [
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    ]
}

/// `src` (w x h, linear premultiplied RGBA) upscaled by `scale` with a 16-tap Catmull-Rom whose
/// taps are clamped to the picture and whose result is clamped per channel to the range of the
/// 2x2 nearest taps (no ringing). Returns linear RGBA.
pub fn catmull_rom(src: &[[f32; 4]], w: usize, h: usize, scale: usize) -> Vec<[f32; 4]> {
    let tap = |x: isize, y: isize| {
        src[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize]
    };
    let mut out = Vec::with_capacity(w * h * scale * scale);
    for oy in 0..h * scale {
        let v = (oy as f32 + 0.5) / scale as f32 - 0.5;
        let (iy, wy) = (v.floor(), weights(v - v.floor()));
        for ox in 0..w * scale {
            let u = (ox as f32 + 0.5) / scale as f32 - 0.5;
            let (ix, wx) = (u.floor(), weights(u - u.floor()));
            let mut acc = [0.0f32; 4];
            for (j, wj) in wy.iter().enumerate() {
                for (i, wi) in wx.iter().enumerate() {
                    let p = tap(ix as isize + i as isize - 1, iy as isize + j as isize - 1);
                    for c in 0..4 {
                        acc[c] += p[c] * wi * wj;
                    }
                }
            }
            let near = [
                tap(ix as isize, iy as isize),
                tap(ix as isize + 1, iy as isize),
                tap(ix as isize, iy as isize + 1),
                tap(ix as isize + 1, iy as isize + 1),
            ];
            for c in 0..4 {
                let lo = near.iter().map(|p| p[c]).fold(f32::MAX, f32::min);
                let hi = near.iter().map(|p| p[c]).fold(f32::MIN, f32::max);
                acc[c] = acc[c].clamp(lo, hi);
            }
            out.push(acc);
        }
    }
    out
}
