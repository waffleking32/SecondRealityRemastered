//! Smooth's strip filter (`strip_filter.wgsl`, ruling R5-R1) on synthetic views: a probe draws a
//! 400 × 34 test strip through it with the pass's four rotated-grid samples and their fit, as
//! `trace` does, and through round 3's filter for comparison.
//!
//! The test strip: rows 0–16 alternate black and white columns, row 17 is white (a stripe one
//! texel across the short axis), rows 18–33 are black; every texel is inked.

use rayscrl::pass::STRIP_FILTER_WGSL;
use srr_gpu::{COLOR_FORMAT, Gpu, Target, read_f16, require_adapter, srgb};
use srr_picture::{Input, MaskRule, Palette, PictureDecoder, PictureTexture};

const W: u32 = 400;
const H: u32 = 34;
const STRIPE: u32 = 17;

const PROBE: &str = r"
struct P {
    // Linear view: st = a.xy * p.x + a.zw * p.y + b.xy (p the sample's position, output pixels).
    a: vec4<f32>,
    // xy: offset; z: the filter (0 this round's, 1 round 3's); w: the view (0 linear, 1 sweep).
    b: vec4<f32>,
    // The sweep: pixel column x is a linear view at scale c.x * exp(c.y * x) texels a pixel along
    // u about (b.x, b.y) at its centre; v = b.y + c.z * (p.y - centre.y) + c.w * scale * (p.x -
    // centre.x).
    c: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: P;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn view(centre: vec2<f32>, o: vec2<f32>) -> vec2<f32> {
    let p = centre + o;
    if (u.b.w < 0.5) {
        return u.a.xy * p.x + u.a.zw * p.y + u.b.xy;
    }
    let sc = u.c.x * exp(u.c.y * floor(centre.x));
    // A negative c.z scales v with the column too: -c.z * scale texels a pixel down.
    let dv = select(u.c.z, -u.c.z * sc, u.c.z < 0.0);
    return vec2<f32>(u.b.x + sc * o.x, u.b.y + dv * o.y + u.c.w * sc * o.x);
}

fn round3(uv: vec2<f32>, fw: vec2<f32>) -> vec4<f32> {
    let lod = picture_pixels_lod(tex, fw, 0.0, STRIP_SIZE);
    let c = picture_pixels(tex, samp, uv / STRIP_SIZE, fw * SAMPLE_FOOTPRINT, lod, STRIP_SIZE);
    let k = fw * SAMPLE_FOOTPRINT;
    let rect = picture_cover(uv.x, max(k.x, PICTURE_MIN_FOOTPRINT), 0.0, STRIP_SIZE.x)
        * picture_cover(uv.y, max(k.y, PICTURE_MIN_FOOTPRINT), 0.0, STRIP_SIZE.y);
    return c * rect;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    var sum = vec4<f32>(0.0);
    for (var s = 0u; s < 4u; s++) {
        let own = view(pos.xy, rgss(s));
        var lo = own;
        var hi = own;
        var sp = strip_spread(s);
        for (var q = 0u; q < 4u; q++) {
            if (q == s) {
                continue;
            }
            let other = view(pos.xy, rgss(q));
            lo = min(lo, other);
            hi = max(hi, other);
            sp = strip_spread_add(sp, other - own, q);
        }
        let fw = (hi - lo) / 0.75;
        if (u.b.z < 0.5) {
            sum += strip_filter(tex, samp, own, fw, sp);
        } else {
            sum += round3(own, fw);
        }
    }
    return sum / 4.0;
}
";

/// The probe's filters (`u.b.z`).
const NOW: f32 = 0.0;
const ROUND3: f32 = 1.0;

#[derive(Clone, Copy)]
enum ViewKind {
    /// st = a.xy * p.x + a.zw * p.y + b.
    Linear { a: [f32; 4], b: [f32; 2] },
    /// Column x at `scale0 * exp(growth * x)` texels a pixel along u, centred at `at`; v per pixel
    /// `dv_dy` down (if negative, `-dv_dy * scale`) and `shear * scale` across.
    Sweep {
        at: [f32; 2],
        scale0: f32,
        growth: f32,
        dv_dy: f32,
        shear: f32,
    },
}

struct Probe {
    pipe: wgpu::RenderPipeline,
    strip: PictureTexture,
}

impl Probe {
    fn new(gpu: &Gpu) -> Probe {
        let device = &gpu.device;
        let source = srgb::with_wgsl(&srr_picture::with_wgsl(&format!(
            "{STRIP_FILTER_WGSL}\n{PROBE}"
        )));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("strip filter probe"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("strip filter probe"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(COLOR_FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Probe {
            pipe,
            strip: test_strip(gpu),
        }
    }

    /// The probe through `view` with `filter` into a `w` x `h` float target: linear premultiplied
    /// rgba, row-major.
    fn render(&self, gpu: &Gpu, view: ViewKind, filter: f32, w: u32, h: u32) -> Vec<[f32; 4]> {
        let device = &gpu.device;
        let uniform: [f32; 12] = match view {
            ViewKind::Linear { a, b } => [
                a[0], a[1], a[2], a[3], b[0], b[1], filter, 0.0, 0.0, 0.0, 0.0, 0.0,
            ],
            ViewKind::Sweep {
                at,
                scale0,
                growth,
                dv_dy,
                shear,
            } => [
                0.0, 0.0, 0.0, 0.0, at[0], at[1], filter, 1.0, scale0, growth, dv_dy, shear,
            ],
        };
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("strip filter probe"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&buffer, 0, bytemuck::cast_slice(&uniform));
        // As the pass's strip sampler.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("strip filter probe"),
            layout: &self.pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(self.strip.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let target = Target::new(gpu, w, h, 1);
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("strip filter probe"),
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
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, &group, &[]);
            pass.draw(0..3, 0..1);
        }
        gpu.queue.submit([enc.finish()]);
        let (ow, oh, out) = read_f16(gpu, &target.texture, 0);
        assert_eq!((ow, oh), (w, h));
        out.as_chunks::<4>().0.to_vec()
    }
}

/// The test strip's index: 1 black, 2 white.
fn index(x: u32, y: u32) -> u8 {
    match y {
        STRIPE => 2,
        y if y < STRIPE => 1 + (x % 2) as u8,
        _ => 1,
    }
}

/// The test strip decoded as the pass decodes MIEKKA.SCI (index 0 cut out; none is used here).
fn test_strip(gpu: &Gpu) -> PictureTexture {
    let data: Vec<u8> = (0..H)
        .flat_map(|y| (0..W).map(move |x| index(x, y)))
        .collect();
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("test strip"),
        size: wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        tex.as_image_copy(),
        &data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(W),
            rows_per_image: Some(H),
        },
        wgpu::Extent3d {
            width: W,
            height: H,
            depth_or_array_layers: 1,
        },
    );
    let view = tex.create_view(&Default::default());
    let mut pal = [[0u8; 3]; 256];
    pal[2] = [63, 63, 63];
    let strip = PictureTexture::new(gpu, (W, H));
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    PictureDecoder::new(gpu).run(
        gpu,
        &mut enc,
        &Input {
            index: &view,
            size: (W, H),
            mask: MaskRule::IndexIsNot(0),
            cutout: true,
        },
        &Palette::from_6bit(&pal),
        &strip,
    );
    gpu.queue.submit([enc.finish()]);
    strip
}

/// The squeezed view: `squeeze` texels a pixel along u, a quarter texel a pixel along v (v is
/// magnified 4x), `shear` texels of v a pixel along x; row 17's centre at output row 32.
fn squeezed(squeeze: f32, shear: f32) -> ViewKind {
    ViewKind::Linear {
        a: [squeeze, shear, 0.0, 0.25],
        b: [20.3, 17.5 - 0.25 * 32.0 - shear * 16.0],
    }
}

/// Ruling R5-R1: where the strip is squeezed along u only (5 texels a pixel) and magnified along
/// v, the one-texel stripe across v keeps its full contrast: the rows inside it are white, as in
/// the near view. Round 3 handed the whole pixel to the mips at the larger axis's level and lost
/// it.
#[test]
fn a_squeezed_stripe_keeps_its_contrast() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let view = squeezed(5.0, 0.0);
    let now = probe.render(&gpu, view, NOW, 32, 64);
    let old = probe.render(&gpu, view, ROUND3, 32, 64);
    // Output rows 31 and 32 sit inside row 17 (v 17.375 and 17.625); row 40 is in the black.
    let row = |out: &[[f32; 4]], y: usize| {
        (0..32)
            .map(|x| out[y * 32 + x][0])
            .fold(f32::INFINITY, f32::min)
    };
    let (now_in, old_in) = (
        row(&now, 31).min(row(&now, 32)),
        row(&old, 31).max(row(&old, 32)),
    );
    let now_out = (0..32).map(|x| now[40 * 32 + x][0]).fold(0.0f32, f32::max);
    eprintln!("squeezed stripe: now {now_in:.4} inside, {now_out:.4} outside; round 3 {old_in:.4}");
    assert!(now_in >= 1.0 - 1.0 / 255.0, "the stripe's inside: {now_in}");
    assert!(now_out <= 1.0 / 255.0, "the black beside it: {now_out}");
    assert!(
        old_in < 0.5,
        "round 3 lost the contrast (it would not fail): {old_in}"
    );
    // Coverage stays whole inside the strip.
    assert!(now.iter().all(|p| (p[3] - 1.0).abs() < 1.0 / 255.0));
}

