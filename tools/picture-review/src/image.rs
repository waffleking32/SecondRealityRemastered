//! The CPU reference resampler and the PNG and montage helpers.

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

/// Writes an 8-bit RGBA PNG (straight alpha) with the sRGB intent.
pub fn write_rgba(path: &Path, w: usize, h: usize, data: &[u8]) -> anyhow::Result<()> {
    write_png(path, w, h, png::ColorType::Rgba, data)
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

/// `src` (w x h, linear premultiplied RGBA) resized to `ow` x `oh` with a 16-tap Catmull-Rom whose
/// taps are clamped to the picture and whose result is clamped per channel to the range of the
/// 2x2 nearest taps (no ringing): the filtered picture, `picture_sample` at level 0. Meant for
/// enlarging (there is no pre-filter). Returns linear RGBA.
pub fn catmull_rom(src: &[[f32; 4]], w: usize, h: usize, ow: usize, oh: usize) -> Vec<[f32; 4]> {
    let tap = |x: isize, y: isize| {
        src[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize]
    };
    let mut out = Vec::with_capacity(ow * oh);
    for oy in 0..oh {
        let v = (oy as f32 + 0.5) * h as f32 / oh as f32 - 0.5;
        let (iy, wy) = (v.floor(), weights(v - v.floor()));
        for ox in 0..ow {
            let u = (ox as f32 + 0.5) * w as f32 / ow as f32 - 0.5;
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

#[cfg(test)]
mod tests {
    use super::*;

    fn picture() -> Vec<[f32; 4]> {
        (0..12).map(|i| [i as f32 / 11.0, 0.5, 0.0, 1.0]).collect()
    }

    #[test]
    fn the_same_size_is_the_picture() {
        let src = picture();
        let out = catmull_rom(&src, 4, 3, 4, 3);
        for (o, s) in out.iter().zip(&src) {
            for c in 0..4 {
                assert!((o[c] - s[c]).abs() < 1e-6, "{o:?} vs {s:?}");
            }
        }
    }

    /// A fractional size: the output has that size, stays inside the picture's range (no
    /// ringing), and an output pixel centred on a source pixel's centre is that pixel.
    #[test]
    fn a_fractional_size_stays_in_range_and_keeps_centres() {
        let src = picture();
        // 4 x 3 to 10 x 9: 2.5 output pixels a column, 3 a row.
        let out = catmull_rom(&src, 4, 3, 10, 9);
        assert_eq!(out.len(), 90);
        for o in &out {
            assert!((0.0..=1.0).contains(&o[0]) && (o[1] - 0.5).abs() < 1e-6 && o[3] == 1.0);
        }
        // 4 x 3 to 12 x 9: output (1, 1) is source (0, 0)'s centre, (4, 4) is (1, 1)'s.
        let out = catmull_rom(&src, 4, 3, 12, 9);
        assert!((out[12 + 1][0] - src[0][0]).abs() < 1e-6);
        assert!((out[4 * 12 + 4][0] - src[4 + 1][0]).abs() < 1e-6);
    }
}
