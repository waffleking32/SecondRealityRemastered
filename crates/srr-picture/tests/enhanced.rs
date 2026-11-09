//! `Enhanced` allocation, `from_art`, and `picture_sample` on the GPU.

use srr_gpu::{COLOR_FORMAT, Gpu, read_f16, render_to_rgba, require_adapter, srgb};
use srr_picture::Enhanced;
use srr_picture::mips::mip_chain;

#[test]
fn new_has_the_scale_size_and_a_full_chain() {
    let Some(gpu) = require_adapter() else { return };
    let e = Enhanced::new(&gpu, (320, 400), 4);
    assert_eq!(e.size(), (1280, 1600));
    assert_eq!(e.picture(), (320, 400));
    assert_eq!(e.scale(), 4);
    assert_eq!(e.mip_levels(), 11);
    assert_eq!(e.lod_bias(), 2.0);
    assert!(e.edge_texture().is_some());
    assert!(e.deband_texture().is_some());
}

#[test]
fn target_has_no_scratch() {
    let Some(gpu) = require_adapter() else { return };
    let e = Enhanced::target(&gpu, (1280, 1900));
    assert_eq!(e.scale(), 1);
    assert_eq!(e.mip_levels(), 11);
    assert!(e.edge_texture().is_none());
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
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 8, 4);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&data).unwrap();
    out
}

const PROBE: &str = r"
@group(0) @binding(0) var tex: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// One output pixel per picture texel, sampled at its centre.
@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (floor(p.xy) + 0.5) / vec2<f32>(4.0, 2.0);
    return picture_sample(tex, samp, uv, 0.0);
}

// Left of the picture: the clamp sampler gives column 0.
@fragment
fn fs_outside(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    return picture_sample(tex, samp, vec2<f32>(-0.3, (floor(p.y) + 0.5) / 2.0), 0.0);
}
";

fn probe(gpu: &Gpu, e: &Enhanced, entry: &str) -> Vec<u8> {
    let device = &gpu.device;
    let source = srgb::with_wgsl(&srr_picture::with_wgsl(PROBE));
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("picture probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("picture probe"),
        layout: None,
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets: &[Some(COLOR_FORMAT.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("picture probe"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(e.view()),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    render_to_rgba(gpu, 4, 2, |enc, target| {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("picture probe"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipe);
        pass.set_bind_group(0, &group, &[]);
        pass.draw(0..3, 0..1);
    })
}

#[test]
fn picture_sample_at_texel_centres_is_the_texel() {
    let Some(gpu) = require_adapter() else { return };
    let png = art_png();
    let e = Enhanced::from_art(&gpu, &png, (4, 2), true).unwrap();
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

#[test]
fn from_art_rejects_a_wrong_size_and_depth() {
    let Some(gpu) = require_adapter() else { return };
    let err = Enhanced::from_art(&gpu, &art_png(), (3, 2), true)
        .err()
        .unwrap();
    assert!(err.to_string().contains("multiple"), "{err}");
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 4, 2);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Sixteen);
    enc.write_header()
        .unwrap()
        .write_image_data(&[0u8; 4 * 2 * 8])
        .unwrap();
    let err = Enhanced::from_art(&gpu, &out, (2, 1), true).err().unwrap();
    assert!(err.to_string().contains("8-bit"), "{err}");
}
