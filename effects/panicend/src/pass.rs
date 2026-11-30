//! PANICEND's GPU side (spec §4.4): one full-screen pass, drawn
//! single-sample into the target's resolved `view`.
//!
//! Its resources: a uniform block written per draw; a storage buffer with
//! classic's DAC for the current tick; smooth's troll, TECHNO's
//! [`SmoothTroll`] decoded again whenever the fade or flash changes (so the
//! hand-off frame is TECHNO's), and the 233×401 `Rgba32Float` prefix sums
//! (the squeeze; with replacement art, the art's own, `sums::ArtSums`,
//! 932×1601 at 4x); classic's current frame, `R8Uint` 320×400, rewritten
//! only when the whole tick changes.

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, FULLSCREEN_VS, Gpu, Target, srgb};
use srr_picture::{Palette, art};
use techno::pass::{SmoothTroll, troll_art, troll_transform};
use techno::troll::{HEIGHT, Picture, WIDTH};
use wgpu::util::DeviceExt;

use crate::replay::{Frame, LAST_DRAWN_TICK, Replay};
use crate::sums::{self, ArtSums, BOUNDARIES, COLUMNS};
use crate::timeline;

/// The uniform block's `vec4<f32>` slots (see `panicend.wgsl`'s `U`).
const VIEW: usize = 0;
const MISC: usize = 1;
const CURVES: usize = 2;
const PHASE: usize = 3;
const MEAN: usize = 4;
const SIZE: usize = 5;
const SLOTS: usize = 6;

/// The line appears at 13, is gone at 59.5, and the dot appears at 61.
const LINE_FROM: f64 = 13.0;
const LINE_GONE: f64 = 59.5;
const DOT_FROM: f64 = 61.0;

/// Smooth's phases (`phase.x`).
const BAND: f32 = 0.0;
const BLACK: f32 = 1.0;
const DOT: f32 = 2.0;

type Uniforms = [[f32; 4]; SLOTS];

/// Classic's lit columns from tick 4, inclusive: the band and the line
/// span x 40–276 (spec §3).
pub const LIT: (f64, f64) = (40.0, 276.0);
/// The reference height, as TECHNO's `REF_H`.
const REF_H: f64 = 240.0;

/// Classic's placement: TECHNO's troll transform wherever its output shows
/// all of the lit columns 40–276 (4:3 and wider, so 16:9 is unchanged);
/// otherwise those columns are fitted, `fit_inside(237, 240)`, centred on
/// x 160 or sliding toward their centre, so none is cropped and the dot
/// stays on screen.
pub fn classic_transform(frame: &Framing) -> [f32; 4] {
    let troll = troll_transform(frame);
    let left = f64::from(troll[2]);
    let right = f64::from(frame.width as f32 * troll[0] + troll[2]);
    if left <= LIT.0 && right >= LIT.1 + 1.0 {
        return troll;
    }
    let (ew, eh) = frame.fit_inside(LIT.1 + 1.0 - LIT.0, REF_H);
    let cx = 160f64.max(LIT.1 + 1.0 - ew / 2.0).min(LIT.0 + ew / 2.0);
    [
        (ew / f64::from(frame.width)) as f32,
        (eh / f64::from(frame.height)) as f32,
        (cx - ew / 2.0) as f32,
        (REF_H / 2.0 - eh / 2.0) as f32,
    ]
}

/// The troll's 6-bit palette at fade `f` (0–60) and flash `w`, the palette
/// smooth's troll is decoded under: entry 0 is `w·63` grey, the rest
/// `(f·63 + v·(64 − f))/64`. (The painting has no index 0, and smooth's
/// texture none at all: its border is filled.)
pub fn faded_palette(palette: &[[u8; 3]; 256], f: f32, w: f32) -> [[f32; 3]; 256] {
    let mut out = palette.map(|c| c.map(|v| (f * 63.0 + f32::from(v) * (64.0 - f)) / 64.0));
    out[0] = [w * 63.0; 3];
    out
}

