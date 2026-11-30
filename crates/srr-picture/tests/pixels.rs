//! `picture_pixels`, the sharp-pixel sampler (sharp-pixels spec §2, §6.1): a probe renders small
//! decoded pictures through it into a float target, and the result is compared with the box
//! average of the nearest-neighbour picture computed here.

mod common;

use common::{ALL_SCALES, checker_png, decode, grey_palette};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, read_f16, require_adapter, srgb};
use srr_picture::{Enhanced, MaskRule};

const TOL: f32 = 1.0 / 1024.0;

fn lin(v6: f32) -> f32 {
    srgb::decode(v6 / 63.0)
}

const PROBE: &str = r"
struct P {
    // The source position of output pixel centre p, in pixels: st = a.xy * p.x + a.zw * p.y + b.xy.
    a: vec4<f32>,
    // xy: the offset; z: lod; w: the mode.
    b: vec4<f32>,
    // xy: the picture size given to picture_pixels.
    size: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: P;
@group(0) @binding(1) var tex: texture_2d<f32>;
@group(0) @binding(2) var samp: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let st = u.a.xy * p.x + u.a.zw * p.y + u.b.xy;
    let hardware = picture_footprint(st);                 // uniform control flow
    let analytic = picture_footprint_of(u.a.xy, u.a.zw);
    let uv = st / u.size.xy;
    switch (i32(u.b.w)) {
        case 1: { return picture_pixels(tex, samp, uv, hardware, u.b.z, u.size.xy); }
        case 2: { return picture_sample(tex, samp, uv, u.b.z); }
        case 3: { return textureSampleLevel(tex, samp, uv, 0.0); }
        case 4: { return vec4<f32>(hardware, analytic); }
        case 5: { return vec4<f32>(picture_pixels_lod(tex, analytic, u.b.z, u.size.xy)); }
        default: { return picture_pixels(tex, samp, uv, analytic, u.b.z, u.size.xy); }
    }
}
";

/// The probe's modes (`u.b.w`).
const PIXELS: u32 = 0;
const PIXELS_HARDWARE: u32 = 1;
const SAMPLE: u32 = 2;
const BILINEAR: u32 = 3;
const FOOTPRINTS: u32 = 4;
const PIXELS_LOD: u32 = 5;

/// One probe render: the map from output pixel centres to source pixels, and what to draw.
#[derive(Clone, Copy)]
struct View {
    /// `st = (a[0], a[1]) * p.x + (a[2], a[3]) * p.y + b`.
    a: [f32; 4],
    b: [f32; 2],
    lod: f32,
    mode: u32,
    /// The picture size given to `picture_pixels`.
    size: (u32, u32),
    address: wgpu::AddressMode,
    /// The output size.
    target: (u32, u32),
}

impl View {
    /// An axis-aligned view of a `size` picture at `mx` by `my` output pixels a source pixel,
    /// filling a `target`; clamp addressing, mode [`PIXELS`], lod 0.
    fn magnified(size: (u32, u32), mx: f32, my: f32, target: (u32, u32)) -> View {
        View {
            a: [1.0 / mx, 0.0, 0.0, 1.0 / my],
            b: [0.0, 0.0],
            lod: 0.0,
            mode: PIXELS,
            size,
            address: wgpu::AddressMode::ClampToEdge,
            target,
        }
    }
}

struct Probe {
    pipe: wgpu::RenderPipeline,
}

impl Probe {
    fn new(gpu: &Gpu) -> Probe {
        let device = &gpu.device;
        let source = srgb::with_wgsl(&srr_picture::with_wgsl(PROBE));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pixels probe"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pixels probe"),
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
        Probe { pipe }
    }

    /// Renders `e` through `v`; the output pixels, row-major.
    fn render(&self, gpu: &Gpu, e: &Enhanced, v: &View) -> Vec<[f32; 4]> {
        let device = &gpu.device;
        let uniform: [f32; 12] = [
            v.a[0],
            v.a[1],
            v.a[2],
            v.a[3],
            v.b[0],
            v.b[1],
            v.lod,
            v.mode as f32,
            v.size.0 as f32,
            v.size.1 as f32,
            0.0,
            0.0,
        ];
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("pixels probe"),
            size: 48,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&buffer, 0, bytemuck::cast_slice(&uniform));
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: v.address,
            address_mode_v: v.address,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pixels probe"),
            layout: &self.pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(e.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let target = Target::new(gpu, v.target.0, v.target.1, 1);
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("pixels probe"),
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
        let (w, h, out) = read_f16(gpu, &target.texture, 0);
        assert_eq!((w, h), v.target);
        out.as_chunks::<4>().0.to_vec()
    }
}