/// The exact box filter of the linear view `a`, `b` over output pixel (x, y): the mean of the test
/// strip's nearest-neighbour value (white 1, black 0, nothing outside) over 32 x 32 points of the
/// pixel's square. What "as sharp as the geometry allows" means.
fn exact(a: [f32; 4], b: [f32; 2], x: u32, y: u32) -> f32 {
    let n = 32;
    let mut sum = 0.0;
    for j in 0..n {
        for i in 0..n {
            let px = x as f32 + (i as f32 + 0.5) / n as f32;
            let py = y as f32 + (j as f32 + 0.5) / n as f32;
            let (u, v) = (a[0] * px + a[2] * py + b[0], a[1] * px + a[3] * py + b[1]);
            if (0.0..W as f32).contains(&u) && (0.0..H as f32).contains(&v) {
                sum += f32::from(index(u as u32, v as u32) == 2);
            }
        }
    }
    sum / (n * n) as f32
}

/// The same with the squeeze off the texture's axes: v also moves 1.2 texels a pixel along x, so
/// both per-axis footprints exceed a texel while the minor one is a quarter, and the major
/// direction is 13.5 degrees off u. The stripe is then 0.82 output pixels across, so even the
/// exact box filter of each pixel cannot keep it white; in each column where it crosses the view,
/// the taps along the major direction keep most of the exact filter's peak, round 3's mips well
/// under it.
#[test]
fn an_oblique_squeeze_keeps_more_contrast() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let (w, h) = (32u32, 160u32);
    let (a, b) = ([5.0, 1.2, 0.0, 0.25], [20.3, -2.0]);
    let view = ViewKind::Linear { a, b };
    let now = probe.render(&gpu, view, NOW, w, h);
    let old = probe.render(&gpu, view, ROUND3, w, h);
    let (mut sums, mut cols) = ([0.0f32; 3], 0);
    for x in 0..w {
        let peak = |f: &dyn Fn(u32) -> f32| (0..h).map(f).fold(0.0f32, f32::max);
        let want = peak(&|y| exact(a, b, x, y));
        if want < 0.5 {
            continue;
        }
        cols += 1;
        sums[0] += want;
        sums[1] += peak(&|y| now[(y * w + x) as usize][0]);
        sums[2] += peak(&|y| old[(y * w + x) as usize][0]);
    }
    let [want, now, old] = sums.map(|v| v / cols as f32);
    eprintln!(
        "oblique stripe peak over {cols} columns: exact {want:.4}, now {now:.4}, round 3 {old:.4}"
    );
    assert!(cols >= 10, "{cols} columns");
    assert!(now >= 0.85 * want, "now {now}, exact {want}");
    assert!(old <= 0.6 * want, "round 3 {old} (it would not fail)");
}

