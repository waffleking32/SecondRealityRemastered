//! The landscape module on the GPU (spec §5): `landscape_smooth` mirrors past
//! the panorama's ends, and `landscape_classic_index`/`landscape_palette` are
//! the panorama's, through a test-only full-screen pipeline over
//! `LandscapeGpu`'s bind group.

use landscape::gpu::LANDSCAPE_GROUP;
use landscape::panorama::{BAND_ROWS, WIDTH, to_8bit};
use landscape::{LandscapeGpu, Panorama, canvas, stars};
use srr_gpu::{COLOR_FORMAT, Gpu, read_f16, render_to_rgba, require_adapter, srgb};
use srr_picture::Enhanced;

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

struct Probe {
    // X = a.x + p.x · a.y, Y = a.z + p.y · a.w, p the output pixel's centre.
    a: vec4<f32>,
    // lod, centre, mode, the level modes 1 and 2 sample at.
    b: vec4<f32>,
};
@group(0) @binding(0) var<uniform> probe: Probe;

// Mode 0: `landscape_smooth`; mode 3 without its stars (`landscape_smooth_canvas`). Mode 1: the filtered canvas (`picture_sample`) at the same
// band or sky position, at level b.w. Mode 2: the filtered canvas at the ground position
// `landscape_smooth` computes, at the ground's level for a view level b.w.
@fragment
fn fs_probe(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let X = probe.a.x + p.x * probe.a.y;
    let Y = probe.a.z + p.y * probe.a.w;
    let size = vec2<f32>(f32(LANDSCAPE_WIDTH), LANDSCAPE_CANVAS_ROWS);
    let mode = i32(probe.b.z);
    var c = vec3<f32>(0.0);
    if (mode == 0) {
        c = landscape_smooth(X, Y, probe.b.x, probe.b.y);
    } else if (mode == 3) {
        c = landscape_smooth_canvas(X, Y, probe.b.x, probe.b.y);
    } else if (mode == 1) {
        let uv = vec2<f32>(X, Y + LANDSCAPE_EXTEND) / size;
        c = picture_sample(landscape_canvas, landscape_canvas_sampler, uv, probe.b.w).rgb;
    } else {
        let edge = f32(LANDSCAPE_ROWS);
        let s = Y - edge;
        let rho = 1.0 / (1.0 + s / LANDSCAPE_GROUND_DEPTH);
        let g = LANDSCAPE_GROUND_DEPTH * log(1.0 + s / LANDSCAPE_GROUND_DEPTH);
        let xs = probe.b.y + (X - probe.b.y) * rho;
        let magnified = -log2(rho);
        let l = max(probe.b.w - magnified, LANDSCAPE_GROUND_BLUR * magnified);
        let uv = vec2<f32>(xs, edge + g + LANDSCAPE_EXTEND) / size;
        c = picture_sample(landscape_canvas, landscape_canvas_sampler, uv, l).rgb;
    }
    return vec4<f32>(c, 1.0);
}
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

/// One probe render's map and mode (`Probe` in the shader).
#[derive(Clone, Copy)]
struct View {
    /// X = x0 + p.x · dx, Y = y0 + p.y · dy.
    x0: f32,
    dx: f32,
    y0: f32,
    dy: f32,
    lod: f32,
    centre: f32,
    mode: u32,
    level: f32,
}

impl View {
    /// The panorama position of output pixel (i, j)'s centre, as the shader
    /// computes it but in `f64`.
    fn at(&self, i: u32, j: u32) -> (f64, f64) {
        (
            f64::from(self.x0) + (f64::from(i) + 0.5) * f64::from(self.dx),
            f64::from(self.y0) + (f64::from(j) + 0.5) * f64::from(self.dy),
        )
    }
}