/// A grey picture on the CPU: 6-bit greys per pixel, and how positions outside it are addressed.
struct Picture {
    w: i64,
    h: i64,
    grey: Vec<f32>,
    repeat: bool,
}

impl Picture {
    fn new(w: u32, h: u32, f: impl Fn(u32, u32) -> f32) -> Picture {
        let grey = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| f(x, y))
            .collect();
        Picture {
            w: i64::from(w),
            h: i64::from(h),
            grey,
            repeat: false,
        }
    }

    fn size(&self) -> (u32, u32) {
        (self.w as u32, self.h as u32)
    }

    /// The distinct greys, in order of first use: the palette. Index `i` is `greys()[i]`.
    fn greys(&self) -> Vec<f32> {
        let mut g: Vec<f32> = Vec::new();
        for &v in &self.grey {
            if !g.contains(&v) {
                g.push(v);
            }
        }
        g
    }

    /// The picture decoded on the GPU at scale 1.
    fn decoded(&self, gpu: &Gpu) -> Enhanced {
        let greys = self.greys();
        let idx: Vec<u8> = self
            .grey
            .iter()
            .map(|v| greys.iter().position(|g| g == v).unwrap() as u8)
            .collect();
        let (w, h) = self.size();
        let pal = grey_palette(&greys);
        decode(gpu, w, h, &idx, None, &pal, MaskRule::None, false).0
    }

    /// The linear value of source pixel (x, y), addressed by clamp or repeat.
    fn at(&self, x: i64, y: i64) -> f64 {
        let fold = |v: i64, n: i64| {
            if self.repeat {
                v.rem_euclid(n)
            } else {
                v.clamp(0, n - 1)
            }
        };
        f64::from(lin(
            self.grey[(fold(y, self.h) * self.w + fold(x, self.w)) as usize]
        ))
    }

    /// The box average of the nearest-neighbour picture over the footprint of `wx` by `wy` source
    /// pixels centred at source position (sx, sy): spec §2.1, what `picture_pixels` must return.
    fn boxed(&self, sx: f64, sy: f64, wx: f64, wy: f64) -> f64 {
        let xs = shares(sx, wx);
        let ys = shares(sy, wy);
        let mut sum = 0.0;
        for &(y, ky) in &ys {
            for &(x, kx) in &xs {
                sum += kx * ky * self.at(x, y);
            }
        }
        sum
    }
}

/// The source pixels the interval of width `w` centred at `x` covers, each with its share of the
/// interval. `w` is at most 1 here, so there are one or two.
fn shares(x: f64, w: f64) -> Vec<(i64, f64)> {
    let (lo, hi) = (x - 0.5 * w, x + 0.5 * w);
    let i = lo.floor();
    if w <= 0.0 || hi <= i + 1.0 {
        return vec![(i as i64, 1.0)];
    }
    let upper = (hi - (i + 1.0)) / w;
    vec![(i as i64, 1.0 - upper), (i as i64 + 1, upper)]
}

/// The source position of output pixel (x, y)'s centre under `v`, as the shader computes it.
fn source(v: &View, x: u32, y: u32) -> (f64, f64) {
    let (px, py) = (f64::from(x) + 0.5, f64::from(y) + 0.5);
    let a = v.a.map(f64::from);
    (
        a[0] * px + a[2] * py + f64::from(v.b[0]),
        a[1] * px + a[3] * py + f64::from(v.b[1]),
    )
}