/// Where the strip is sharp already (at most a texel a pixel on each axis, at any rotation) the
/// filter is round 3's within 1/255.
#[test]
fn the_near_strip_is_unchanged() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let views = [
        ViewKind::Linear {
            a: [0.2, 0.0, 0.0, 0.15],
            b: [100.3, 3.1],
        },
        ViewKind::Linear {
            a: [0.6, 0.3, -0.25, 0.5],
            b: [150.7, 2.2],
        },
        ViewKind::Linear {
            a: [0.9, 0.1, 0.05, 0.95],
            b: [10.0, 0.4],
        },
    ];
    for (i, view) in views.into_iter().enumerate() {
        let now = probe.render(&gpu, view, NOW, 32, 32);
        let old = probe.render(&gpu, view, ROUND3, 32, 32);
        let worst = now
            .iter()
            .zip(&old)
            .flat_map(|(a, b)| (0..4).map(move |c| (a[c] - b[c]).abs()))
            .fold(0.0f32, f32::max);
        eprintln!("near view {i}: worst {worst:.6}");
        assert!(worst <= 1.0 / 255.0, "view {i}: {worst}");
    }
}

/// No pop as the squeeze grows: columns 0..256 sweep from 0.6 to 40 texels a pixel along u (1.7 %
/// a column), across the hand-overs (1 to 2 texels, the taps' reach at 12, the mips beyond); in
/// the stripe and in the alternating columns, with a shear, and with v growing as a tenth of u (the
/// minor axis's hand-over to the mips at 10 to 20), neighbouring columns differ by about as little
/// as round 3's.
#[test]
fn the_squeeze_hands_over_without_a_pop() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let growth = (40.0f32 / 0.6).ln() / 256.0;
    for (shear, v, dv_dy) in [
        (0.0, 17.5, 0.25),
        (0.0, 8.5, 0.25),
        (0.05, 17.5, 0.25),
        (0.0, 17.5, -0.1),
    ] {
        let view = ViewKind::Sweep {
            at: [200.3, v],
            scale0: 0.6,
            growth,
            dv_dy,
            shear,
        };
        let jump = |filter| {
            probe
                .render(&gpu, view, filter, 256, 1)
                .windows(2)
                .map(|p| (p[1][0] - p[0][0]).abs())
                .fold(0.0f32, f32::max)
        };
        let (now, old) = (jump(NOW), jump(ROUND3));
        eprintln!(
            "sweep shear {shear} v {v} dv/dy {dv_dy}: largest step {now:.4}, round 3 {old:.4}"
        );
        assert!(now <= 0.06, "shear {shear} v {v} dv/dy {dv_dy}: step {now}");
    }
}
