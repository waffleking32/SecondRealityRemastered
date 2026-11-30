//! Shared helpers of the picture tests: upload an index picture, decode it, read it back; PNG
//! encoding for the art tests.

#![allow(dead_code, reason = "each test file uses a subset")]

use srr_gpu::{Gpu, read_f16};
use srr_picture::{Input, MaskRule, Palette, PictureDecoder, PictureTexture};

fn quads(v: &[f32]) -> Vec<[f32; 4]> {
    v.as_chunks::<4>().0.to_vec()
}

/// A `w` x `h` texture of `format` holding `data` (tightly packed).
pub fn upload(
    gpu: &Gpu,
    w: u32,
    h: u32,
    format: wgpu::TextureFormat,
    data: &[u8],
) -> wgpu::Texture {
    let bpp = data.len() as u32 / (w * h);
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test index"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        tex.as_image_copy(),
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * bpp),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    tex
}

/// A grey of 6-bit level `v`.
pub fn grey6(v: f32) -> [f32; 3] {
    [v, v, v]
}

/// A palette whose entries `0..greys.len()` are the given greys (6-bit), the rest black.
pub fn grey_palette(greys: &[f32]) -> Palette {
    let mut p = [[0.0f32; 3]; 256];
    for (e, &g) in p.iter_mut().zip(greys) {
        *e = grey6(g);
    }
    Palette::from_6bit_f32(&p)
}

/// Uploads `indices` (w x h, `R8Uint`, or `Rg8Uint` when `green` is Some(w x h flags)), decodes
/// them (sharp-pixels spec §3.1) and returns the `PictureTexture` with its level 0 read back.
#[allow(clippy::too_many_arguments)]
pub fn decode(
    gpu: &Gpu,
    w: u32,
    h: u32,
    indices: &[u8],
    green: Option<&[u8]>,
    palette: &Palette,
    mask: MaskRule,
    cutout: bool,
) -> (PictureTexture, Vec<[f32; 4]>) {
    assert_eq!(indices.len(), (w * h) as usize);
    let (format, data): (_, Vec<u8>) = match green {
        Some(g) => (
            wgpu::TextureFormat::Rg8Uint,
            indices.iter().zip(g).flat_map(|(&i, &g)| [i, g]).collect(),
        ),
        None => (wgpu::TextureFormat::R8Uint, indices.to_vec()),
    };
    let tex = upload(gpu, w, h, format, &data);
    let view = tex.create_view(&Default::default());
    let texture = PictureTexture::new(gpu, (w, h));
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    PictureDecoder::new(gpu).run(
        gpu,
        &mut enc,
        &Input {
            index: &view,
            size: (w, h),
            mask,
            cutout,
        },
        palette,
        &texture,
    );
    gpu.queue.submit([enc.finish()]);
    let (ow, oh, out) = read_f16(gpu, texture.texture(), 0);
    assert_eq!((ow, oh), (w, h));
    (texture, quads(&out))
}

/// Every multiple replacement art may have, for tests that take any.
pub const ALL_SCALES: &[u32] = &[2, 3, 4, 5, 6, 7, 8];

/// An 8-bit RGBA PNG of `w` x `h`.
pub fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
    out
}

/// Art for a 4x2 picture at 2x: each 2x2 block is a checker of two greys, `60c` and `255 - 60c`
/// for block column `c`, so level 1 (their mean) differs from every level-0 texel.
pub fn checker_png() -> Vec<u8> {
    let mut data = Vec::new();
    for y in 0..4 {
        for x in 0..8 {
            let c = (x / 2) as u8 * 60;
            let v = if (x + y) % 2 == 0 { c } else { 255 - c };
            data.extend_from_slice(&[v, v, v, 255]);
        }
    }
    encode_png(8, 4, &data)
}