/// What an axis-aligned `v` must show of `pic` at every output pixel: the box average over the
/// pixel's footprint.
fn expected(pic: &Picture, v: &View) -> Vec<f64> {
    assert!(v.a[1] == 0.0 && v.a[2] == 0.0, "an axis-aligned view");
    let (wx, wy) = (f64::from(v.a[0]).min(1.0), f64::from(v.a[3]).min(1.0));
    (0..v.target.1)
        .flat_map(|y| (0..v.target.0).map(move |x| (x, y)))
        .map(|(x, y)| {
            let (sx, sy) = source(v, x, y);
            pic.boxed(sx, sy, wx, wy)
        })
        .collect()
}

/// Asserts the red channel of `got` is `want` within `tol` everywhere; returns the largest error.
fn assert_matches(got: &[[f32; 4]], want: &[f64], tol: f64, what: &str) -> f64 {
    assert_eq!(got.len(), want.len(), "{what}");
    let mut worst = 0.0f64;
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        let err = (f64::from(g[0]) - w).abs();
        assert!(
            err <= tol,
            "{what}: pixel {i} is {}, want {w} (error {err}, allowed {tol})",
            g[0]
        );
        assert!(g[0] == g[1] && g[1] == g[2], "{what}: pixel {i} is grey");
        worst = worst.max(err);
    }
    worst
}

/// An 8x4 one-pixel checker of greys 10 and 50.
fn checker() -> Picture {
    Picture::new(8, 4, |x, y| if (x + y) % 2 == 0 { 10.0 } else { 50.0 })
}

/// The contrast of greys 10 and 50.
fn contrast() -> f64 {
    f64::from(lin(50.0) - lin(10.0))
}

#[test]
fn integer_magnification_is_exact_blocks() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let pic = checker();
    let tex = pic.decoded(&gpu);
    for m in [4u32, 3] {
        let v = View::magnified(pic.size(), m as f32, m as f32, (8 * m, 4 * m));
        let got = probe.render(&gpu, &tex, &v);
        let want: Vec<f64> = (0..4 * m)
            .flat_map(|y| (0..8 * m).map(move |x| (x, y)))
            .map(|(x, y)| pic.at(i64::from(x / m), i64::from(y / m)))
            .collect();
        let worst = assert_matches(&got, &want, f64::from(TOL), &format!("{m}x"));
        println!("{m}x: largest error {worst:e}");
    }
}

/// How many pixels of `row` differ from both `a` and `b` by more than `tol`.
fn mixed(row: &[f32], a: f64, b: f64, tol: f64) -> usize {
    row.iter()
        .filter(|&&v| (f64::from(v) - a).abs() > tol && (f64::from(v) - b).abs() > tol)
        .count()
}

/// An 8x4 picture, columns 0-3 grey 10 and columns 4-7 grey 50.
fn halves() -> Picture {
    Picture::new(8, 4, |x, _| if x < 4 { 10.0 } else { 50.0 })
}

