//! Headless GPU tests: clears go through the float target, tonemap and readback.

use srr_gpu::{Gpu, Readback, Target, Tonemap, render_to_rgba, require_adapter};

fn clear(enc: &mut wgpu::CommandEncoder, t: &Target, rgba: [f64; 4]) {
    let (view, resolve) = match &t.msaa_view {
        Some(msaa) => (msaa, Some(&t.view)),
        None => (&t.view, None),
    };
    let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("test clear"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: resolve,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color {
                    r: rgba[0],
                    g: rgba[1],
                    b: rgba[2],
                    a: rgba[3],
                }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}

#[test]
fn a_cleared_target_reads_back_as_its_srgb_colour() {
    let Some(gpu) = require_adapter() else { return };
    let px = render_to_rgba(&gpu, 64, 36, |enc, t| clear(enc, t, [0.5, 0.0, 1.0, 1.0]));
    assert_eq!(px.len(), 64 * 36 * 4);
    assert_eq!(&px[..4], &[188, 0, 255, 255]); // linear 0.5 -> sRGB 188
    assert!(px.chunks(4).all(|p| p == [188, 0, 255, 255]));
}

#[test]
fn readback_strips_row_padding_at_awkward_widths() {
    let Some(gpu) = require_adapter() else { return };
    for (w, h) in [(1081, 3), (65, 2), (1, 1)] {
        let px = render_to_rgba(&gpu, w, h, |enc, t| clear(enc, t, [1.0, 1.0, 1.0, 1.0]));
        assert_eq!(px.len(), (w * h * 4) as usize);
        assert!(px.iter().all(|&b| b == 255));
    }
}

#[test]
fn values_above_one_are_clamped() {
    let Some(gpu) = require_adapter() else { return };
    let px = render_to_rgba(&gpu, 8, 8, |enc, t| clear(enc, t, [4.0, -1.0, 0.0, 1.0]));
    assert!(px.chunks(4).all(|p| p == [255, 0, 0, 255]));
}

#[test]
fn an_msaa_target_resolves_into_its_view() {
    let Some(gpu) = require_adapter() else { return };
    let t = Target::new(&gpu, 16, 8, 4);
    assert!(t.msaa_view.is_some());
    assert_eq!((t.width(), t.height()), (16, 8));
    let t1 = Target::new(&gpu, 16, 8, 1);
    assert!(t1.msaa_view.is_none());
    let px = rgba_of(&gpu, &t, false, |enc, t| {
        clear(enc, t, [0.0, 1.0, 0.0, 1.0])
    });
    assert!(px.chunks(4).all(|p| p == [0, 255, 0, 255]));
}

#[test]
fn dither_moves_values_by_at_most_one_step() {
    let Some(gpu) = require_adapter() else { return };
    // Linear 0.2140 encodes to sRGB ~127.5/255, the worst case for rounding.
    let t = Target::new(&gpu, 8, 8, 1);
    let plain = rgba_of(&gpu, &t, false, |enc, t| {
        clear(enc, t, [0.2140, 0.2140, 0.2140, 1.0])
    });
    let dith = rgba_of(&gpu, &t, true, |enc, t| {
        clear(enc, t, [0.2140, 0.2140, 0.2140, 1.0])
    });
    assert!(
        plain
            .chunks(4)
            .all(|p| p[..3].iter().all(|&c| c == plain[0]))
    );
    let mut seen = std::collections::BTreeSet::new();
    for (a, b) in plain.iter().zip(&dith) {
        assert!((*a as i32 - *b as i32).abs() <= 1);
        seen.insert(*b);
    }
    // The 4x4 pattern must actually split values on either side of the midpoint.
    assert!(seen.len() >= 2, "dither had no effect: {seen:?}");
}

#[test]
fn the_ring_returns_frames_in_submit_order() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (33, 5);
    let target = Target::new(&gpu, w, h, 1);
    let tonemap = Tonemap::new(&gpu, wgpu::TextureFormat::Rgba8Unorm);
    let out = rgba8_texture(&gpu, w, h, wgpu::TextureFormat::Rgba8Unorm);
    let out_view = out.create_view(&Default::default());
    let mut ring = Readback::new(&gpu, w, h);
    let mut got = Vec::new();
    for frame in 0..10u64 {
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        // Red channel carries the frame index (sRGB 1.0 -> 255, so use pure 0/1 per bit).
        let v = frame as f64 / 9.0;
        clear(&mut enc, &target, [1.0, v, 0.0, 1.0]);
        tonemap.run(&gpu, &mut enc, &target, &out_view, false);
        ring.submit(&gpu, enc, &out, frame);
        if frame % 3 == 0 {
            while let Some(f) = ring.next_ready(&gpu, false) {
                got.push(f);
            }
        }
    }
    while let Some(f) = ring.next_ready(&gpu, true) {
        got.push(f);
    }
    let idx: Vec<u64> = got.iter().map(|(i, _)| *i).collect();
    assert_eq!(idx, (0..10).collect::<Vec<_>>());
    let mut last_g = -1i32;
    for (_, px) in &got {
        assert_eq!(px.len(), (w * h * 4) as usize);
        assert!(px.chunks(4).all(|p| p == &px[..4]));
        assert!(
            px[1] as i32 > last_g,
            "green must rise with the frame index"
        );
        last_g = px[1] as i32;
    }
    assert!(ring.next_ready(&gpu, true).is_none());
}

#[test]
fn gpu_implements_the_core_context() {
    fn takes<G: srr_core::GpuContext<Target = Target>>(_: &G) {}
    let Some(gpu) = require_adapter() else { return };
    takes::<Gpu>(&gpu);
}

fn rgba8_texture(gpu: &Gpu, w: u32, h: u32, format: wgpu::TextureFormat) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test out"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn rgba_of(
    gpu: &Gpu,
    t: &Target,
    dither: bool,
    f: impl FnOnce(&mut wgpu::CommandEncoder, &Target),
) -> Vec<u8> {
    let fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
    let out = rgba8_texture(gpu, t.width(), t.height(), fmt);
    let view = out.create_view(&Default::default());
    let tonemap = Tonemap::new(gpu, fmt);
    let mut ring = Readback::new(gpu, t.width(), t.height());
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    f(&mut enc, t);
    tonemap.run(gpu, &mut enc, t, &view, dither);
    ring.submit(gpu, enc, &out, 0);
    ring.next_ready(gpu, true).expect("frame").1
}
