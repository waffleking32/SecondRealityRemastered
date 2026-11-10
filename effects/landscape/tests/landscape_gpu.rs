//! The landscape module on the GPU (spec §5): `landscape_smooth` mirrors past
//! the panorama's ends, and `landscape_classic_index`/`landscape_palette` are
//! the panorama's, through a test-only full-screen pipeline over
//! `LandscapeGpu`'s bind group.

use landscape::gpu::LANDSCAPE_GROUP;
use landscape::panorama::{BAND_ROWS, WIDTH, to_8bit};
use landscape::{LandscapeGpu, Panorama, canvas};
use srr_gpu::{COLOR_FORMAT, Gpu, read_f16, render_to_rgba, require_adapter, srgb};

/// The probe's columns: 32 points across column 0, 32 across column 640 and
/// 32 across the middle, as panorama positions X.
const PROBE_W: u32 = 96;
/// Row pairs (X, 1280 − X): the band at lod 0, the sky, the ground, the band
/// at lod 2.3.
const PROBE_H: u32 = 8;

const PROBE: &str = r"
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn probe_x(i: i32) -> f32 {
    if (i < 32) {
        return -15.0 + f32(i) * 1.13;
    }
    if (i < 64) {
        return 620.0 + f32(i - 32) * 1.07;
    }
    return 100.0 + f32(i - 64) * 13.7;
}

@fragment
fn fs_smooth(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let i = i32(p.x);
    let j = i32(p.y);
    var x = probe_x(i);
    // The view's centre column mirrors with the point.
    var centre = 480.0;
    if ((j & 1) == 1) {
        x = 1280.0 - x;
        centre = 1280.0 - centre;
    }
    let pair = j / 2;
    var y = 100.3;
    var lod = 0.0;
    if (pair == 1) {
        y = -150.7;
    } else if (pair == 2) {
        y = 300.2;
    } else if (pair == 3) {
        lod = 2.3;
    }
    return vec4<f32>(landscape_smooth(x, y, lod, centre), 1.0);
}

// Classic: the palette colour of panorama (col, row) for the 640 × 152 probe, rows
// -1 and 150 off the band.
@fragment
fn fs_classic(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let v = landscape_classic_index(i32(p.x), i32(p.y) - 1);
    return vec4<f32>(srgb_decode(vec3<f32>(landscape_palette(v)) / 63.0), 1.0);
}

// Classic at view positions on cell ties: pixel (x, j) is u = ⌊x/2⌋ − 4, less 1/1024 on
// odd x, and v = 1.2·(j − 1) (row j − 1, -1 and 150 off the band), panned 615 columns,
// so the right end clamps.
@fragment
fn fs_classic_at(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let x = i32(p.x);
    let u = f32(x / 2 - 4) - f32(x & 1) / 1024.0;
    let v = 1.2 * f32(i32(p.y) - 1);
    let index = landscape_classic_at(u, v, TIE_PAN);
    return vec4<f32>(srgb_decode(vec3<f32>(landscape_palette(index)) / 63.0), 1.0);
}

const TIE_PAN: i32 = 615;
";

fn pipeline(gpu: &Gpu, land: &LandscapeGpu, entry: &str) -> wgpu::RenderPipeline {
    let device = &gpu.device;
    let source = landscape::shader(PROBE);
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("landscape probe"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let empty = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("landscape probe group 0"),
        entries: &[],
    });
    assert_eq!(LANDSCAPE_GROUP, 1);
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("landscape probe"),
        bind_group_layouts: &[Some(&empty), Some(land.layout())],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("landscape probe"),
        layout: Some(&layout),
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
    })
}

fn run(gpu: &Gpu, land: &LandscapeGpu, entry: &str, w: u32, h: u32) -> Vec<u8> {
    let pipe = pipeline(gpu, land, entry);
    let empty = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("landscape probe group 0"),
        layout: &pipe.get_bind_group_layout(0),
        entries: &[],
    });
    render_to_rgba(gpu, w, h, |enc, target| {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("landscape probe"),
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
        pass.set_bind_group(0, &empty, &[]);
        pass.set_bind_group(LANDSCAPE_GROUP, land.bind_group(), &[]);
        pass.draw(0..3, 0..1);
    })
}

fn row(rgba: &[u8], w: u32, j: u32) -> &[u8] {
    &rgba[(j * w * 4) as usize..((j + 1) * w * 4) as usize]
}

/// Spec §4.2: past columns 0 and 639 the canvas mirrors, so the canvas at X
/// equals the canvas at 1280 − X (X is a position: column c spans [c, c + 1)),
/// in the band, the sky and the ground, and at a coarser level of detail.
#[test]
fn the_smooth_canvas_mirrors_past_the_ends() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let land = LandscapeGpu::new(&gpu, &panorama, &canvas::build(&panorama));
    let rgba = run(&gpu, &land, "fs_smooth", PROBE_W, PROBE_H);
    for pair in 0..PROBE_H / 2 {
        let (a, b) = (
            row(&rgba, PROBE_W, 2 * pair),
            row(&rgba, PROBE_W, 2 * pair + 1),
        );
        for (i, (p, q)) in a.chunks(4).zip(b.chunks(4)).enumerate() {
            assert!(
                p.iter().zip(q).all(|(x, y)| x.abs_diff(*y) <= 1),
                "pair {pair}, point {i}: {p:?} against {q:?}"
            );
        }
        // The probe sees something: the band, the ground and the sky's blue.
        assert!(
            a.chunks(4).any(|p| p[..3] != [0; 3]),
            "pair {pair} is black"
        );
    }
}