/// `fs_probe` into a `w` × `h` `Rgba16Float` target, read back as linear rgb.
fn probe(gpu: &Gpu, land: &LandscapeGpu, w: u32, h: u32, v: &View) -> Vec<[f32; 3]> {
    let device = &gpu.device;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("landscape probe"),
        source: wgpu::ShaderSource::Wgsl(landscape::shader(PROBE).into()),
    });
    let group0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("landscape probe uniforms"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("landscape probe"),
        bind_group_layouts: &[Some(&group0), Some(land.layout())],
        immediate_size: 0,
    });
    let format = wgpu::TextureFormat::Rgba16Float;
    let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
            entry_point: Some("fs_probe"),
            compilation_options: Default::default(),
            targets: &[Some(format.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let values: [f32; 8] = [
        v.x0,
        v.dx,
        v.y0,
        v.dy,
        v.lod,
        v.centre,
        v.mode as f32,
        v.level,
    ];
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("landscape probe"),
        size: 32,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bytes: Vec<u8> = values.iter().flat_map(|f| f.to_le_bytes()).collect();
    gpu.queue.write_buffer(&buffer, 0, &bytes);
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("landscape probe"),
        layout: &group0,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    let target = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("landscape probe"),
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
    });
    let view = target.create_view(&Default::default());
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("landscape probe"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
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
        pass.set_bind_group(0, &bind, &[]);
        pass.set_bind_group(LANDSCAPE_GROUP, land.bind_group(), &[]);
        pass.draw(0..3, 0..1);
    }
    gpu.queue.submit([enc.finish()]);
    let (_, _, texels) = read_f16(gpu, &target, 0);
    texels.chunks(4).map(|t| [t[0], t[1], t[2]]).collect()
}

/// A linear value as the display's 8-bit level, unrounded.
fn level8(v: f32) -> f32 {
    255.0 * srgb::encode(v.clamp(0.0, 1.0))
}

fn levels8(c: [f32; 3]) -> [f32; 3] {
    c.map(level8)
}

/// The largest channel difference of two colours.
fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)
}

/// Ruling A4 on the 1× canvas (sharp-pixels spec §4.9): 640 × 950, the star
/// indices one to one, the decoded band at rows 400–549, and below it the
/// band's rows mirrored at the gains, continuing the band's last row without
/// a seam; `srr-picture`'s mip pass builds the full chain.
#[test]
fn the_canvas_is_sky_band_and_ground() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let c = canvas::build(&panorama);
    let land = LandscapeGpu::new(&gpu, &panorama, &c);
    let tex = land.canvas_texture();
    assert_eq!(tex.mip_level_count(), 10);
    let (w, h, texels) = read_f16(&gpu, tex, 0);
    assert_eq!((w, h), (640, 950));
    let at = |x: u32, y: u32| -> [f32; 4] {
        let i = ((y * w + x) * 4) as usize;
        [texels[i], texels[i + 1], texels[i + 2], texels[i + 3]]
    };
    let close = |a: [f32; 4], b: [f32; 4], tol: f32, what: &str| {
        for k in 0..4 {
            assert!((a[k] - b[k]).abs() <= tol, "{what}: {a:?} against {b:?}");
        }
    };
    let palette = |index: u8| -> [f32; 4] {
        let [r, g, b] =
            panorama.palette[usize::from(index)].map(|v| srgb::decode(f32::from(v) / 63.0));
        [r, g, b, 1.0]
    };

    // The sky: texel (50, 5) is star cell (50, 5) without its star.
    close(
        at(50, 5),
        palette(c.smooth.field()[5 * WIDTH + 50]),
        2e-3,
        "sky (50, 5)",
    );

    // The band: panorama pixel (320, 100)'s palette colour (the band without
    // its stars), and the band texture's texel, unchanged.
    close(
        at(320, 500),
        palette(c.smooth.band()[100 * WIDTH + 320]),
        1.0 / 1024.0,
        "band (320, 500)",
    );
    let (bw, bh, band) = read_f16(&gpu, land.band_texture(), 0);
    assert_eq!((bw, bh), (640, 150));
    let i = ((100 * bw + 320) * 4) as usize;
    close(
        at(320, 500),
        [band[i], band[i + 1], band[i + 2], band[i + 3]],
        0.0,
        "band (320, 500) against the band texture",
    );

    // The seam: ground row 0 is the band's last row at gain 1.
    let gain = c.gains[0];
    for k in 0..3 {
        assert!((gain[k] - 1.0).abs() <= 1e-6, "{gain:?}");
    }
    for x in [0, 320, 639] {
        close(at(x, 550), at(x, 549), 2e-3, "seam");
    }
}

/// A 1280 × 300 PNG: the panorama's colours doubled, every second texel
/// darkened, so the 2× level holds detail the 1× picture does not.
fn art_png(panorama: &Panorama) -> Vec<u8> {
    let (w, h) = (2 * WIDTH, 2 * BAND_ROWS);
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let c = panorama.palette[usize::from(panorama.at(x / 2, y / 2))].map(to_8bit);
            let c = if (x + y) % 2 == 1 {
                c.map(|v| (u16::from(v) * 3 / 4) as u8)
            } else {
                c
            };
            data.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w as u32, h as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(&data).unwrap();
    out
}

