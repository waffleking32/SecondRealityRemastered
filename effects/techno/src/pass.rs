//! TECHNO's GPU side (spec §4.1, §4.7): one full-screen pass, drawn
//! single-sample into the target's resolved `view`, with a branch per scene
//! (black, rings, wipe, bars, troll). Smooth lays the wipes out in the
//! frame's [`StripLayout`]: on its side in a portrait frame.
//!
//! Its resources: a uniform block written per draw; a storage buffer with
//! `SIN1024` (i32) and the troll's 6-bit palette; the classic rings'
//! 1024×1024 `R8Uint` d² lookup ([`rings::lut`]) and `TROLL.UP`'s 320×400
//! `R8Uint` indices; for smooth, the [`SmoothTroll`], which PANICEND shares.

use srr_core::{Framing, StripLayout, Style};
use srr_gpu::{COLOR_FORMAT, FULLSCREEN_VS, Gpu, Target, srgb};
use srr_picture::{
    ArtImage, Input, MaskRule, Palette, PictureDecoder, PictureTexture, art, stage, validate_art,
};
use wgpu::util::DeviceExt;

use crate::rings::{self, LUT_SIDE, Pass};
use crate::sin1024::SIN1024;
use crate::timeline::{BarsState, Scene};
use crate::troll::{self, Picture};
use crate::{bars, wipe};

/// The reference frame, 320 × 240 units (a 320×200 row is 1.2 units).
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;

/// The uniform block's `vec4<f32>` slots (see `techno.wgsl`'s `U`).
const VIEW: usize = 0;
const TROLL_VIEW: usize = 1;
const MISC: usize = 2;
const RINGS_A: usize = 3;
const RINGS_B: usize = 4;
const LO: usize = 5;
const HI: usize = 13;
const WIPE_CLEARED: usize = 21;
const WIPE_ZERO: usize = 22;
const WIPE_PAGE: usize = 23;
const BARS_MISC: usize = 24;
const BARS_PRESENT: usize = 25;
const BAR_COLOURS: usize = 26;
const AXES: usize = 31;
const CORNERS: usize = 39;
const TROLL: usize = 127;
const SIZE: usize = 128;
const SLOTS: usize = 129;

/// The troll picture's size; smooth decodes it at that size (sharp-pixels
/// spec §4.3).
const PICTURE: (u32, u32) = (troll::WIDTH as u32, troll::HEIGHT as u32);

/// Classic's nudge off cell-boundary ties: some output pixel centres land
/// exactly on a cell boundary (180×320 is 40/27 rows a pixel), where f32
/// rounding would pick the cell differently per GPU.
const TIE_BIAS: f64 = 1.0 / 256.0;

/// `shader` with the WGSL constants `techno.wgsl` and PANICEND's shader
/// share prepended: the troll picture's size `TROLL_SIZE`, its painting's
/// columns and rows `PAINTED_LO`..`PAINTED_HI` (`PAINTED_SIZE`) and, in the
/// troll's units (x, 0.6·row), the painting's box `PAINTED_CENTRE` ±
/// `PAINTED_HALF`, and classic's `TIE_BIAS`.
pub fn with_wgsl(shader: &str) -> String {
    let v2 = |x: f64, y: f64| format!("vec2<f32>({x:?}, {y:?})");
    let (w, h) = (troll::WIDTH as f64, troll::HEIGHT as f64);
    let left = troll::PAINTED.0 as f64;
    let half = troll::FIT_W / 2.0;
    format!(
        "const TROLL_SIZE: vec2<f32> = {};\n\
         const PAINTED_LO: vec2<f32> = {};\n\
         const PAINTED_HI: vec2<f32> = {};\n\
         const PAINTED_SIZE: vec2<f32> = {};\n\
         const PAINTED_CENTRE: vec2<f32> = {};\n\
         const PAINTED_HALF: vec2<f32> = {};\n\
         const TIE_BIAS: f32 = {TIE_BIAS:?};\n{shader}",
        v2(w, h),
        v2(left, 0.0),
        v2(left + troll::FIT_W, h),
        v2(troll::FIT_W, h),
        v2(left + half, REF_H / 2.0),
        v2(half, REF_H / 2.0),
    )
}

/// The scene codes of `misc.x`.
const BLACK: f32 = 0.0;
const RINGS: f32 = 1.0;
const WIPE: f32 = 2.0;
const BARS: f32 = 3.0;
const TROLL_SCENE: f32 = 4.0;

type Uniforms = [[f32; 4]; SLOTS];