/// The uniform block at time `t` (ticks). `is_art`: the troll is replacement
/// art, faded toward white in the shader instead of through a palette, and
/// squeezed through sums of its own texels, `scale` a picture pixel.
fn uniforms(
    t: f64,
    frame: &Framing,
    style: Style,
    mean: [f32; 3],
    is_art: bool,
    scale: u32,
) -> Uniforms {
    let mut u: Uniforms = [[0.0; 4]; SLOTS];
    let view = if style == Style::Classic {
        classic_transform(frame)
    } else {
        troll_transform(frame)
    };
    u[VIEW] = view;
    let r = timeline::half_rows(frame);
    let h = timeline::band_half(t, r);
    let classic = if style == Style::Classic { 1.0 } else { 0.0 };
    u[MISC] = [classic, r as f32, h as f32, timeline::centre(t, r) as f32];
    // ℓ applies from the line on; before it the band spans the output.
    let l = if t >= LINE_FROM {
        timeline::line_fraction(t)
    } else {
        1.0
    };
    u[CURVES] = [
        timeline::fade(t) as f32,
        timeline::flash(t) as f32,
        l as f32,
        timeline::mix(h, r) as f32,
    ];
    let (phase, b) = if t >= DOT_FROM {
        (DOT, timeline::dot(t).unwrap_or(0.0))
    } else if t >= LINE_GONE {
        (BLACK, 0.0)
    } else {
        (BAND, 0.0)
    };
    // z: the smooth picture's base level, unclamped so the squeeze's
    // factor can lift it from below zero (a negative base keeps the troll
    // sharp until the squeeze really minifies its rows); w: 1 = replacement
    // art. Rows are the denser axis of a 320×400 picture under the isotropic
    // fit (0.6 units a row against 1 a column), so this is the hand-over's
    // "denser axis" (sharp-pixels spec §2.3, §4) without a `max`.
    let base_lod = if style == Style::Classic {
        0.0
    } else {
        (scale as f32 * view[1] / 0.6).log2()
    };
    u[PHASE] = [phase, b as f32, base_lod, if is_art { 1.0 } else { 0.0 }];
    // w: the sums' texels per picture pixel (the art's multiple, or 1).
    let sums_scale = if is_art { scale as f32 } else { 1.0 };
    u[MEAN] = [mean[0], mean[1], mean[2], sums_scale];
    let (w, hgt) = (frame.width as f32, frame.height as f32);
    u[SIZE] = [w, hgt, view[2], w * view[0] + view[2]];
    u
}

/// Classic's tick at time `t`: `⌊t⌋`, clamped to 0..=120.
fn classic_tick(t: f64) -> i64 {
    (t.floor() as i64).clamp(0, LAST_DRAWN_TICK as i64)
}

/// `frame`'s indices as 320×400, a 200-row frame's rows doubled.
fn full_rows(frame: &Frame) -> Vec<u8> {
    let repeat = HEIGHT / frame.height;
    let mut out = Vec::with_capacity(WIDTH * HEIGHT);
    for row in frame.indices.chunks(frame.width) {
        for _ in 0..repeat {
            out.extend_from_slice(row);
        }
    }
    out
}

/// `dac` as 256 × `vec4<i32>`.
fn dac_entries(dac: &[u8; 768]) -> Vec<i32> {
    dac.chunks(3)
        .flat_map(|c| [i32::from(c[0]), i32::from(c[1]), i32::from(c[2]), 0])
        .collect()
}

/// The pass: its pipeline, uniform buffer, buffers and textures.
pub struct PanicendPass {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    dac: wgpu::Buffer,
    frame: wgpu::Texture,
    /// Classic's frames, replayed from `picture` on first use.
    picture: Picture,
    replay: Option<Replay>,
    /// Classic's tick whose frame and DAC are uploaded.
    uploaded: Option<i64>,
    mean: [f32; 3],
    /// Smooth's troll, keyed by (fade, flash).
    troll: SmoothTroll<(f32, f32)>,
}