/// The art path keeps its behaviour (sharp-pixels spec §4.9, §5): a 2× band
/// makes the 2× canvas, composed as before, and `landscape_smooth` draws it
/// through `picture_sample` alone, one level up from the view's 1× level
/// (`landscape_smooth_canvas`: the stars are drawn on it on their own).
#[test]
fn the_art_canvas_is_two_times_and_filtered() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let c = canvas::build(&panorama);
    let band = Enhanced::from_art(
        &gpu,
        &art_png(&panorama),
        (WIDTH as u32, BAND_ROWS as u32),
        false,
    )
    .unwrap();
    assert_eq!(band.scale(), 2);
    let land = LandscapeGpu::with_band(&gpu, &panorama, &c, band);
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
    let e = panorama.palette[usize::from(c.smooth.field()[5 * WIDTH + 50])];
    let [r, g, b] = e.map(|v| srgb::decode(f32::from(v) / 63.0));
    close(at(100, 10), [r, g, b, 1.0], "sky (100, 10)");
    // The band: the art's texel, unchanged, darkened texels included.
    let (bw, bh, band) = read_f16(&gpu, land.band_texture(), 0);
    assert_eq!((bw, bh), (1280, 300));
    for x in [640u32, 641] {
        let i = ((200 * bw + x) * 4) as usize;
        close(
            at(x, 1000),
            [band[i], band[i + 1], band[i + 2], band[i + 3]],
            "band",
        );
    }
    assert!(at(640, 1000) != at(641, 1000), "the art's 2× detail");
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

    // Filtered, at the 2× canvas's level: the view's 1× level plus one.
    let (pw, ph) = (96, 48);
    for lod in [-2.0f32, 0.0, 1.3] {
        for y0 in [20.0, -150.0] {
            let v = View {
                x0: 300.0,
                dx: 0.37,
                y0,
                dy: 0.41,
                lod,
                centre: 320.0,
                mode: 3,
                level: 0.0,
            };
            let got = probe(&gpu, &land, pw, ph, &v);
            let want = probe(
                &gpu,
                &land,
                pw,
                ph,
                &View {
                    mode: 1,
                    level: (lod + 1.0).max(0.0),
                    ..v
                },
            );
            for (i, (a, b)) in got.iter().zip(&want).enumerate() {
                assert!(
                    apart(levels8(*a), levels8(*b)) <= 1.0,
                    "lod {lod}, y0 {y0}, pixel {i}: {a:?} against {b:?}"
                );
            }
            // The art's checker shows in the band (the sky above has no stars
            // left in the canvas: flat).
            if y0 > 0.0 {
                assert!(got.iter().any(|p| *p != got[0]), "lod {lod}: a flat probe");
            }
        }
    }
}

/// The user reversed sharp pixels for the landscape (review round 3,
/// 2026-11-18: "Landscape background is too blocky."): at every
/// magnification the sky and the band are the filtered canvas,
/// `picture_sample`'s de-ringed Catmull-Rom at the view's level (clamped at
/// 0), never blocks (`landscape_smooth_canvas`, the canvas under the stars).
/// Magnified 12 times (a 4K frame), 4 times, 1:1 and minified.
#[test]
fn the_smooth_landscape_is_the_filtered_canvas() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let c = canvas::build(&panorama);
    let land = LandscapeGpu::new(&gpu, &panorama, &c);
    // The band's window starts on the skyline at the panorama's left end (rock
    // at rows 63-67 in columns 0-13); at lod 1.3, 40 rows are 82 band rows, so
    // the probe stays above the ground.
    let (pw, ph) = (160, 40);
    for lod in [-(12.0f32.log2()), -2.0, 0.0, 1.3] {
        let step = lod.exp2();
        for (y0, what) in [(62.0f32, "band"), (-150.0, "sky")] {
            let v = View {
                x0: 2.0,
                dx: step,
                y0,
                dy: step / 1.2,
                lod,
                centre: 460.0,
                mode: 3,
                level: 0.0,
            };
            let got = probe(&gpu, &land, pw, ph, &v);
            let want = probe(
                &gpu,
                &land,
                pw,
                ph,
                &View {
                    mode: 1,
                    level: lod.max(0.0),
                    ..v
                },
            );
            for (i, (a, b)) in got.iter().zip(&want).enumerate() {
                assert!(
                    apart(levels8(*a), levels8(*b)) <= 1.0,
                    "{what}, lod {lod}, pixel {i}: {a:?} against {b:?}"
                );
            }
            if what == "band" {
                assert!(got.iter().any(|p| *p != got[0]), "{what}, lod {lod}: flat");
            }
        }
    }
}