#[test]
fn an_edge_ramps_over_one_pixel() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let (a, b, c) = (f64::from(lin(10.0)), f64::from(lin(50.0)), contrast());
    let tol = c / 128.0;

    // A vertical edge at 5.4 output pixels a column.
    let pic = halves();
    let tex = pic.decoded(&gpu);
    let v = View::magnified(pic.size(), 5.4, 1.0, (43, 4));
    let got = probe.render(&gpu, &tex, &v);
    let worst = assert_matches(&got, &expected(&pic, &v), tol, "vertical edge");
    println!("vertical edge: largest error {worst:e} (C/128 = {:e})", tol);
    for row in got.chunks(43) {
        let reds: Vec<f32> = row.iter().map(|p| p[0]).collect();
        // The plan's closed form: pixel j covers [j, j + 1] / 5.4 and the edge is at 4.
        for (j, &r) in reds.iter().enumerate() {
            let share = (((j + 1) as f64) / 5.4 - 4.0).clamp(0.0, 1.0 / 5.4) * 5.4;
            let want = a + (b - a) * share;
            assert!(
                (f64::from(r) - want).abs() <= tol,
                "pixel {j}: {r} vs {want}"
            );
        }
        assert!(mixed(&reds, a, b, tol) <= 1, "one mixed pixel a row");
        assert_eq!(mixed(&reds, a, b, tol), 1, "5.4 is not whole: one is mixed");
    }

    // A horizontal edge at 5.4 output pixels a row.
    let pic = Picture::new(4, 8, |_, y| if y < 4 { 10.0 } else { 50.0 });
    let tex = pic.decoded(&gpu);
    let v = View::magnified(pic.size(), 1.0, 5.4, (4, 43));
    let got = probe.render(&gpu, &tex, &v);
    assert_matches(&got, &expected(&pic, &v), tol, "horizontal edge");
    for x in 0..4 {
        let column: Vec<f32> = (0..43).map(|y| got[y * 4 + x][0]).collect();
        assert_eq!(mixed(&column, a, b, tol), 1, "one mixed pixel a column");
    }

    // Both at once, 9 by 5.4: the corner pixel is the product of the two coverages.
    let pic = Picture::new(8, 8, |x, y| if (x < 4) == (y < 4) { 10.0 } else { 50.0 });
    let tex = pic.decoded(&gpu);
    let v = View::magnified(pic.size(), 9.0, 5.4, (72, 43));
    let got = probe.render(&gpu, &tex, &v);
    let worst = assert_matches(&got, &expected(&pic, &v), tol, "quadrants");
    println!("quadrants: largest error {worst:e}");
    for (y, row) in got.chunks(72).enumerate() {
        let reds: Vec<f32> = row.iter().map(|p| p[0]).collect();
        // Row 21 covers source rows 3.89 to 4.07: every pixel of it is mixed in y. In the other
        // rows the vertical edge is on a pixel boundary (36 = 4 x 9): none is mixed.
        if y != 21 {
            assert_eq!(mixed(&reds, a, b, tol), 0, "row {y}");
        }
    }
}

#[test]
fn a_sub_pixel_shift_moves_the_edge_continuously() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let c = contrast();
    let pic = halves();
    let tex = pic.decoded(&gpu);
    let mut sums = Vec::new();
    for k in 0..=8 {
        // The picture moves right by k/8 of an output pixel.
        let mut v = View::magnified(pic.size(), 5.4, 1.0, (43, 4));
        v.b[0] = -(k as f32) / (8.0 * 5.4);
        let got = probe.render(&gpu, &tex, &v);
        assert_matches(
            &got,
            &expected(&pic, &v),
            c / 128.0,
            &format!("shift {k}/8"),
        );
        sums.push(got[..43].iter().map(|p| f64::from(p[0])).sum::<f64>());
    }
    // Each eighth of a pixel takes an eighth of the contrast out of the row.
    for (k, pair) in sums.windows(2).enumerate() {
        let step = pair[0] - pair[1];
        assert!(
            (step - c / 8.0).abs() <= c / 64.0,
            "step {k}: {step} vs {}",
            c / 8.0
        );
    }
}

#[test]
fn a_star_keeps_its_light() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let pic = Picture::new(8, 8, |x, y| if (x, y) == (3, 4) { 60.0 } else { 0.0 });
    let tex = pic.decoded(&gpu);
    let star = f64::from(lin(60.0));
    for (mx, my) in [(1.0f32, 1.0f32), (1.5, 1.5), (5.4, 9.0)] {
        let target = ((8.0 * mx).ceil() as u32, (8.0 * my).ceil() as u32);
        for sx in [0.0f32, 0.375, 0.625] {
            for sy in [0.0f32, 0.375, 0.625] {
                let mut v = View::magnified(pic.size(), mx, my, target);
                v.b = [-sx / mx, -sy / my];
                let got = probe.render(&gpu, &tex, &v);
                let sum: f64 = got.iter().map(|p| f64::from(p[0])).sum();
                let want = f64::from(mx) * f64::from(my) * star;
                assert!(
                    (sum - want).abs() <= 0.01 * want,
                    "{mx} x {my}, shift ({sx}, {sy}): sum {sum}, want {want}"
                );
            }
        }
    }
}