fn transform(frame: &Framing, fit_w: f64, cx: f64) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(fit_w, REF_H);
    [
        (ew / f64::from(frame.width)) as f32,
        (eh / f64::from(frame.height)) as f32,
        (cx - ew / 2.0) as f32,
        (REF_H / 2.0 - eh / 2.0) as f32,
    ]
}

/// `[kx, ky, cx, cy]`: an output pixel position (pixels, y down) to
/// reference units `(x, 1.2·row)`, `ref = p · k + c`, through
/// `fit_inside(320, 240)` centred on (160, 120).
pub fn view_transform(frame: &Framing) -> [f32; 4] {
    transform(frame, REF_W, REF_W / 2.0)
}

/// The same for the troll, through `fit_inside(233, 240)`: units
/// `(x, 0.6·row)` of the 320×400 picture. It is centred on x 160, as the
/// original, wherever the output's width still covers the painted columns;
/// a narrower output slides toward their centre, 160.5, which 9:16 reaches
/// (the painted columns span the width exactly).
pub fn troll_transform(frame: &Framing) -> [f32; 4] {
    let (ew, _) = frame.fit_inside(troll::FIT_W, REF_H);
    let left = troll::PAINTED.0 as f64;
    let right = left + troll::FIT_W;
    let cx = (REF_W / 2.0).max(right - ew / 2.0).min(left + ew / 2.0);
    transform(frame, troll::FIT_W, cx)
}

fn rgb(c: [f32; 3]) -> [f32; 4] {
    [c[0], c[1], c[2], 0.0]
}

/// The uniform block for `scene`.
fn uniforms(scene: &Scene, frame: &Framing, style: Style, is_art: bool, scale: u32) -> Uniforms {
    let mut u: Uniforms = [[0.0; 4]; SLOTS];
    let view = view_transform(frame);
    let tview = troll_transform(frame);
    u[VIEW] = view;
    u[TROLL_VIEW] = tview;
    let classic = if style == Style::Classic { 1.0 } else { 0.0 };
    let (w, h) = (frame.width as f32, frame.height as f32);
    // Whether the wipes are laid out on the frame's side.
    let mut turned = false;
    let code = match scene {
        Scene::Black => BLACK,
        Scene::Rings(p) => {
            u[RINGS_A] = [p.scrn[0], p.scrn[1], p.over[0], p.over[1]].map(|v| v as f32);
            u[RINGS_B] = [p.wobble as f32, p.power as f32, p.shift as f32, 0.0];
            for e in 0..8 {
                u[LO + e] = rgb(p.lo[e]);
                u[HI + e] = rgb(p.hi[e]);
            }
            RINGS
        }
        Scene::Wipe(wp) => {
            turned = StripLayout::of(frame, style).turned;
            u[WIPE_CLEARED] = wp.cleared.map(|z| (z / 200.0) as f32);
            let (zero, page) = wipe::colours(wp.flash, style);
            u[WIPE_ZERO] = rgb(zero);
            u[WIPE_PAGE] = rgb(page);
            WIPE
        }
        Scene::Bars(b) => {
            bars_uniforms(&mut u, b, view, w);
            BARS
        }
        Scene::Troll { slide, fade } => {
            let out_right = w * tview[0] + tview[2];
            // The picture's x 0 at rest is unit 0.
            // `w`: the texture level for picture rows per output pixel. Rows
            // are the denser axis of a 320×400 picture under the isotropic
            // fit (0.6 units a row against 1 a column), so this is the
            // hand-over's "denser axis" (sharp-pixels spec §2.3, §4) without
            // a `max`.
            let lod = if style == Style::Classic {
                0.0
            } else {
                (scale as f32 * tview[1] / 0.6).log2().max(0.0)
            };
            let slide = *slide as f32 * out_right;
            // The stage's light, by how much of the painting has entered.
            let shown = troll::stage_shown(
                troll::PAINTED.0 as f64 + f64::from(slide),
                f64::from(out_right),
            );
            u[TROLL] = [slide, *fade as f32, shown as f32, lod];
            TROLL_SCENE
        }
    };
    let second = matches!(scene, Scene::Rings(p) if p.pass == Pass::Second);
    u[MISC] = [
        code,
        classic,
        if second { 1.0 } else { 0.0 },
        if is_art { 1.0 } else { 0.0 },
    ];
    u[SIZE] = [w, h, if turned { 1.0 } else { 0.0 }, 0.0];
    u
}