/// Ruling AK-M2: the band runs on into the ground with no line, and deep
/// ground is the filtered picture alone, at the ground's level.
#[test]
fn the_ground_runs_on_from_the_band() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let c = canvas::build(&panorama);
    let land = LandscapeGpu::new(&gpu, &panorama, &c);
    let centre = 320.0f32;

    // 1. No line: just above and just below the band's edge, near the centre
    // column (where the two footprints agree).
    let v = View {
        x0: centre - 30.0,
        dx: 60.0 / 64.0,
        y0: 149.98,
        dy: 0.02,
        lod: -2.0,
        centre,
        mode: 0,
        level: 0.0,
    };
    let got = probe(&gpu, &land, 64, 2, &v);
    assert!((v.at(0, 0).1 - 149.99).abs() < 1e-4 && (v.at(0, 1).1 - 150.01).abs() < 1e-4);
    for i in 0..64 {
        let (a, b) = (levels8(got[i]), levels8(got[64 + i]));
        assert!(apart(a, b) <= 3.0, "column {i}: {a:?} above, {b:?} below");
    }
    assert!(got[..64].iter().any(|p| *p != got[0]), "a flat edge");

    // 2. Deep ground is the filtered picture alone, at the ground's level.
    for lod in [-2.0f32, 0.0] {
        let v = View {
            x0: centre - 160.0,
            dx: 1.25,
            y0: 450.0,
            dy: 0.0,
            lod,
            centre,
            mode: 0,
            level: 0.0,
        };
        let got = probe(&gpu, &land, 256, 1, &v);
        let want = probe(
            &gpu,
            &land,
            256,
            1,
            &View {
                mode: 2,
                level: lod.max(0.0),
                ..v
            },
        );
        for (i, (a, b)) in got.iter().zip(&want).enumerate() {
            assert!(
                apart(levels8(*a), levels8(*b)) <= 1.0,
                "deep ground, lod {lod}, pixel {i}: {a:?} against {b:?}"
            );
        }
        assert!(got.iter().any(|p| *p != got[0]), "flat deep ground");
    }
}

/// A lone white star of the band, single texel, no glint, with no other star
/// within 4 texels: its record.
fn lone_star(c: &canvas::Canvas) -> &stars::Star {
    let all = &c.smooth.stars;
    all.iter()
        .find(|s| {
            s.y >= canvas::EXTEND as f32 + 5.0
                && s.texels.len() == 1
                && s.peak == 3
                && !s.glint()
                && all
                    .iter()
                    .all(|o| o.id == s.id || (o.x - s.x).abs() > 4.0 || (o.y - s.y).abs() > 4.0)
        })
        .expect("a lone white star")
}

/// A 33 × 33 probe at 12 output pixels a column (3840 × 2160), output pixel
/// (16, 16)'s centre on `star`'s centre, panned by `shift` output pixels.
fn star_view(star: &stars::Star, shift: f32, mode: u32) -> View {
    let dx = 1.0 / 12.0;
    let dy = dx / 1.2;
    View {
        x0: star.x - 16.5 * dx + shift * dx,
        dx,
        y0: star.y - canvas::EXTEND as f32 - 16.5 * dy,
        dy,
        lod: -(12.0f32.log2()),
        centre: star.x,
        mode,
        level: 0.0,
    }
}

/// The landscape clock at which `star`'s twinkle is at its dimmest (sin = 1),
/// and its half period, in ticks.
fn dimmest(star: &stars::Star) -> (f64, f64) {
    let (rate, phase, _) = star.twinkle();
    let (rate, phase) = (f64::from(rate), f64::from(phase));
    (
        (0.25 - phase).rem_euclid(1.0) / rate + 2000.0 / rate,
        0.5 / rate,
    )
}