#[test]
fn magnification_one_is_bilinear() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let pic = checker();
    let tex = pic.decoded(&gpu);
    let mut v = View::magnified(pic.size(), 1.0, 1.0, (8, 4));
    v.b = [0.3, 0.7];
    let sharp = probe.render(&gpu, &tex, &v);
    v.mode = BILINEAR;
    let bilinear = probe.render(&gpu, &tex, &v);
    let mut off_centre = false;
    for (s, b) in sharp.iter().zip(&bilinear) {
        assert!((s[0] - b[0]).abs() <= TOL, "{s:?} vs {b:?}");
        off_centre |= (f64::from(b[0]) - f64::from(lin(10.0))).abs() > 0.05
            && (f64::from(b[0]) - f64::from(lin(50.0))).abs() > 0.05;
    }
    assert!(off_centre, "the positions are off the pixel centres");
}

#[test]
fn minified_is_the_filtered_path() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let greys = [0.0, 9.0, 18.0, 27.0, 36.0, 45.0, 54.0, 63.0];
    let pic = Picture::new(32, 32, |x, y| greys[((x * 7 + y * 13) % 8) as usize]);
    let tex = pic.decoded(&gpu);
    let mut v = View::magnified(pic.size(), 0.4, 0.4, (12, 12));
    let mut render = |lod: f32, mode: u32| {
        v.lod = lod;
        v.mode = mode;
        probe.render(&gpu, &tex, &v)
    };
    for lod in [1.0f32, 1.7, 3.0] {
        let sharp = render(lod, PIXELS);
        let filtered = render(lod, SAMPLE);
        for (s, f) in sharp.iter().zip(&filtered) {
            assert!((s[0] - f[0]).abs() <= 1e-6, "lod {lod}: {s:?} vs {f:?}");
        }
    }
    let at0 = render(0.0, PIXELS);
    let half = render(0.5, PIXELS);
    let filtered = render(0.5, SAMPLE);
    let mut differ = false;
    for ((h, a), f) in half.iter().zip(&at0).zip(&filtered) {
        let want = 0.5 * (a[0] + f[0]);
        assert!((h[0] - want).abs() <= TOL, "lod 0.5: {} vs {want}", h[0]);
        differ |= (a[0] - f[0]).abs() > 0.02;
    }
    assert!(
        differ,
        "the two ends of the hand-over differ on this picture"
    );
    // Below 0 the level changes nothing: all pixels.
    assert_eq!(render(-3.0, PIXELS), at0);
}

/// The view of the 8x8 checker turned 30 degrees at 6x, centred in a 64x64 target.
fn rotated() -> (Picture, View) {
    let pic = Picture::new(8, 8, |x, y| if (x + y) % 2 == 0 { 10.0 } else { 50.0 });
    let (sin, cos) = 30.0f32.to_radians().sin_cos();
    let a = [cos / 6.0, sin / 6.0, -sin / 6.0, cos / 6.0];
    let v = View {
        a,
        b: [4.0 - 32.0 * (a[0] + a[2]), 4.0 - 32.0 * (a[1] + a[3])],
        lod: 0.0,
        mode: PIXELS,
        size: pic.size(),
        address: wgpu::AddressMode::ClampToEdge,
        target: (64, 64),
    };
    (pic, v)
}