fn bars_uniforms(u: &mut Uniforms, b: &BarsState, view: [f32; 4], w: f32) {
    let width = w * view[0];
    let out_left = view[2];
    let shift = b.scroll as f32 * width;
    u[BARS_MISC] = [shift, out_left + shift, 0.0, 0.0];
    for n in 0..5 {
        u[BAR_COLOURS + n] = rgb(bars::colour(b.block, n as u32));
    }
    for (i, layer) in b.layers.iter().enumerate() {
        let Some(l) = layer else { continue };
        u[BARS_PRESENT][i] = 1.0;
        u[AXES + 2 * i] = [l.centre[0], l.centre[1], l.h[0], l.h[1]];
        u[AXES + 2 * i + 1] = [l.v[0], l.v[1], 0.0, 0.0];
        for (q, quad) in l.corners.iter().enumerate() {
            let at = CORNERS + 22 * i + 2 * q;
            u[at] = [quad[0][0], quad[0][1], quad[1][0], quad[1][1]];
            u[at + 1] = [quad[2][0], quad[2][1], quad[3][0], quad[3][1]];
        }
    }
}

/// Smooth's troll on the GPU, as TECHNO and PANICEND draw it: the painting
/// decoded through `srr-picture` from its indices with the border filled
/// ([`troll::painted_indices`]), re-run whenever the palette's key changes,
/// or replacement art, which has no palette; its stage ([`troll::stage`]);
/// and their samplers.
pub struct SmoothTroll<K> {
    decoder: PictureDecoder,
    /// The decoder's input.
    index: wgpu::TextureView,
    texture: PictureTexture,
    /// The key `texture` was decoded under; `None` for art.
    key: Option<K>,
    runs: u32,
    sampler: wgpu::Sampler,
    stage: wgpu::TextureView,
    stage_sampler: wgpu::Sampler,
}

impl<K: Copy + PartialEq> SmoothTroll<K> {
    /// The troll of `picture` as `art`, or decoded under `palette`, the
    /// palette of `key`.
    pub fn new(
        gpu: &Gpu,
        picture: &Picture,
        art: Option<&ArtImage>,
        key: K,
        palette: &Palette,
    ) -> SmoothTroll<K> {
        let index = upload_u8(
            gpu,
            "troll painted",
            troll::WIDTH as u32,
            troll::HEIGHT as u32,
            &troll::painted_indices(picture),
        );
        let decoder = PictureDecoder::new(gpu);
        let (texture, key) = match art {
            Some(image) => (PictureTexture::from_levels(gpu, &image.levels()), None),
            None => (PictureTexture::new(gpu, PICTURE), Some(key)),
        };
        let mut out = SmoothTroll {
            decoder,
            index,
            texture,
            key,
            runs: 0,
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("troll"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
            stage: troll::stage(picture).upload(gpu, "troll stage"),
            stage_sampler: stage::sampler(gpu, "troll stage"),
        };
        if out.key.is_some() {
            let mut enc = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("troll decode"),
                });
            out.decode(gpu, &mut enc, palette);
            gpu.queue.submit([enc.finish()]);
        }
        out
    }

    /// Decodes the painting again under `palette()` when `key` is not the
    /// key it shows; art never changes.
    pub fn ensure(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        key: K,
        palette: impl FnOnce() -> Palette,
    ) {
        if self.key.is_some_and(|shown| shown != key) {
            self.decode(gpu, enc, &palette());
            self.key = Some(key);
        }
    }

    fn decode(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, palette: &Palette) {
        let input = Input {
            index: &self.index,
            size: PICTURE,
            mask: MaskRule::None,
            cutout: false,
        };
        self.decoder.run(gpu, enc, &input, palette, &self.texture);
        self.runs += 1;
    }

    /// Whether the troll is replacement art.
    pub fn is_art(&self) -> bool {
        self.key.is_none()
    }

    /// How many times the painting has been decoded.
    pub fn runs(&self) -> u32 {
        self.runs
    }

    /// The troll's texels per picture pixel: 1, or the art's multiple.
    pub fn scale(&self) -> u32 {
        self.texture.scale()
    }

    /// The bindings a shader reads the troll through: the texture and its
    /// sampler, then the stage and its sampler.
    pub fn resources(&self) -> [wgpu::BindingResource<'_>; 4] {
        [
            wgpu::BindingResource::TextureView(self.texture.view()),
            wgpu::BindingResource::Sampler(&self.sampler),
            wgpu::BindingResource::TextureView(&self.stage),
            wgpu::BindingResource::Sampler(&self.stage_sampler),
        ]
    }
}

/// The troll's replacement art, checked as the troll's slot allows.
///
/// # Panics
///
/// If `png` is not a valid troll replacement.
pub fn troll_art(png: &[u8]) -> ArtImage {
    validate_art(png, PICTURE, false, art::allowed_scales("troll"))
        .unwrap_or_else(|e| panic!("the troll's replacement art is unusable: {e:#}"))
}

