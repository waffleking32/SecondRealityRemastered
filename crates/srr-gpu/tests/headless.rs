//! Headless GPU tests: clears go through the float target, tonemap and readback.

use srr_gpu::f16::f32_to_f16;
use srr_gpu::{
    Dither, Gpu, Readback, Target, Tonemap, read_f16, render_to_rgba, require_adapter, srgb,
};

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
    let px = rgba_of(&gpu, &t, Dither::Off, |enc, t| {
        clear(enc, t, [0.0, 1.0, 0.0, 1.0])
    });
    assert!(px.chunks(4).all(|p| p == [0, 255, 0, 255]));
}

/// The display code (0-255, fractional) of the target's first texel, from the half float the
/// target really holds (a clear value is not always rounded to the nearest one).
fn stored_code(gpu: &Gpu, t: &Target) -> f64 {
    let (_, _, texels) = read_f16(gpu, &t.texture, 0);
    f64::from(srgb::encode(texels[0])) * 255.0
}

/// A linear grey whose stored display code lies well between two 8-bit codes (`code` + ~0.3).
fn grey_between_codes(code: f64) -> f64 {
    f64::from(srgb::decode(((code + 0.3) / 255.0) as f32))
}

/// Draws a horizontal ramp, linear in display code: `from` at the left edge, `from + span` at
/// the right, the same on every row.
fn ramp(gpu: &Gpu, enc: &mut wgpu::CommandEncoder, t: &Target, from: f32, span: f32) {
    let source = srgb::with_wgsl(&format!(
        "@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {{
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}}
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {{
    let code = {from:?} + {span:?} * pos.x / {width:?};
    return vec4<f32>(srgb_decode(vec3<f32>(code / 255.0)), 1.0);
}}",
        width = t.width() as f32,
    ));
    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("test ramp"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
    let pipeline = gpu
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("test ramp"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: srr_gpu::COLOR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("test ramp"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &t.view,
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
    pass.set_pipeline(&pipeline);
    pass.draw(0..3, 0..1);
}

/// The longest horizontal run of one red value in any row.
fn longest_run(px: &[u8], w: usize) -> usize {
    let mut longest = 0;
    for row in px.chunks(w * 4) {
        let mut run = 0;
        let mut last = None;
        for p in row.chunks(4) {
            run = if last == Some(p[0]) { run + 1 } else { 1 };
            last = Some(p[0]);
            longest = longest.max(run);
        }
    }
    longest
}

const PHASES: [Dither; 3] = [
    Dither::On { phase: 0 },
    Dither::On { phase: 1 },
    Dither::On { phase: 37 },
];

#[test]
fn dither_moves_values_by_at_most_two_steps_and_keeps_greys_neutral() {
    let Some(gpu) = require_adapter() else { return };
    let t = Target::new(&gpu, 256, 64, 1);
    let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| ramp(&gpu, enc, t, 0.0, 255.0);
    let plain = rgba_of(&gpu, &t, Dither::Off, draw);
    for dither in PHASES {
        let dith = rgba_of(&gpu, &t, dither, draw);
        let mut moved = 0;
        for (a, b) in plain.chunks(4).zip(dith.chunks(4)) {
            for c in 0..3 {
                assert!((a[c] as i32 - b[c] as i32).abs() <= 2, "{a:?} -> {b:?}");
            }
            assert_eq!(a[3], b[3], "alpha is not dithered");
            assert!(b[0] == b[1] && b[1] == b[2], "grey went {b:?}");
            moved += usize::from(a != b);
        }
        assert!(
            moved > plain.len() / 4 / 10,
            "dither had no effect: {moved}"
        );
    }
}

#[test]
fn the_mean_of_a_dithered_flat_field_is_its_true_value() {
    let Some(gpu) = require_adapter() else { return };
    let t = Target::new(&gpu, 256, 256, 1);
    // 253 is within two steps of white, where the noise is still at its full size.
    for code in [3.0, 60.0, 100.0, 124.0, 200.0, 253.0] {
        let linear = grey_between_codes(code);
        let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| {
            clear(enc, t, [linear, linear, linear, 1.0])
        };
        let plain = rgba_of(&gpu, &t, Dither::Off, draw);
        let truth = stored_code(&gpu, &t);
        let frac = truth - truth.floor();
        assert!(
            (0.15..=0.45).contains(&frac),
            "{truth} is not between codes"
        );
        assert!(plain.chunks(4).all(|p| f64::from(p[0]) == truth.round()));
        for dither in PHASES {
            // Both kinds of destination: the shader's encode and the hardware's.
            for fmt in [
                wgpu::TextureFormat::Rgba8Unorm,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ] {
                let px = rgba_as(&gpu, &t, fmt, dither, draw);
                let mean = px.chunks(4).map(|p| f64::from(p[0])).sum::<f64>() / (256.0 * 256.0);
                println!(
                    "flat field: true {truth:.4}, plain {}, {dither:?} into {fmt:?} mean {mean:.4}",
                    plain[0]
                );
                // An sRGB destination re-encodes in hardware, and adapters differ there by a
                // fraction of a step (WARP, Metal and lavapipe all miss 0.1): it is held only
                // to the half step that plain rounding already allows.
                let limit = if fmt.is_srgb() { 0.5 } else { 0.1 };
                assert!(
                    (mean - truth).abs() <= limit,
                    "{dither:?} into {fmt:?}: mean {mean} for {truth}"
                );
            }
        }
    }
}

#[test]
fn dither_leaves_pure_black_and_pure_white_alone() {
    let Some(gpu) = require_adapter() else { return };
    let t = Target::new(&gpu, 256, 256, 1);
    // 4.0 is clamped to white before the noise.
    for (level, code) in [(0.0, 0u8), (1.0, 255), (4.0, 255)] {
        let draw =
            |enc: &mut wgpu::CommandEncoder, t: &Target| clear(enc, t, [level, level, level, 1.0]);
        for phase in [0, 1, 2, 17, 37, 63] {
            let dither = Dither::On { phase };
            for fmt in [
                wgpu::TextureFormat::Rgba8Unorm,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ] {
                let px = rgba_as(&gpu, &t, fmt, dither, draw);
                let off = px
                    .chunks(4)
                    .filter(|p| p[..3] != [code, code, code])
                    .count();
                assert_eq!(
                    off, 0,
                    "{level} with {dither:?} into {fmt:?}: {off} of 65536 pixels are not {code}"
                );
            }
        }
    }
}

#[test]
fn a_dithered_slow_ramp_has_no_flat_runs() {
    let Some(gpu) = require_adapter() else { return };
    // Four display codes over 1024 px: the grey plasma's kind of gradient.
    let (w, h) = (1024, 64);
    let t = Target::new(&gpu, w, h, 1);
    for from in [40.0, 100.0] {
        let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| ramp(&gpu, enc, t, from, 4.0);
        let plain = longest_run(&rgba_of(&gpu, &t, Dither::Off, draw), w as usize);
        assert!((200..=300).contains(&plain), "plain bands are {plain} px");
        for dither in PHASES {
            let run = longest_run(&rgba_of(&gpu, &t, dither, draw), w as usize);
            println!("ramp from {from}: plain run {plain} px, {dither:?} run {run} px");
            assert!(run <= 40, "{dither:?}: a run of {run} px");
        }
    }
}

#[test]
fn a_phase_is_deterministic_and_phases_differ() {
    let Some(gpu) = require_adapter() else { return };
    let t = Target::new(&gpu, 128, 128, 1);
    let linear = grey_between_codes(100.0);
    let draw =
        |enc: &mut wgpu::CommandEncoder, t: &Target| clear(enc, t, [linear, linear, linear, 1.0]);
    let of = |phase| rgba_of(&gpu, &t, Dither::On { phase }, draw);
    let zero = of(0);
    assert_eq!(zero, of(0), "the static phase must repeat exactly");
    assert_eq!(of(5), of(5));
    let differing =
        |a: &[u8], b: &[u8]| a.chunks(4).zip(b.chunks(4)).filter(|(a, b)| a != b).count();
    for phase in [1, 2, 63] {
        let n = differing(&zero, &of(phase));
        assert!(
            n > 128 * 128 / 10,
            "phase {phase} differs in only {n} pixels"
        );
    }
    // The phase wraps at 64 frames.
    assert_eq!(zero, of(64));
}

#[test]
fn off_is_the_plain_tonemap() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (256, 8);
    let golden_path = render_to_rgba(&gpu, w, h, |enc, t| ramp(&gpu, enc, t, 0.0, 255.0));
    // Exact rounding of the true code, away from ties.
    for (x, p) in golden_path.chunks(4).take(w as usize).enumerate() {
        let code = 255.0 * (x as f64 + 0.5) / f64::from(w);
        if (code - code.floor() - 0.5).abs() > 0.1 {
            assert_eq!(f64::from(p[0]), code.round(), "x {x}");
        }
    }
    let t = Target::new(&gpu, w, h, 1);
    let off = rgba_of(&gpu, &t, Dither::Off, |enc, t| {
        ramp(&gpu, enc, t, 0.0, 255.0)
    });
    assert_eq!(off, golden_path);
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
        tonemap.run(&gpu, &mut enc, &target, &out_view, Dither::Off);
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

/// Recycled buffers (dirty, of any length) come back holding exactly the new frame, at a width
/// whose rows need padding (2160 wide, as a 9:16 export: 8640 bytes, padded to 8704) and one
/// whose rows need none (64 wide: 256 bytes, copied in one piece).
#[test]
fn recycled_buffers_hold_exactly_the_new_frame() {
    let Some(gpu) = require_adapter() else { return };
    for (w, h) in [(2160, 3), (64, 3)] {
        let target = Target::new(&gpu, w, h, 1);
        let tonemap = Tonemap::new(&gpu, wgpu::TextureFormat::Rgba8Unorm);
        let out = rgba8_texture(&gpu, w, h, wgpu::TextureFormat::Rgba8Unorm);
        let out_view = out.create_view(&Default::default());
        let mut ring = Readback::new(&gpu, w, h);
        let mut last_red = -1i32;
        for frame in 0..6u64 {
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            let v = frame as f64 / 5.0;
            clear(&mut enc, &target, [v, 1.0 - v, 0.5, 1.0]);
            tonemap.run(&gpu, &mut enc, &target, &out_view, Dither::Off);
            match frame {
                // Junk of the wrong length and content, as a writer could hand back.
                1 => ring.recycle(vec![7; 13]),
                2 => ring.recycle(vec![9; (w * h * 4 + 100) as usize]),
                _ => {}
            }
            ring.submit(&gpu, enc, &out, frame);
            let (i, px) = ring.next_ready(&gpu, true).expect("a frame");
            assert_eq!(i, frame);
            assert_eq!(px.len(), (w * h * 4) as usize, "{w} wide, frame {frame}");
            assert!(
                px.chunks(4).all(|p| p == &px[..4]),
                "{w} wide, frame {frame}"
            );
            assert!(i32::from(px[0]) > last_red, "red rises with the frame");
            last_red = i32::from(px[0]);
            ring.recycle(px);
        }
    }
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

/// Tonemapped into `Rgba8Unorm`, where the shader encodes: what the player and the exporter do.
fn rgba_of(
    gpu: &Gpu,
    t: &Target,
    dither: Dither,
    f: impl FnOnce(&mut wgpu::CommandEncoder, &Target),
) -> Vec<u8> {
    rgba_as(gpu, t, wgpu::TextureFormat::Rgba8Unorm, dither, f)
}

/// Tonemapped into a texture of `fmt` (an sRGB one encodes in hardware) and read back.
fn rgba_as(
    gpu: &Gpu,
    t: &Target,
    fmt: wgpu::TextureFormat,
    dither: Dither,
    f: impl FnOnce(&mut wgpu::CommandEncoder, &Target),
) -> Vec<u8> {
    rgba_through(gpu, t, fmt, &Tonemap::new(gpu, fmt), dither, f)
}

/// [`rgba_as`] through a given tonemap (built for `fmt`).
fn rgba_through(
    gpu: &Gpu,
    t: &Target,
    fmt: wgpu::TextureFormat,
    tonemap: &Tonemap,
    dither: Dither,
    f: impl FnOnce(&mut wgpu::CommandEncoder, &Target),
) -> Vec<u8> {
    let out = rgba8_texture(gpu, t.width(), t.height(), fmt);
    let view = out.create_view(&Default::default());
    let mut ring = Readback::new(gpu, t.width(), t.height());
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    f(&mut enc, t);
    tonemap.run(gpu, &mut enc, t, &view, dither);
    ring.submit(gpu, enc, &out, 0);
    ring.next_ready(gpu, true).expect("frame").1
}

fn f16_texture(gpu: &Gpu, format: wgpu::TextureFormat, w: u32, h: u32, mips: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("read_f16 test"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn write_level0(gpu: &Gpu, t: &wgpu::Texture, w: u32, h: u32, channels: u32, texels: &[u16]) {
    gpu.queue.write_texture(
        t.as_image_copy(),
        &bytes_of(texels),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w * channels * 2),
            rows_per_image: Some(h),
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
}

fn bytes_of(v: &[u16]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

#[test]
fn read_f16_returns_a_levels_values() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (5u32, 3u32);
    let t = f16_texture(&gpu, wgpu::TextureFormat::Rgba16Float, w, h, 2);
    let mut want = Vec::new();
    for y in 0..h {
        for x in 0..w {
            want.extend([x as f32, y as f32, 0.25, 1.0]);
        }
    }
    let bits: Vec<u16> = want.iter().map(|&v| f32_to_f16(v)).collect();
    write_level0(&gpu, &t, w, h, 4, &bits);
    let (rw, rh, got) = read_f16(&gpu, &t, 0);
    assert_eq!((rw, rh), (5, 3));
    assert_eq!(got.len(), 60);
    for (g, e) in got.iter().zip(&want) {
        assert!((g - e).abs() <= 1.0 / 1024.0, "{g} vs {e}");
    }
    let (mw, mh, mip) = read_f16(&gpu, &t, 1);
    assert_eq!((mw, mh), (2, 1));
    assert_eq!(mip.len(), 2 * 4);

    let r = f16_texture(&gpu, wgpu::TextureFormat::R16Float, 3, 1, 1);
    write_level0(
        &gpu,
        &r,
        3,
        1,
        1,
        &[f32_to_f16(0.5), f32_to_f16(1.0), f32_to_f16(2.0)],
    );
    let (rw, rh, got) = read_f16(&gpu, &r, 0);
    assert_eq!((rw, rh), (3, 1));
    assert_eq!(got, vec![0.5, 1.0, 2.0]);
}

/// Tonemapped into `Rgb10a2Unorm` (the player's 10-bit swapchain format) and unpacked: r, g, b
/// in 0–1023 and the two alpha bits, per pixel.
fn ten_bit_of(
    gpu: &Gpu,
    t: &Target,
    dither: Dither,
    f: impl FnOnce(&mut wgpu::CommandEncoder, &Target),
) -> Vec<[u16; 4]> {
    let fmt = wgpu::TextureFormat::Rgb10a2Unorm;
    ten_bit_through(gpu, t, &Tonemap::new(gpu, fmt), dither, f)
}

/// [`ten_bit_of`] through a given tonemap (built for `Rgb10a2Unorm`).
fn ten_bit_through(
    gpu: &Gpu,
    t: &Target,
    tonemap: &Tonemap,
    dither: Dither,
    f: impl FnOnce(&mut wgpu::CommandEncoder, &Target),
) -> Vec<[u16; 4]> {
    rgba_through(
        gpu,
        t,
        wgpu::TextureFormat::Rgb10a2Unorm,
        tonemap,
        dither,
        f,
    )
    .chunks(4)
    .map(|p| {
        let v = u32::from_le_bytes([p[0], p[1], p[2], p[3]]);
        [
            (v & 0x3FF) as u16,
            (v >> 10 & 0x3FF) as u16,
            (v >> 20 & 0x3FF) as u16,
            (v >> 30) as u16,
        ]
    })
    .collect()
}

fn distinct<T: Ord + Copy>(values: impl Iterator<Item = T>) -> usize {
    values.collect::<std::collections::BTreeSet<T>>().len()
}

#[test]
fn a_ten_bit_destination_holds_four_times_the_levels() {
    let Some(gpu) = require_adapter() else { return };
    // Four 8-bit codes over 1024 px, as `a_dithered_slow_ramp_has_no_flat_runs`.
    let (w, h) = (1024u32, 16u32);
    let t = Target::new(&gpu, w, h, 1);
    for from in [40.0f32, 100.0] {
        let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| ramp(&gpu, enc, t, from, 4.0);
        let eight = rgba_of(&gpu, &t, Dither::Off, draw);
        let ten = ten_bit_of(&gpu, &t, Dither::Off, draw);
        assert_eq!(ten.len(), (w * h) as usize);
        let levels8 = distinct(eight.chunks(4).map(|p| p[0]));
        let levels10 = distinct(ten.iter().map(|p| p[0]));
        println!("ramp from {from}: {levels8} levels in 8 bits, {levels10} in 10");
        assert!((4..=5).contains(&levels8), "{levels8} 8-bit levels");
        assert!((16..=17).contains(&levels10), "{levels10} 10-bit levels");
        // The plain path writes the true code to within a step, and never steps back. Not to
        // within half a step: the conversion to 10 bits is the adapter's, and lavapipe's is up to
        // 0.88 of a step low here (Dozen's 0.58), where the 8-bit one rounds exactly.
        let mut last = 0;
        for (x, p) in ten.iter().take(w as usize).enumerate() {
            let code8 = f64::from(from) + 4.0 * (x as f64 + 0.5) / f64::from(w);
            let code = code8 / 255.0 * 1023.0;
            assert!(
                (f64::from(p[0]) - code).abs() < 1.0,
                "x {x}: {} for {code}",
                p[0]
            );
            assert!(p[0] >= last, "x {x} steps back");
            last = p[0];
            assert!(p[0] == p[1] && p[1] == p[2], "grey went {p:?}");
            assert_eq!(p[3], 3, "alpha is opaque");
        }
    }
}

#[test]
fn dither_into_ten_bits_moves_values_by_at_most_two_ten_bit_steps() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (1024u32, 64u32);
    let t = Target::new(&gpu, w, h, 1);
    // The whole range, and the grey plasma's kind of slow ramp.
    for (from, span) in [(0.0f32, 255.0f32), (100.0, 4.0)] {
        let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| ramp(&gpu, enc, t, from, span);
        let plain = ten_bit_of(&gpu, &t, Dither::Off, draw);
        for dither in PHASES {
            let dith = ten_bit_of(&gpu, &t, dither, draw);
            let mut moved = 0;
            let mut worst = 0;
            for (a, b) in plain.iter().zip(&dith) {
                for c in 0..3 {
                    worst = worst.max((i32::from(a[c]) - i32::from(b[c])).abs());
                }
                assert_eq!(a[3], b[3], "alpha is not dithered");
                assert!(b[0] == b[1] && b[1] == b[2], "grey went {b:?}");
                moved += usize::from(a != b);
            }
            println!(
                "10-bit ramp {from}+{span}: {dither:?} moves {moved} of {} pixels, at most {worst}/1023",
                plain.len()
            );
            assert!(worst <= 2, "{dither:?}: a pixel moved {worst}/1023");
            assert!(moved > plain.len() / 10, "dither had no effect: {moved}");
        }
    }
}

#[test]
fn ten_bit_dither_keeps_the_mean_and_leaves_black_and_white_alone() {
    let Some(gpu) = require_adapter() else { return };
    let t = Target::new(&gpu, 256, 256, 1);
    for (level, code) in [(0.0, 0u16), (1.0, 1023), (4.0, 1023)] {
        let draw =
            |enc: &mut wgpu::CommandEncoder, t: &Target| clear(enc, t, [level, level, level, 1.0]);
        for dither in PHASES {
            let px = ten_bit_of(&gpu, &t, dither, draw);
            assert!(
                px.iter().all(|p| p[..3] == [code; 3]),
                "{level} with {dither:?} is not {code} everywhere"
            );
        }
    }
    // A flat grey between two 10-bit codes: the mean of the dithered field is near the true
    // value.
    for code8 in [40.0, 100.0, 200.0] {
        let linear = grey_between_codes(code8);
        let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| {
            clear(enc, t, [linear, linear, linear, 1.0])
        };
        let plain = ten_bit_of(&gpu, &t, Dither::Off, draw);
        let truth = stored_code(&gpu, &t) / 255.0 * 1023.0;
        assert!(plain.iter().all(|p| p == &plain[0]));
        assert!((f64::from(plain[0][0]) - truth).abs() < 1.0);
        for dither in PHASES {
            let px = ten_bit_of(&gpu, &t, dither, draw);
            let mean = px.iter().map(|p| f64::from(p[0])).sum::<f64>() / (256.0 * 256.0);
            println!("10-bit flat field: true {truth:.4}, {dither:?} mean {mean:.4}");
            // The adapter's own conversion to 10 bits is not exact (see
            // `a_ten_bit_destination_holds_four_times_the_levels`): Dozen's mean is within 0.05
            // of a step, lavapipe's 0.34 off. Plain rounding alone allows half a step.
            assert!(
                (mean - truth).abs() <= 0.5,
                "{dither:?}: mean {mean} for {truth}"
            );
        }
    }
}

/// What an 8-bit desktop or panel link may make of a 10-bit code: the nearest 8-bit code, or the
/// top eight bits. The two agree below 10-bit code 510 (1023/255 is so nearly 4), which is where
/// these tests look.
type Reduce = fn(u16) -> u8;
const REDUCTIONS: [(&str, Reduce); 2] = [
    ("rounded", |v| ((u32::from(v) * 255 + 511) / 1023) as u8),
    ("truncated", |v| (v >> 2) as u8),
];

/// The 10-bit buffer's red channel after a reduction to 8 bits, as RGBA bytes for
/// [`longest_run`].
fn reduced(px: &[[u16; 4]], reduce: Reduce) -> Vec<u8> {
    px.iter().flat_map(|p| [reduce(p[0]), 0, 0, 255]).collect()
}

/// The 10-bit tonemap whose noise is one 8-bit step: the player's, where the display is not
/// known to show 10 bits.
fn ten_bit_with_an_eight_bit_step(gpu: &Gpu) -> Tonemap {
    Tonemap::with_dither_step(gpu, wgpu::TextureFormat::Rgb10a2Unorm, 1.0 / 255.0)
}

#[test]
fn eight_bit_noise_in_a_ten_bit_buffer_survives_a_reduction_to_eight_bits() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (1024u32, 64u32);
    let t = Target::new(&gpu, w, h, 1);
    let fine = Tonemap::new(&gpu, wgpu::TextureFormat::Rgb10a2Unorm);
    let coarse = ten_bit_with_an_eight_bit_step(&gpu);
    for from in [40.0f32, 100.0] {
        let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| ramp(&gpu, enc, t, from, 4.0);
        for dither in PHASES {
            let fine_px = ten_bit_through(&gpu, &t, &fine, dither, draw);
            let coarse_px = ten_bit_through(&gpu, &t, &coarse, dither, draw);
            for (name, reduce) in REDUCTIONS {
                let bands = longest_run(&reduced(&fine_px, reduce), w as usize);
                let run = longest_run(&reduced(&coarse_px, reduce), w as usize);
                println!(
                    "ramp from {from}, {dither:?}, {name} to 8 bits: runs of {bands} px with \
                     1/1023 noise, {run} px with 1/255"
                );
                // Noise of a quarter of an 8-bit step leaves the bands a downstream reduction
                // makes; noise of a whole step does not.
                assert!(bands >= 100, "{name}: 1/1023 noise left runs of {bands} px");
                assert!(run <= 40, "{name}, {dither:?}: a run of {run} px");
            }
        }
    }
}

#[test]
fn eight_bit_noise_in_a_ten_bit_buffer_keeps_the_mean_through_a_reduction() {
    let Some(gpu) = require_adapter() else { return };
    let t = Target::new(&gpu, 256, 256, 1);
    let fine = Tonemap::new(&gpu, wgpu::TextureFormat::Rgb10a2Unorm);
    let coarse = ten_bit_with_an_eight_bit_step(&gpu);
    // Flat fields across one 8-bit band: the error of the reduced mean must not swing with the
    // place in the band (a swing is a band on a ramp).
    let mut swing = [[(f64::MAX, f64::MIN); 2]; 2];
    for k in 0..8 {
        let code = 100.0 + (f64::from(k) + 0.5) / 8.0;
        let linear = f64::from(srgb::decode((code / 255.0) as f32));
        let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| {
            clear(enc, t, [linear, linear, linear, 1.0])
        };
        let dither = Dither::On { phase: 37 };
        let fields = [
            ten_bit_through(&gpu, &t, &fine, dither, draw),
            ten_bit_through(&gpu, &t, &coarse, dither, draw),
        ];
        let truth = stored_code(&gpu, &t);
        for (tm, px) in fields.iter().enumerate() {
            for (r, (name, reduce)) in REDUCTIONS.into_iter().enumerate() {
                let mean =
                    px.iter().map(|p| f64::from(reduce(p[0]))).sum::<f64>() / (256.0 * 256.0);
                let err = mean - truth;
                let (lo, hi) = &mut swing[tm][r];
                *lo = lo.min(err);
                *hi = hi.max(err);
                if tm == 1 && name == "rounded" {
                    // The adapter's conversion to 10 bits is up to a third of a 10-bit step
                    // off (lavapipe), a twelfth of an 8-bit one.
                    assert!(err.abs() <= 0.2, "true {truth}: mean {mean}");
                }
            }
        }
    }
    for (r, (name, _)) in REDUCTIONS.into_iter().enumerate() {
        let of = |tm: usize| swing[tm][r].1 - swing[tm][r].0;
        println!(
            "{name} to 8 bits: the mean error swings {:.3} of an 8-bit code across a band with \
             1/1023 noise ({:+.3} to {:+.3}), {:.3} with 1/255 ({:+.3} to {:+.3})",
            of(0),
            swing[0][r].0,
            swing[0][r].1,
            of(1),
            swing[1][r].0,
            swing[1][r].1
        );
        assert!(of(0) >= 0.3, "{name}: 1/1023 noise swings only {}", of(0));
        assert!(of(1) <= 0.15, "{name}: 1/255 noise swings {}", of(1));
    }
}

#[test]
fn eight_bit_noise_in_a_ten_bit_buffer_leaves_black_and_white_alone() {
    let Some(gpu) = require_adapter() else { return };
    let t = Target::new(&gpu, 256, 256, 1);
    let coarse = ten_bit_with_an_eight_bit_step(&gpu);
    // The end amplitude is a quarter of a step of the buffer, not of the noise: a quarter of an
    // 8-bit step is a whole 10-bit one.
    for (level, code) in [(0.0, 0u16), (1.0, 1023), (4.0, 1023)] {
        let draw =
            |enc: &mut wgpu::CommandEncoder, t: &Target| clear(enc, t, [level, level, level, 1.0]);
        for phase in [0, 1, 2, 17, 37, 63] {
            let dither = Dither::On { phase };
            let px = ten_bit_through(&gpu, &t, &coarse, dither, draw);
            let off = px.iter().filter(|p| p[..3] != [code; 3]).count();
            assert_eq!(
                off, 0,
                "{level} with {dither:?}: {off} pixels are not {code}"
            );
        }
    }
    // Elsewhere the noise is one 8-bit step: at most five 10-bit codes with the rounding, and
    // one more for the adapter's conversion.
    let (w, h) = (1024u32, 64u32);
    let t = Target::new(&gpu, w, h, 1);
    let draw = |enc: &mut wgpu::CommandEncoder, t: &Target| ramp(&gpu, enc, t, 0.0, 255.0);
    let plain = ten_bit_of(&gpu, &t, Dither::Off, draw);
    for dither in PHASES {
        let dith = ten_bit_through(&gpu, &t, &coarse, dither, draw);
        let mut worst = 0;
        for (a, b) in plain.iter().zip(&dith) {
            worst = worst.max((i32::from(a[0]) - i32::from(b[0])).abs());
            assert!(b[0] == b[1] && b[1] == b[2], "grey went {b:?}");
            assert_eq!(a[3], b[3], "alpha is not dithered");
        }
        println!("8-bit noise in 10 bits, {dither:?}: at most {worst}/1023 from plain");
        assert!((3..=6).contains(&worst), "{dither:?}: {worst}/1023");
    }
}

/// Draws a pattern that changes along both axes and differs in every channel, so a picture
/// moved by a pixel either way, or flipped, cannot match.
fn pattern(gpu: &Gpu, enc: &mut wgpu::CommandEncoder, t: &Target) {
    let source = "@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}
@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = floor(pos.xy);
    let r = fract(p.x * 0.137 + p.y * 0.071);
    let g = fract(p.y * 0.193 + 0.25);
    let b = fract(p.x * 0.051 + p.y * p.x * 0.0031);
    return vec4<f32>(r, g, b, 1.0);
}";
    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("test pattern"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
    let pipeline = gpu
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("test pattern"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: srr_gpu::COLOR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("test pattern"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &t.view,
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
    pass.set_pipeline(&pipeline);
    pass.draw(0..3, 0..1);
}

/// `run_at` into a destination of `dst` with the picture at `origin`, read back.
fn placed_through(
    gpu: &Gpu,
    t: &Target,
    fmt: wgpu::TextureFormat,
    tonemap: &mut Tonemap,
    dst: (u32, u32),
    origin: (u32, u32),
    dither: Dither,
) -> Vec<u8> {
    let out = rgba8_texture(gpu, dst.0, dst.1, fmt);
    let view = out.create_view(&Default::default());
    let mut ring = Readback::new(gpu, dst.0, dst.1);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    pattern(gpu, &mut enc, t);
    tonemap.run_at(gpu, &mut enc, t, &view, dst, origin, dither);
    ring.submit(gpu, enc, &out, 0);
    ring.next_ready(gpu, true).expect("frame").1
}

/// The live player's letterbox (`--fullscreen --aspect`): the picture lands one to one in its
/// rectangle, dithered exactly as a plain run at its own size, and everything else is black.
#[test]
fn run_at_places_the_picture_unscaled_and_leaves_the_rest_black() {
    let Some(gpu) = require_adapter() else { return };
    // (destination, picture size, origin): pillarbox, letterbox, a one-pixel bar left at origin
    // (0, 0), a picture filling the destination, both bars at once.
    let cases = [
        ((64, 36), (20, 36), (22, 0)),
        ((64, 36), (64, 27), (0, 4)),
        ((65, 37), (64, 37), (0, 0)),
        ((40, 30), (40, 30), (0, 0)),
        ((50, 50), (21, 33), (14, 8)),
    ];
    let formats = [
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureFormat::Rgb10a2Unorm,
    ];
    for fmt in formats {
        let mut placed = Tonemap::with_dither_step(&gpu, fmt, 1.0 / 255.0);
        let plain = Tonemap::with_dither_step(&gpu, fmt, 1.0 / 255.0);
        for (dst, (w, h), origin) in cases {
            let t = Target::new(&gpu, w, h, 1);
            for dither in [
                Dither::Off,
                Dither::On { phase: 0 },
                Dither::On { phase: 37 },
            ] {
                let want = rgba_through(&gpu, &t, fmt, &plain, dither, |enc, t| {
                    pattern(&gpu, enc, t)
                });
                let got = placed_through(&gpu, &t, fmt, &mut placed, dst, origin, dither);
                let what = format!("{fmt:?} {dither:?}: {w}x{h} at {origin:?} in {dst:?}");
                assert_eq!(got.len(), (dst.0 * dst.1 * 4) as usize, "{what}");
                let mut inside = 0;
                for y in 0..dst.1 {
                    for x in 0..dst.0 {
                        let i = ((y * dst.0 + x) * 4) as usize;
                        let px = &got[i..i + 4];
                        let (px_x, px_y) = (x.wrapping_sub(origin.0), y.wrapping_sub(origin.1));
                        if px_x < w && px_y < h {
                            let j = ((px_y * w + px_x) * 4) as usize;
                            assert_eq!(px, &want[j..j + 4], "{what}: pixel ({x}, {y})");
                            inside += 1;
                        } else {
                            // Exactly black (opaque): the clear, whatever the format packs.
                            let black = match fmt {
                                wgpu::TextureFormat::Rgb10a2Unorm => [0, 0, 0, 0xc0],
                                _ => [0, 0, 0, 255],
                            };
                            assert_eq!(px, &black, "{what}: bar pixel ({x}, {y})");
                        }
                    }
                }
                assert_eq!(inside, w * h, "{what}");
                // The pattern is not flat, so equality above means the placement is exact.
                assert!(want.chunks(4).any(|p| p != &want[..4]), "{what}");
            }
        }
    }
}

#[test]
#[should_panic(expected = "does not fit")]
fn run_at_refuses_a_rectangle_outside_the_destination() {
    let Some(gpu) = require_adapter() else {
        panic!("does not fit (skipped: no adapter)")
    };
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let mut tonemap = Tonemap::new(&gpu, fmt);
    let t = Target::new(&gpu, 20, 20, 1);
    placed_through(&gpu, &t, fmt, &mut tonemap, (32, 32), (13, 0), Dither::Off);
}