#[test]
fn a_rotated_block_keeps_its_colour() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let (pic, mut v) = rotated();
    let tex = pic.decoded(&gpu);
    let tol = contrast() / 128.0;
    let mut inner = 0;
    for mode in [PIXELS, PIXELS_HARDWARE] {
        v.mode = mode;
        let got = probe.render(&gpu, &tex, &v);
        for y in 0..64 {
            for x in 0..64 {
                let (sx, sy) = source(&v, x, y);
                if !(0.0..8.0).contains(&sx) || !(0.0..8.0).contains(&sy) {
                    continue;
                }
                // The distance to the nearest block edge, in output pixels.
                let d = (sx - sx.round()).abs().min((sy - sy.round()).abs()) * 6.0;
                if d <= 1.0 {
                    continue;
                }
                inner += 1;
                let want = pic.at(sx.floor() as i64, sy.floor() as i64);
                let g = f64::from(got[(y * 64 + x) as usize][0]);
                assert!(
                    (g - want).abs() <= tol,
                    "mode {mode} pixel ({x}, {y}): {g} vs {want}"
                );
            }
        }
    }
    assert!(
        inner > 2 * 500,
        "enough pixels were inside a block: {inner}"
    );

    // The hardware derivatives give the analytic footprint: 1/6 on both axes.
    v.mode = FOOTPRINTS;
    for (i, p) in probe.render(&gpu, &tex, &v).iter().enumerate() {
        for (c, f) in p.iter().enumerate() {
            assert!(
                (f - 1.0 / 6.0).abs() <= 0.01 / 6.0,
                "pixel {i} channel {c}: {p:?}"
            );
        }
    }
}

#[test]
fn the_wrap_is_an_edge_like_any_other() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let mut pic = Picture::new(8, 2, |x, _| match x {
        0 => 10.0,
        7 => 50.0,
        _ => 30.0,
    });
    let tex = pic.decoded(&gpu);
    let tol = contrast() / 128.0;
    // The row runs from source column 6 to past 10: over the texture's end at 8.
    let mut v = View::magnified(pic.size(), 5.4, 1.0, (24, 2));
    v.b[0] = 6.0;

    v.address = wgpu::AddressMode::Repeat;
    pic.repeat = true;
    let want = expected(&pic, &v);
    for mode in [PIXELS, PIXELS_HARDWARE] {
        // PIXELS_HARDWARE takes the derivatives of the unwrapped position (spec §2.4 rule 3).
        v.mode = mode;
        let got = probe.render(&gpu, &tex, &v);
        assert_matches(&got, &want, tol, &format!("repeat, mode {mode}"));
        // The edge between the last column (50) and the first (10) is at output 10.8: pixel 10
        // alone is mixed there, as at the interior edges at 7 (5.4) and 9 (16.2).
        let reds: Vec<f32> = got[..24].iter().map(|p| p[0]).collect();
        let (a, b) = (f64::from(lin(50.0)), f64::from(lin(10.0)));
        assert!((f64::from(reds[9]) - a).abs() <= tol && (f64::from(reds[11]) - b).abs() <= tol);
        assert_eq!(mixed(&reds[9..12], a, b, tol), 1);
    }

    v.mode = PIXELS;
    v.address = wgpu::AddressMode::ClampToEdge;
    pic.repeat = false;
    let got = probe.render(&gpu, &tex, &v);
    assert_matches(&got, &expected(&pic, &v), tol, "clamp");
    for (i, p) in got.iter().enumerate() {
        if source(&v, i as u32 % 24, 0).0 >= 8.0 {
            assert!((p[0] - lin(50.0)).abs() <= TOL, "pixel {i} past the end");
        }
    }
}

#[test]
fn a_cut_out_edge_is_premultiplied() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    // Columns 0-3 artwork (grey 40), columns 4-7 cut out.
    let green: Vec<u8> = (0..16).map(|i| if i % 8 < 4 { 255 } else { 0 }).collect();
    let pal = grey_palette(&[40.0]);
    let (tex, _) = decode(
        &gpu,
        8,
        2,
        &[0; 16],
        Some(&green),
        &pal,
        MaskRule::Green,
        true,
    );
    let mask = Picture::new(8, 2, |x, _| if x < 4 { 63.0 } else { 0.0 });
    let v = View::magnified((8, 2), 5.4, 1.0, (43, 2));
    let got = probe.render(&gpu, &tex, &v);
    let colour = lin(40.0);
    let mut mixed = 0;
    for (p, cover) in got.iter().zip(expected(&mask, &v)) {
        let cover = cover as f32;
        assert!(
            (p[3] - cover).abs() <= 1.0 / 128.0,
            "alpha {p:?} vs {cover}"
        );
        for c in &p[..3] {
            assert!(
                (c - cover * colour).abs() <= colour / 128.0,
                "{p:?} vs coverage {cover}"
            );
        }
        mixed += usize::from(cover > 0.05 && cover < 0.95);
    }
    assert_eq!(mixed, 2, "one mixed pixel in each of the two rows");
}