/// The pass: its pipeline, uniform buffer, tables and textures.
pub struct TechnoPass {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    /// Smooth's troll, keyed by the flash's 6-bit offset.
    troll: SmoothTroll<f32>,
    palette: [[u8; 3]; 256],
}

impl TechnoPass {
    /// Builds the pipeline and uploads the lookup, the troll's indices,
    /// smooth's troll and `SIN1024` with the troll's palette. Smooth's troll
    /// is the bundled replacement art (`assets/art/troll.png`) when there is
    /// one.
    pub fn new(gpu: &Gpu, picture: &Picture) -> TechnoPass {
        TechnoPass::with_art(gpu, picture, art::lookup("troll"))
    }

    /// The same with smooth's troll from the replacement-art PNG `art`, or
    /// decoded from the picture's indices when `None`.
    ///
    /// # Panics
    ///
    /// If `art` is not a valid troll replacement.
    pub fn with_art(gpu: &Gpu, picture: &Picture, art: Option<&[u8]>) -> TechnoPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("techno"),
            source: wgpu::ShaderSource::Wgsl(
                srgb::with_wgsl(&srr_picture::with_wgsl(&with_wgsl(&format!(
                    "{FULLSCREEN_VS}\nconst LUT_SIDE: i32 = {LUT_SIDE};\n{}",
                    include_str!("techno.wgsl")
                ))))
                .into(),
            ),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("techno params"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut tables: Vec<i32> = SIN1024.iter().map(|&v| i32::from(v)).collect();
        for c in &picture.palette {
            tables.extend([i32::from(c[0]), i32::from(c[1]), i32::from(c[2]), 0]);
        }
        let tables_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("techno tables"),
            contents: bytemuck::cast_slice(&tables),
            usage: wgpu::BufferUsages::STORAGE,
        });
        let lut = upload_u8(gpu, "techno d² lookup", LUT_SIDE, LUT_SIDE, &rings::lut());
        let troll_pic = upload_u8(
            gpu,
            "techno TROLL.UP",
            troll::WIDTH as u32,
            troll::HEIGHT as u32,
            &picture.pixels,
        );
        let art = art.map(troll_art);
        let troll = SmoothTroll::new(
            gpu,
            picture,
            art.as_ref(),
            0.0,
            &Palette::from_6bit(&picture.palette),
        );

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
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Uint,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("techno"),
            entries: &[
                entry(0, buffer(wgpu::BufferBindingType::Uniform)),
                entry(
                    1,
                    buffer(wgpu::BufferBindingType::Storage { read_only: true }),
                ),
                entry(2, texture),
                entry(3, texture),
                entry(
                    4,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    5,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(
                    6,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    7,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let [troll_tex, troll_sampler, stage_tex, stage_sampler] = troll.resources();
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("techno"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: tables_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&lut),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&troll_pic),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: troll_tex,
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: troll_sampler,
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: stage_tex,
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: stage_sampler,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("techno"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("techno"),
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
        TechnoPass {
            pipeline,
            bind_group,
            params,
            troll,
            palette: picture.palette,
        }
    }

    /// How many times smooth's troll has been decoded.
    pub fn runs(&self) -> u32 {
        self.troll.runs()
    }

    /// Draws `scene` over the whole of `target.view` (single-sample).
    ///
    /// The uniforms are written with `queue.write_buffer`, so draw at most
    /// once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        scene: &Scene,
        frame: &Framing,
        style: Style,
    ) {
        if let (Style::Smooth, Scene::Troll { fade, .. }) = (style, scene) {
            let key = *fade as f32;
            let palette = &self.palette;
            // The flash is a 6-bit offset on every palette entry.
            self.troll.ensure(gpu, enc, key, || {
                Palette::from_6bit_f32(&palette.map(|c| c.map(|v| (f32::from(v) + key).min(63.0))))
            });
        }
        let u = uniforms(scene, frame, style, self.troll.is_art(), self.troll.scale());
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("techno"),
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

/// A `w`×`h` `R8Uint` texture of `data`, row-major.
fn upload_u8(gpu: &Gpu, label: &str, w: u32, h: u32, data: &[u8]) -> wgpu::TextureView {
    assert_eq!(data.len(), (w * h) as usize, "{label}");
    let texture = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        data,
    );
    texture.create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    fn apply(k: [f32; 4], px: f32, py: f32) -> (f32, f32) {
        (px * k[0] + k[2], py * k[1] + k[3])
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn the_view_is_the_4_3_frame_centred() {
        let k = view_transform(&frame(1600, 1200));
        assert_eq!(apply(k, 0.0, 0.0), (0.0, 0.0));
        let (x, y) = apply(k, 1600.0, 1200.0);
        assert!(near(x, 320.0) && near(y, 240.0));
        // 16:9 gains the sides, 9:16 rows −137 to 337.
        let (l, _) = apply(view_transform(&frame(320, 180)), 0.0, 0.0);
        assert!(near(l, 160.0 - 240.0 * 16.0 / 9.0 / 2.0));
        let tall = view_transform(&frame(180, 320));
        let (x0, top) = apply(tall, 0.0, 0.0);
        let (x1, bottom) = apply(tall, 180.0, 320.0);
        assert!(near(x0, 0.0) && near(x1, 320.0));
        assert!((top / 1.2 + 137.0).abs() < 0.3, "{}", top / 1.2);
        assert!((bottom / 1.2 - 337.0).abs() < 0.3, "{}", bottom / 1.2);
        assert!(near((top + bottom) / 2.0, 120.0));
    }

    /// Spec §4.1: in 9:16 the troll's painted columns, 44–276 (units
    /// [44, 277), centred on 160.5), span the width, 180/233 output pixels a
    /// unit: 320/233 ≈ 1.3734 × the 4:3 fit's 180/320. In 16:9 it keeps the
    /// height fit, 0.75, centred on 160.
    #[test]
    fn the_troll_fits_its_painted_columns() {
        let tall = troll_transform(&frame(180, 320));
        assert!(near(1.0 / tall[0], 180.0 / 233.0));
        assert!(near(1.0 / tall[1], 180.0 / 233.0));
        let ratio = (1.0 / tall[0]) / (180.0 / 320.0);
        assert!((ratio - 320.0 / 233.0).abs() < 1e-4 && (ratio - 1.3734).abs() < 1e-4);
        let (l, top) = apply(tall, 0.0, 0.0);
        let (r, bottom) = apply(tall, 180.0, 320.0);
        assert!(near(l, 44.0) && near(r, 277.0), "{l} {r}");
        assert!(near((top + bottom) / 2.0, 120.0));
        let wide = troll_transform(&frame(320, 180));
        assert!(near(1.0 / wide[0], 0.75) && near(1.0 / wide[1], 0.75));
        assert_eq!(
            troll_transform(&frame(320, 180)),
            view_transform(&frame(320, 180))
        );
    }

    #[test]
    fn the_uniforms_carry_the_scene() {
        let t = crate::timeline::Timeline::new().unwrap();
        let f = frame(320, 240);
        let u = uniforms(&t.at(3395.0, Style::Classic), &f, Style::Classic, false, 1);
        assert_eq!(u[MISC][0], BARS);
        assert_eq!(u[BARS_MISC][..2], [280.0, 280.0]);
        assert_eq!(u[BAR_COLOURS + 4][..3], bars::colour(t_block(&t), 4));
        let u = uniforms(&t.at(1000.0, Style::Classic), &f, Style::Classic, false, 1);
        assert_eq!((u[MISC][0], u[MISC][2]), (RINGS, 1.0));
        assert_eq!(u[RINGS_A], [116.0, 53.0, 223.0, 91.0]);
        let u = uniforms(&t.at(3505.0, Style::Classic), &f, Style::Classic, false, 1);
        assert_eq!(u[TROLL], [5.0, 24.0, 1.0, 0.0]);
    }

    /// The wipes are laid out on the frame's side in a portrait smooth
    /// frame only (`StripLayout`), and no other scene is.
    #[test]
    fn the_wipes_take_the_strip_layout() {
        let t = crate::timeline::Timeline::new().unwrap();
        let turned = |tick: f64, w: u32, h: u32, style: Style| {
            let u = uniforms(&t.at(tick, style), &frame(w, h), style, false, 1);
            assert_eq!(u[SIZE][..2], [w as f32, h as f32]);
            u[SIZE][2]
        };
        assert_eq!(turned(1320.0, 180, 320, Style::Smooth), 1.0);
        assert_eq!(turned(1320.0, 180, 320, Style::Classic), 0.0);
        for (w, h) in [(320, 180), (320, 240), (240, 240)] {
            assert_eq!(turned(1320.0, w, h, Style::Smooth), 0.0, "{w}x{h}");
        }
        for tick in [1000.0, 1480.0, 3600.0] {
            assert_eq!(turned(tick, 180, 320, Style::Smooth), 0.0, "tick {tick}");
        }
    }

    fn t_block(t: &crate::timeline::Timeline) -> f64 {
        match t.at(3395.0, Style::Classic) {
            Scene::Bars(b) => b.block,
            _ => unreachable!(),
        }
    }
}