/// Review round 3 (B): a star is a small sharp point where the picture's
/// star was, on dark sky. At 4K its peak is its colour at its twinkle's
/// brightness, half its light is within a pixel of its centre, and from 6
/// output pixels out the frame is the sky without stars (the filtered canvas
/// there), so no block and no ghost of the picture's star is left.
#[test]
fn a_star_is_a_sharp_point_on_dark_sky() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let c = canvas::build(&panorama);
    let land = LandscapeGpu::new(&gpu, &panorama, &c);
    let star = lone_star(&c);
    let (t, _) = dimmest(star);
    land.set_clock(&gpu, t);
    let got = probe(&gpu, &land, 33, 33, &star_view(star, 0.0, 0));
    let sky = probe(&gpu, &land, 33, 33, &star_view(star, 0.0, 1));
    let (_, _, depth) = star.twinkle();
    let lum = |p: [f32; 3]| p[1];
    let peak = lum(got[16 * 33 + 16]);
    eprintln!(
        "star {} at ({}, {}): peak {peak}, depth {depth}",
        star.id, star.x, star.y
    );
    let bright = 1.0 - depth;
    assert!(
        peak > 0.85 * bright && peak <= 1.0 * bright + 0.01,
        "peak {peak}, the twinkle's brightness {bright}"
    );
    let (mut near, mut total) = (0.0f32, 0.0f32);
    for j in 0..33i32 {
        for i in 0..33i32 {
            let p = got[(j * 33 + i) as usize];
            let q = sky[(j * 33 + i) as usize];
            let r = (((i - 16) * (i - 16) + (j - 16) * (j - 16)) as f32).sqrt();
            let light = lum(p) - lum(q);
            total += light;
            if r <= 1.5 {
                near += light;
            }
            // The canvas has no star here: dark sky.
            assert!(lum(q) < 0.002, "the canvas at ({i}, {j}) is {q:?}: a ghost");
            if r >= 6.0 {
                assert!(
                    apart(p, q) < 1e-3,
                    "({i}, {j}), {r} px out: {p:?} against the sky {q:?}"
                );
            }
        }
    }
    assert!(near >= 0.5 * total, "{near} of {total} within 1.5 px");
}

/// The twinkle (review round 3, B): half a period apart on the landscape
/// clock a star is at its dimmest and its brightest, by its depth, at the
/// same position; the same clock gives the same frame.
#[test]
fn a_star_twinkles_in_place() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let c = canvas::build(&panorama);
    let land = LandscapeGpu::new(&gpu, &panorama, &c);
    let star = lone_star(&c);
    let (t, half) = dimmest(star);
    let (_, _, depth) = star.twinkle();
    let at = |clock: f64| {
        land.set_clock(&gpu, clock);
        probe(&gpu, &land, 33, 33, &star_view(star, 0.0, 0))
    };
    let (dim, bright) = (at(t), at(t + half));
    assert!(at(t) == dim, "the same clock, another frame");
    let sky = probe(&gpu, &land, 33, 33, &star_view(star, 0.0, 1));
    let light = |f: &[[f32; 3]]| -> f32 { f.iter().zip(&sky).map(|(p, q)| p[1] - q[1]).sum() };
    let ratio = light(&dim) / light(&bright);
    eprintln!("dim/bright {ratio}, want {}", 1.0 - depth);
    assert!(
        (ratio - (1.0 - depth)).abs() < 0.01,
        "ratio {ratio}, depth {depth}"
    );
    // The same shape: the dim frame is the bright one scaled.
    for (i, ((a, b), q)) in dim.iter().zip(&bright).zip(&sky).enumerate() {
        let want = q[1] + (b[1] - q[1]) * (1.0 - depth);
        assert!(
            (a[1] - want).abs() < 2e-3,
            "pixel {i}: {} against {want}",
            a[1]
        );
    }
}

/// No shimmer under a pan: the star panned by an eighth of an output pixel
/// a step keeps its light within 1%, at 4K and at 1:1 (320 × 180).
#[test]
fn the_stars_do_not_shimmer_under_a_pan() {
    let Some(gpu) = require_adapter() else { return };
    let panorama = Panorama::decode().unwrap();
    let c = canvas::build(&panorama);
    let land = LandscapeGpu::new(&gpu, &panorama, &c);
    let star = lone_star(&c);
    land.set_clock(&gpu, 100.0);
    for scale in [1.0f32, 12.0] {
        let view = |shift: f32, mode: u32| {
            let v = star_view(star, 0.0, mode);
            let dx = 1.0 / scale;
            View {
                x0: star.x - 16.5 * dx + shift * dx,
                dx,
                y0: star.y - canvas::EXTEND as f32 - 16.5 * dx / 1.2,
                dy: dx / 1.2,
                lod: -scale.log2(),
                ..v
            }
        };
        let sky = probe(&gpu, &land, 33, 33, &view(0.0, 1));
        let light = |f: &[[f32; 3]]| -> f32 { f.iter().zip(&sky).map(|(p, q)| p[1] - q[1]).sum() };
        let first = light(&probe(&gpu, &land, 33, 33, &view(0.0, 0)));
        assert!(first > 0.5, "scale {scale}: light {first}");
        for k in 1..=8 {
            let l = light(&probe(&gpu, &land, 33, 33, &view(k as f32 / 8.0, 0)));
            assert!(
                (l - first).abs() <= 0.01 * first,
                "scale {scale}, step {k}: the light is {l}, was {first}"
            );
        }
    }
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