impl PanicendPass {
    /// Builds the pipeline and uploads smooth's troll, its stage, the prefix
    /// sums, and an empty classic frame and DAC. Smooth's troll is the
    /// bundled replacement art (`assets/art/troll.png`) when there is one,
    /// as TECHNO's.
    pub fn new(gpu: &Gpu, picture: &Picture) -> PanicendPass {
        PanicendPass::with_art(gpu, picture, art::lookup("troll"))
    }

    /// The same with smooth's troll from the replacement-art PNG `art`, or
    /// decoded from the picture's indices when `None`. With art the squeeze's
    /// prefix sums and the glow's colour are the art's own ([`ArtSums`]), so
    /// the squeezed troll is the art from the first frame to the last.
    ///
    /// # Panics
    ///
    /// If `art` is not a valid troll replacement.
    pub fn with_art(gpu: &Gpu, picture: &Picture, art: Option<&[u8]>) -> PanicendPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("panicend"),
            source: wgpu::ShaderSource::Wgsl(
                srgb::with_wgsl(&srr_picture::with_wgsl(&techno::pass::with_wgsl(&format!(
                    "{FULLSCREEN_VS}\n{}",
                    include_str!("panicend.wgsl")
                ))))
                .into(),
            ),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("panicend params"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let dac = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("panicend dac"),
            contents: bytemuck::cast_slice(&[0i32; 256 * 4]),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });
        let art = art.map(troll_art);
        let troll = SmoothTroll::new(
            gpu,
            picture,
            art.as_ref(),
            (0.0, 0.0),
            &Palette::from_6bit_f32(&faded_palette(&picture.palette, 0.0, 0.0)),
        );
        let (sums, size, mean) = match art.as_ref().map(ArtSums::new) {
            Some(a) => {
                let size = (a.columns() as u32, a.boundaries() as u32);
                (a.sums, size, a.mean)
            }
            None => (
                sums::prefix_sums(picture),
                (COLUMNS as u32, BOUNDARIES as u32),
                sums::mean_colour(picture),
            ),
        };
        let sums_texture = device.create_texture_with_data(
            &gpu.queue,
            &texture_descriptor(
                "panicend prefix sums",
                wgpu::TextureFormat::Rgba32Float,
                size,
            ),
            wgpu::util::TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&sums),
        );
        let frame = device.create_texture(&texture_descriptor(
            "panicend frame",
            wgpu::TextureFormat::R8Uint,
            (WIDTH as u32, HEIGHT as u32),
        ));

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let buffer = |ty| wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let read_only = wgpu::BufferBindingType::Storage { read_only: true };
        let tex = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uint = tex(wgpu::TextureSampleType::Uint);
        let float = tex(wgpu::TextureSampleType::Float { filterable: false });
        let filterable = tex(wgpu::TextureSampleType::Float { filterable: true });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("panicend"),
            entries: &[
                entry(0, buffer(wgpu::BufferBindingType::Uniform)),
                entry(2, buffer(read_only)),
                entry(4, float),
                entry(5, uint),
                entry(6, filterable),
                entry(
                    7,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(8, filterable),
                entry(
                    9,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let views = [&sums_texture, &frame].map(|t| t.create_view(&Default::default()));
        let [troll_tex, troll_sampler, stage_tex, stage_sampler] = troll.resources();
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("panicend"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: dac.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&views[0]),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&views[1]),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: troll_tex,
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: troll_sampler,
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: stage_tex,
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: stage_sampler,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("panicend"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("panicend"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_fullscreen"),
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
        PanicendPass {
            pipeline,
            bind_group,
            params,
            dac,
            frame,
            picture: picture.clone(),
            replay: None,
            uploaded: None,
            mean,
            troll,
        }
    }

    /// Replays classic's frames now rather than at the first classic draw.
    pub fn prepare_classic(&mut self) {
        self.classic_replay();
    }

    fn classic_replay(&mut self) -> &Replay {
        let picture = &self.picture;
        self.replay.get_or_insert_with(|| Replay::new(picture))
    }

    /// How many times smooth's troll has been decoded.
    pub fn runs(&self) -> u32 {
        self.troll.runs()
    }

    /// Draws time `t` (ticks) over the whole of `target.view`
    /// (single-sample). Classic's frame and DAC are rewritten only when its
    /// whole tick changes.
    ///
    /// The uniforms are written with `queue.write_buffer`, so draw at most
    /// once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        t: f64,
        frame: &Framing,
        style: Style,
    ) {
        if style == Style::Classic {
            let tick = classic_tick(t);
            if self.uploaded != Some(tick) {
                let f = self.classic_replay().frame(tick);
                let (rows, dac) = (full_rows(f), dac_entries(&f.dac));
                write(gpu, &self.frame, &rows);
                gpu.queue
                    .write_buffer(&self.dac, 0, bytemuck::cast_slice(&dac));
                self.uploaded = Some(tick);
            }
        }
        if style == Style::Smooth {
            let key = (timeline::fade(t) as f32, timeline::flash(t) as f32);
            let palette = &self.picture.palette;
            self.troll.ensure(gpu, enc, key, || {
                Palette::from_6bit_f32(&faded_palette(palette, key.0, key.1))
            });
        }
        let is_art = self.troll.is_art();
        let u = uniforms(t, frame, style, self.mean, is_art, self.troll.scale());
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("panicend"),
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// A sampled `w`×`h` texture of `format`, written whole by `write_texture`.
fn texture_descriptor(
    label: &str,
    format: wgpu::TextureFormat,
    (w, h): (u32, u32),
) -> wgpu::TextureDescriptor<'_> {
    wgpu::TextureDescriptor {
        label: Some(label),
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
    }
}

/// Writes all of the `R8Uint` `texture` from `data`, row-major.
fn write(gpu: &Gpu, texture: &wgpu::Texture, data: &[u8]) {
    let size = texture.size();
    assert_eq!(
        data.len(),
        (size.width * size.height) as usize,
        "{texture:?}"
    );
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        data,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Spec §4.3: the seam's uniforms at t = 0, and the hard cuts at 59.5
    /// and 61.
    #[test]
    fn the_uniforms_carry_the_phases() {
        for f in [Framing::new(320, 180), Framing::new(180, 320)] {
            let u = uniforms(0.0, &f, Style::Smooth, [0.0; 3], false, 1);
            let r = timeline::half_rows(&f) as f32;
            assert_eq!(u[MISC][..3], [0.0, r, r]);
            assert_eq!(u[CURVES], [0.0, 0.0, 1.0, 0.0]);
            assert_eq!(u[PHASE][0], BAND);
        }
        let f = Framing::new(320, 180);
        assert_eq!(
            uniforms(12.9, &f, Style::Smooth, [0.0; 3], false, 1)[CURVES][2],
            1.0
        );
        assert_eq!(
            uniforms(59.49, &f, Style::Smooth, [0.0; 3], false, 1)[PHASE][0],
            BAND
        );
        assert_eq!(
            uniforms(59.5, &f, Style::Smooth, [0.0; 3], false, 1)[PHASE][0],
            BLACK
        );
        assert_eq!(
            uniforms(60.99, &f, Style::Smooth, [0.0; 3], false, 1)[PHASE][0],
            BLACK
        );
        let u = uniforms(61.0, &f, Style::Smooth, [0.0; 3], false, 1);
        assert_eq!(u[PHASE][..2], [DOT, 63.0]);
        // The base level is TECHNO's before its clamp, view.y / 0.6 in log2:
        // 2.22 rows a pixel at 320×180 here (level 1.15), and still unclamped.
        assert_eq!(u[PHASE][2], (1.0 * u[VIEW][1] / 0.6).log2());
        assert!((u[PHASE][2] - (240.0f32 / 180.0 / 0.6).log2()).abs() < 1e-5);
        let big = uniforms(
            0.0,
            &Framing::new(3840, 2160),
            Style::Smooth,
            [0.0; 3],
            false,
            1,
        );
        assert!(
            big[PHASE][2] < -2.0,
            "magnified is negative: {}",
            big[PHASE][2]
        );
        let u = uniforms(0.0, &f, Style::Classic, [0.0; 3], false, 1);
        assert_eq!(u[MISC][0], 1.0);
        // 16:9 is 240·16/9 units wide, centred on 160.
        let half = 240.0 * 16.0 / 9.0 / 2.0;
        assert_eq!(u[SIZE][..2], [320.0, 180.0]);
        assert!((u[SIZE][2] - (160.0 - half)).abs() < 1e-3, "{:?}", u[SIZE]);
        assert!((u[SIZE][3] - (160.0 + half)).abs() < 1e-3, "{:?}", u[SIZE]);
    }

    /// Classic shows the lit columns 40–276 in every shape;
    /// where TECHNO's troll transform already does (4:3, 16:9 and wider) it
    /// is that transform unchanged.
    #[test]
    fn classic_never_crops_the_lit_columns() {
        for (w, h) in [
            (180, 320),
            (2160, 3840),
            (1080, 1920),
            (466, 828),
            (300, 320),
            (320, 320),
            (320, 240),
            (320, 180),
            (3840, 2160),
            (1600, 1200),
        ] {
            let f = Framing::new(w, h);
            let k = classic_transform(&f);
            let left = f64::from(k[2]);
            let right = f64::from(w as f32 * k[0] + k[2]);
            assert!(left <= LIT.0 + 1e-4, "{w}x{h}: left {left}");
            assert!(right >= LIT.1 + 1.0 - 1e-4, "{w}x{h}: right {right}");
            assert!((k[0] - k[1]).abs() < 1e-6, "{w}x{h}: square units");
            if w * 3 >= h * 4 {
                assert_eq!(k, troll_transform(&f), "{w}x{h}");
            }
        }
        // 9:16 fits the 237 lit columns exactly: 1.7% smaller than TECHNO's.
        let k = classic_transform(&Framing::new(180, 320));
        assert!((f64::from(k[0]) - 237.0 / 180.0).abs() < 1e-5);
        assert!((f64::from(k[2]) - 40.0).abs() < 1e-4);
    }

    #[test]
    fn faded_palette_mixes_toward_white_and_greys_entry_0() {
        let mut pal = [[0u8; 3]; 256];
        pal[0] = [9, 9, 9];
        pal[5] = [10, 20, 40];
        let p = faded_palette(&pal, 0.0, 0.5);
        assert_eq!(p[0], [31.5; 3]);
        assert_eq!(p[5], [10.0, 20.0, 40.0]);
        let p = faded_palette(&pal, 64.0, 1.0);
        assert_eq!(p[0], [63.0; 3]);
        assert_eq!(p[5], [63.0; 3]);
    }

    #[test]
    fn classic_steps_whole_ticks() {
        assert_eq!(classic_tick(-3.0), 0);
        assert_eq!(classic_tick(1.5), 1);
        assert_eq!(classic_tick(120.99), 120);
        assert_eq!(classic_tick(451.0), 120);
    }

    #[test]
    fn a_200_row_frame_is_doubled() {
        let f = Frame {
            width: 320,
            height: 200,
            indices: (0..320 * 200).map(|i| (i / 320) as u8).collect(),
            dac: [0; 768],
        };
        let full = full_rows(&f);
        assert_eq!(full.len(), 320 * 400);
        for y in [0usize, 1, 198, 199, 399] {
            assert_eq!(full[y * 320 + 7], (y / 2) as u8, "row {y}");
        }
    }
}
