//! Shared helpers of the picture tests: upload an index picture, run the enhancer or the scale-1
//! decode, read back; PNG encoding for the art tests.

#![allow(dead_code, reason = "each test file uses a subset")]

use srr_gpu::{Gpu, read_f16};
use srr_picture::{Enhanced, Enhancer, Input, MaskRule, Palette, Tuning};

/// What one enhancer run produced.
pub struct Run {
    /// Level 0 of the output.
    pub out: Vec<[f32; 4]>,
    /// The output's size.
    pub size: (u32, u32),
    /// The edge map `E` (picture size).
    pub e: Vec<f32>,
    /// The de-banded `S` (picture size).
    pub s: Vec<[f32; 4]>,
}

fn quads(v: &[f32]) -> Vec<[f32; 4]> {
    v.as_chunks::<4>().0.to_vec()
}

/// Uploads `indices` (w x h, `R8Uint`, or `Rg8Uint` when `green` is Some(w x h flags)), runs the
/// enhancer at `scale`, reads back level 0, E and S.
#[allow(clippy::too_many_arguments)]
pub fn enhance(
    gpu: &Gpu,
    w: u32,
    h: u32,
    indices: &[u8],
    green: Option<&[u8]>,
    palette: &Palette,
    mask: MaskRule,
    cutout: bool,
    scale: u32,
) -> Run {
    enhance_tuned(
        gpu,
        w,
        h,
        indices,
        green,
        palette,
        mask,
        cutout,
        scale,
        &Tuning::default(),
    )
}

/// [`enhance`] with an explicit tuning.
#[allow(clippy::too_many_arguments)]
pub fn enhance_tuned(
    gpu: &Gpu,
    w: u32,
    h: u32,
    indices: &[u8],
    green: Option<&[u8]>,
    palette: &Palette,
    mask: MaskRule,
    cutout: bool,
    scale: u32,
    tuning: &Tuning,
) -> Run {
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
    let enhanced = Enhanced::new(gpu, (w, h), scale);
    let enhancer = Enhancer::with_tuning(gpu, tuning);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enhancer.run(
        gpu,
        &mut enc,
        &Input {
            index: &view,
            size: (w, h),
            mask,
            cutout,
        },
        palette,
        &enhanced,
    );
    gpu.queue.submit([enc.finish()]);
    let (ow, oh, out) = read_f16(gpu, enhanced.texture(), 0);
    let (_, _, e) = read_f16(gpu, enhanced.edge_texture().unwrap(), 0);
    let (_, _, s) = read_f16(gpu, enhanced.deband_texture().unwrap(), 0);
    Run {
        out: quads(&out),
        size: (ow, oh),
        e,
        s: quads(&s),
    }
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
/// them at scale 1 (sharp-pixels spec §3.1) and returns the `Enhanced` with its level 0 read back.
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
) -> (Enhanced, Vec<[f32; 4]>) {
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
    let enhanced = Enhanced::new(gpu, (w, h), 1);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    Enhancer::new(gpu).run(
        gpu,
        &mut enc,
        &Input {
            index: &view,
            size: (w, h),
            mask,
            cutout,
        },
        palette,
        &enhanced,
    );
    gpu.queue.submit([enc.finish()]);
    let (ow, oh, out) = read_f16(gpu, enhanced.texture(), 0);
    assert_eq!((ow, oh), (w, h));
    (enhanced, quads(&out))
}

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