/// Ruling A4: the 2× canvas is the 1× star indices doubled, the enhanced band
/// at rows 800–1099, and below it the band's rows mirrored at the 1× gains,
/// continuing the band's last row without a seam; the enhancer's mip pass
/// builds the full chain.
#[test]
fn the_canvas_is_sky_band_and_ground() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let c = canvas::build(&panorama);
    let land = LandscapeGpu::new(&gpu, &panorama, &c);
    let tex = land.canvas_texture();
    assert_eq!(tex.mip_level_count(), 11);
    let (w, h, texels) = read_f16(&gpu, tex, 0);
    assert_eq!((w, h), (1280, 1900));
    let at = |x: u32, y: u32| -> [f32; 4] {
        let i = ((y * w + x) * 4) as usize;
        [texels[i], texels[i + 1], texels[i + 2], texels[i + 3]]
    };
    let close = |a: [f32; 4], b: [f32; 4], what: &str| {
        for k in 0..4 {
            assert!((a[k] - b[k]).abs() <= 2e-3, "{what}: {a:?} against {b:?}");
        }
    };

    // The sky: texel (100, 10) is star cell (50, 5).
    let e = panorama.palette[usize::from(c.sky[5 * WIDTH + 50])];
    let [r, g, b] = e.map(|v| srgb::decode(f32::from(v) / 63.0));
    close(at(100, 10), [r, g, b, 1.0], "sky (100, 10)");

    // The band: the enhanced band's texel, unchanged.
    let (bw, bh, band) = read_f16(&gpu, land.band_texture(), 0);
    assert_eq!((bw, bh), (1280, 300));
    let i = ((200 * bw + 640) * 4) as usize;
    close(
        at(640, 1000),
        [band[i], band[i + 1], band[i + 2], band[i + 3]],
        "band (640, 1000)",
    );

    // The seam: ground row 0 continues the band's last row at gain 1.
    let gain = c.gains[0];
    let last = at(640, 1099);
    close(
        at(640, 1100),
        [
            last[0] * gain[0],
            last[1] * gain[1],
            last[2] * gain[2],
            last[3],
        ],
        "seam (640, 1100)",
    );
}

/// Classic at a view position breaks cell ties the same way on every GPU
/// (`LANDSCAPE_TIE_BIAS`): a position on a column or row boundary, or just
/// short of it, is the cell after the boundary, panned and clamped, and black
/// off the band. ALKU and U2A's hand-over depends on it.
#[test]
fn classic_at_breaks_ties_upward() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let land = LandscapeGpu::new(&gpu, &panorama, &canvas::build(&panorama));
    let (w, h) = (80u32, BAND_ROWS as u32 + 2);
    let rgba = run(&gpu, &land, "fs_classic_at", w, h);
    for j in 0..h as usize {
        for x in 0..w as usize {
            let col = (x as i32 / 2 - 4 + 615).clamp(0, WIDTH as i32 - 1) as usize;
            let want = if j == 0 || j == h as usize - 1 {
                [0; 3]
            } else {
                panorama.palette[usize::from(panorama.at(col, j - 1))]
            };
            let got = &rgba[(j * w as usize + x) * 4..][..3];
            for c in 0..3 {
                assert!(
                    got[c].abs_diff(to_8bit(want[c])) <= 1,
                    "({x}, {j}): {got:?} against {want:?}"
                );
            }
        }
    }
}

/// Classic's lookup is the panorama through its palette, black off the band.
#[test]
fn the_classic_index_is_the_panorama() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let land = LandscapeGpu::new(&gpu, &panorama, &canvas::build(&panorama));
    let (w, h) = (WIDTH as u32, BAND_ROWS as u32 + 2);
    let rgba = run(&gpu, &land, "fs_classic", w, h);
    let display = |v: u8| (srgb::encode(srgb::decode(f32::from(v) / 63.0)) * 255.0).round() as u8;
    for j in 0..h as usize {
        for x in 0..w as usize {
            let want = if j == 0 || j == h as usize - 1 {
                [0; 3]
            } else {
                panorama.palette[usize::from(panorama.at(x, j - 1))]
            };
            let got = &rgba[(j * w as usize + x) * 4..][..3];
            for c in 0..3 {
                assert!(
                    got[c].abs_diff(display(want[c])) <= 1
                        && got[c].abs_diff(to_8bit(want[c])) <= 1,
                    "({x}, {j}): {got:?} against {want:?}"
                );
            }
        }
    }
}