/// 2x replacement art for a 4x2 picture, and the view of it at 6 output pixels a picture pixel.
fn art(gpu: &Gpu) -> (Enhanced, View) {
    let tex = Enhanced::from_art(gpu, &checker_png(), (4, 2), true, ALL_SCALES).unwrap();
    assert_eq!((tex.size(), tex.scale()), ((8, 4), 2));
    (tex, View::magnified((4, 2), 6.0, 6.0, (24, 12)))
}

#[test]
fn art_stays_filtered() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let (tex, mut v) = art(&gpu);
    for lod in [0.0f32, 1.5] {
        v.lod = lod;
        v.mode = PIXELS;
        let sharp = probe.render(&gpu, &tex, &v);
        v.mode = SAMPLE;
        let filtered = probe.render(&gpu, &tex, &v);
        for (s, f) in sharp.iter().zip(&filtered) {
            for c in 0..4 {
                assert!((s[c] - f[c]).abs() <= 1e-6, "lod {lod}: {s:?} vs {f:?}");
            }
        }
    }
}

#[test]
fn a_zero_footprint_is_the_pixel_under_it() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let pic = checker();
    let tex = pic.decoded(&gpu);
    let mut v = View::magnified(pic.size(), 1.0, 1.0, (4, 4));
    v.a = [0.0; 4];
    v.b = [2.5, 1.5];
    let want = pic.at(2, 1) as f32;
    for mode in [PIXELS, PIXELS_HARDWARE] {
        v.mode = mode;
        for p in probe.render(&gpu, &tex, &v) {
            assert!(p.iter().all(|c| c.is_finite()), "{p:?}");
            assert!((p[0] - want).abs() <= TOL, "mode {mode}: {p:?} vs {want}");
        }
    }
}

#[test]
fn the_probe_is_pure() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let (pic, mut v) = rotated();
    let tex = pic.decoded(&gpu);
    for mode in [PIXELS, PIXELS_HARDWARE] {
        v.mode = mode;
        let first = probe.render(&gpu, &tex, &v);
        assert_eq!(first, probe.render(&gpu, &tex, &v), "mode {mode}");
    }
}

#[test]
fn the_curved_map_level_follows_the_footprint() {
    let Some(gpu) = require_adapter() else { return };
    let probe = Probe::new(&gpu);
    let pic = checker();
    let tex = pic.decoded(&gpu);
    let level = |tex: &Enhanced, size: (u32, u32), a: [f32; 4]| {
        let mut v = View::magnified(size, 1.0, 1.0, (2, 2));
        v.a = a;
        v.lod = 0.3;
        v.mode = PIXELS_LOD;
        let got = probe.render(&gpu, tex, &v);
        assert!(got.iter().all(|p| p[0].is_finite() && *p == got[0]));
        got[0][0]
    };
    // The target is a half float: 11 bits of mantissa.
    let near = |got: f32, want: f32| (got - want).abs() <= want.abs() / 1024.0;
    // Magnified on both axes, and a zero footprint: the view's level stands.
    assert!(near(level(&tex, pic.size(), [0.5, 0.0, 0.0, 0.25]), 0.3));
    assert!(near(level(&tex, pic.size(), [0.0; 4]), 0.3));
    // Minified on either axis: the footprint's own level.
    let got = level(&tex, pic.size(), [3.0, 0.0, 0.0, 1.0]);
    assert!(near(got, 3.0f32.log2()), "{got}");
    let got = level(&tex, pic.size(), [1.0, 0.0, 0.0, 6.0]);
    assert!(near(got, 6.0f32.log2()), "{got}");
    // Replacement art (a texture larger than the picture) keeps the view's level.
    let (art, v) = art(&gpu);
    assert!(near(level(&art, v.size, [3.0, 0.0, 0.0, 3.0]), 0.3));
}
