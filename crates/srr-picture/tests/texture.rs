//! `PictureTexture` allocation, `from_art`, and `picture_sample` on the GPU.

mod common;

use common::{ALL_SCALES, checker_png, encode_png};
use srr_gpu::{
    COLOR_FORMAT, Gpu, draw_fullscreen, fullscreen_pipeline, read_f16, render_to_rgba,
    require_adapter, srgb,
};
use srr_picture::PictureTexture;
use srr_picture::mips::mip_chain;

#[test]
fn new_is_the_pictures_size_with_a_full_chain() {
    let Some(gpu) = require_adapter() else { return };
    let e = PictureTexture::new(&gpu, (320, 400));
    assert_eq!(e.size(), (320, 400));
    assert_eq!(e.picture(), (320, 400));
    assert_eq!(e.scale(), 1);
    assert_eq!(e.mip_levels(), 9);
    assert_eq!(e.lod_bias(), 0.0);
    assert_eq!(PictureTexture::new(&gpu, (1280, 1900)).mip_levels(), 11);
    assert_eq!(PictureTexture::new(&gpu, (1, 1)).mip_levels(), 1);
}

/// The art: 4 columns x 2 rows of 2x2 blocks, R=G=B = 0, 85, 170, 255 across the columns; both
/// rows repeat the colours and are fully opaque (alpha 255).
fn art_png() -> Vec<u8> {
    let mut data = Vec::new();
    for _ in 0..4 {
        for x in 0..8 {
            let v = (x / 2) as u8 * 85;
            data.extend_from_slice(&[v, v, v, 255]);
        }
    }
    encode_png(8, 4, &data)
}

const PROBE: &str = r"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

// One output pixel per picture texel, sampled at its centre.
@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (floor(p.xy) + 0.5) / vec2<f32>(4.0, 2.0);
    return picture_sample(tex, samp, uv, 0.0);
}

// Left of the picture: the clamp sampler gives column 0.
// Block centres (the centres of level 1's texels) at lod 1, and the top-left texel centre of
// each block (where level 0 is the texel, not the mean) at lods 0, 0.5, 3 and 9 (above the top).
fn at_block(p: vec4<f32>, lod: f32) -> vec4<f32> {
    return picture_sample(tex, samp, (floor(p.xy) + 0.5) / vec2<f32>(4.0, 2.0), lod);
}
fn at_texel(p: vec4<f32>, lod: f32) -> vec4<f32> {
    return picture_sample(tex, samp, (floor(p.xy) * 2.0 + 0.5) / vec2<f32>(8.0, 4.0), lod);
}
@fragment
fn fs_block_lod1(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return at_block(p, 1.0); }
@fragment
fn fs_lod0(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return at_texel(p, 0.0); }
@fragment
fn fs_lod1(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return at_texel(p, 1.0); }
@fragment
fn fs_lod_half(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return at_texel(p, 0.5); }
@fragment
fn fs_lod3(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return at_texel(p, 3.0); }
@fragment
fn fs_lod9(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> { return at_texel(p, 9.0); }

// picture_lod of known derivatives, as a grey of lod / 4 (sRGB-encoded value).
@fragment
fn fs_lod_fn(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    _ = textureNumLevels(tex);
    _ = samp;
    let size = vec2<f32>(8.0, 4.0);
    var l = 0.0;
    switch (i32(p.x)) {
        case 0: { l = picture_lod(vec2<f32>(0.125, 0.0), vec2<f32>(0.0, 0.25), size); }
        case 1: { l = picture_lod(vec2<f32>(0.25, 0.0), vec2<f32>(0.0, 0.5), size); }
        case 2: { l = picture_lod(vec2<f32>(0.5, 0.0), vec2<f32>(0.0, 0.25), size); }
        default: { l = picture_lod(vec2<f32>(0.0, 0.0), vec2<f32>(0.0, 0.0), size); }
    }
    return vec4<f32>(srgb_decode(vec3<f32>(l / 4.0)), 1.0);
}

@fragment
fn fs_outside(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return picture_sample(tex, samp, vec2<f32>(-0.3, (floor(p.y) + 0.5) / 2.0), 0.0);
}
";

fn probe(gpu: &Gpu, e: &PictureTexture, entry: &str) -> Vec<u8> {
    let device = &gpu.device;
    let source = srr_picture::with_wgsl(PROBE);
    let pipe = fullscreen_pipeline(gpu, "picture probe", &source, entry, COLOR_FORMAT);
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let group = srr_gpu::bind_group(
        device,
        "picture probe",
        &pipe.get_bind_group_layout(0),
        &[
            wgpu::BindingResource::TextureView(e.view()),
            wgpu::BindingResource::Sampler(&sampler),
        ],
    );
    render_to_rgba(gpu, 4, 2, |enc, target| {
        draw_fullscreen(enc, &target.view, &pipe, Some(&group));
    })
}

#[test]
fn picture_sample_at_texel_centres_is_the_texel() {
    let Some(gpu) = require_adapter() else { return };
    let png = art_png();
    let e = PictureTexture::from_art(&gpu, &png, (4, 2), true, ALL_SCALES).unwrap();
    assert_eq!((e.size(), e.scale(), e.mip_levels()), ((8, 4), 2, 4));

    // Lod 0: the texel (display value v/255 survives the tonemap's sRGB encode).
    let px = probe(&gpu, &e, "fs");
    for (i, p) in px.as_chunks::<4>().0.iter().enumerate() {
        let v = (i % 4) as i32 * 85;
        for c in &p[..3] {
            assert!((i32::from(*c) - v).abs() <= 1, "pixel {i}: {p:?}, want {v}");
        }
        assert_eq!(p[3], 255);
    }

    // Clamp: uv.x < 0 gives column 0, black.
    let px = probe(&gpu, &e, "fs_outside");
    assert!(
        px.as_chunks::<4>()
            .0
            .iter()
            .all(|p| p[..3].iter().all(|&c| c <= 1))
    );

    // Level 1 is the CPU chain's, within 1/1024.
    let (w, h, lv1) = read_f16(&gpu, e.texture(), 1);
    assert_eq!((w, h), (4, 2));
    let texels: Vec<[f32; 4]> = (0..32)
        .map(|i| {
            let v = srgb::decode(((i % 8) / 2) as f32 * 85.0 / 255.0);
            [v, v, v, 1.0]
        })
        .collect();
    let chain = mip_chain(&texels, 8, 4);
    for (i, t) in chain[1].iter().enumerate() {
        for c in 0..4 {
            assert!(
                (lv1[i * 4 + c] - t[c]).abs() < 1.0 / 1024.0,
                "level 1 texel {i}"
            );
        }
    }
}

/// The caller's rule wins: art at a multiple it does not allow is refused (the landscape band
/// must be 2x, 4x or 8x, since the canvas reads its 2x level).
#[test]
fn from_art_refuses_a_multiple_the_slot_does_not_allow() {
    let Some(gpu) = require_adapter() else { return };
    let err = PictureTexture::from_art(&gpu, &art_png(), (4, 2), true, &[4, 8])
        .err()
        .unwrap();
    assert!(err.to_string().contains("multiple ([4, 8])"), "{err}");
    assert!(PictureTexture::from_art(&gpu, &art_png(), (4, 2), true, &[2]).is_ok());
}

fn texel(px: &[u8], i: usize) -> [u8; 3] {
    [px[i * 4], px[i * 4 + 1], px[i * 4 + 2]]
}

#[test]
fn picture_sample_blends_levels_and_clamps_the_lod() {
    let Some(gpu) = require_adapter() else { return };
    let e = PictureTexture::from_art(&gpu, &checker_png(), (4, 2), true, ALL_SCALES).unwrap();
    let lod0 = probe(&gpu, &e, "fs_lod0");
    let block1 = probe(&gpu, &e, "fs_block_lod1");
    let lod1 = probe(&gpu, &e, "fs_lod1");
    let half = probe(&gpu, &e, "fs_lod_half");
    let lod3 = probe(&gpu, &e, "fs_lod3");
    let lod9 = probe(&gpu, &e, "fs_lod9");
    let near = |a: u8, b: f32, tol: f32| (f32::from(a) - b).abs() <= tol;
    // Lod 1 at a level-1 texel centre is the 2x2 mean, in linear light.
    for i in 0..8 {
        let c = (i % 4) as f32 * 60.0;
        let mean = (srgb::decode(c / 255.0) + srgb::decode((255.0 - c) / 255.0)) / 2.0;
        let want = srgb::encode(mean) * 255.0;
        assert!(near(texel(&block1, i)[0], want, 1.0), "lod 1 pixel {i}");
    }
    // The checker is not flat at lod 0 (the texel, not the mean), so the levels differ.
    assert!((0..8).all(|i| texel(&lod0, i)[0].abs_diff(texel(&block1, i)[0]) >= 8));
    // Lod 0.5 is the linear-light mix of the two levels.
    for i in 0..8 {
        for ch in 0..3 {
            let lin = |v: &[u8]| srgb::decode(f32::from(v[i * 4 + ch]) / 255.0);
            let want = srgb::encode((lin(&lod0) + lin(&lod1)) / 2.0) * 255.0;
            assert!(near(half[i * 4 + ch], want, 2.0), "lod 0.5 pixel {i}");
        }
    }
    // Above the top level (3), the lod clamps to it.
    for (a, b) in lod9.iter().zip(&lod3) {
        assert!(a.abs_diff(*b) <= 1);
    }
}

#[test]
fn picture_lod_is_the_log_of_the_larger_footprint() {
    let Some(gpu) = require_adapter() else { return };
    let e = PictureTexture::new(&gpu, (8, 4));
    let px = probe(&gpu, &e, "fs_lod_fn");
    // Footprints 1, 2, 4 and 0 texels: lods 0, 1, 2 and 0 (the minimum), as lod / 4 * 255.
    for (i, want) in [0.0, 63.75, 127.5, 0.0].into_iter().enumerate() {
        assert!(
            (f32::from(texel(&px, i)[0]) - want).abs() <= 1.0,
            "case {i}: {:?}",
            texel(&px, i)
        );
    }
}

/// A 2x2 picture at 2x: 4x4 art whose texels all differ (red across columns, blue down rows,
/// alpha 255 on the upper two rows and 128 on the lower two), so a flip, a transpose or a wrong
/// row stride shows; colour is premultiplied only when alpha is read.
#[test]
fn from_art_keeps_each_texel_in_place_and_premultiplies_only_when_alpha_is_wanted() {
    let Some(gpu) = require_adapter() else { return };
    let texel = |x: usize, y: usize| -> [u8; 4] {
        let a = if y < 2 { 255 } else { 128 };
        [
            (40 * x + 10 * y) as u8,
            200 - 40 * x as u8,
            (30 + 20 * y) as u8,
            a,
        ]
    };
    let data: Vec<u8> = (0..16).flat_map(|i| texel(i % 4, i / 4)).collect();
    let png = encode_png(4, 4, &data);
    for alpha in [true, false] {
        let e = PictureTexture::from_art(&gpu, &png, (2, 2), alpha, ALL_SCALES).unwrap();
        assert_eq!((e.size(), e.scale()), ((4, 4), 2));
        let (w, h, v) = read_f16(&gpu, e.texture(), 0);
        assert_eq!((w, h), (4, 4));
        for i in 0..16 {
            let p = texel(i % 4, i / 4);
            let a = if alpha { f32::from(p[3]) / 255.0 } else { 1.0 };
            let rgb = [0, 1, 2].map(|c| srgb::decode(f32::from(p[c]) / 255.0) * a);
            let want = [rgb[0], rgb[1], rgb[2], a];
            for c in 0..4 {
                assert!(
                    (v[i * 4 + c] - want[c]).abs() < 1.0 / 1024.0,
                    "alpha={alpha} texel ({}, {}) channel {c}: {} vs {}",
                    i % 4,
                    i / 4,
                    v[i * 4 + c],
                    want[c]
                );
            }
        }
    }
}
