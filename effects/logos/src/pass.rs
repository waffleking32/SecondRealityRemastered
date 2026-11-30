//! The three parts' GPU side (spec §4.1, §4.2, §4.6): one full-screen pass,
//! drawn single-sample into the target's resolved `view`, with a mode branch
//! (picture or jelly).
//!
//! Its resources: a uniform block written per draw; a storage buffer with the
//! 256-entry 6-bit palette (classic BEGLOGO/ENDLOGO: the tick's DAC, written
//! per draw; smooth and JPLOGO: the picture's own, written once and faded in
//! the shader); the picture's `R8Uint` indices (320×400, or JPLOGO's 185×400
//! strip); for JPLOGO classic's doit ticks the 560 row entries −160..399,
//! written per draw; JPLOGO smooth's ambient backdrop (ruling JL-M2,
//! [`crate::backdrop`]) with its linear sampler; and BEGLOGO's and JPLOGO's
//! smooth picture ([`SmoothPicture`]). ENDLOGO's pass is classic only: smooth
//! ENDLOGO draws the nuts ([`crate::nuts_pass`], ruling R7-E1).
//!
//! The transforms follow TECHNO's (`effects/techno/src/pass.rs`
//! `view_transform`, `troll_transform`).

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};
use srr_picture::{Input, MaskRule, Palette as PicPalette, PictureDecoder, PictureTexture, art};

use crate::backdrop;
use crate::fade::{self, Kind as FadeKind, Part};
use crate::jelly::{ROW_MIN, ROWS};
use crate::picture::{self, HEIGHT, Picture, STRIP_BORDER, WIDTH};
use crate::timeline::{JellyState, Kind, LogoState, PictureFade};

/// The reference screen, 320 × 240 units (a 320×400 row is 0.6 units).
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;
/// One 320×400 row in units.
const ROW_UNITS: f64 = 0.6;
/// ENDLOGO's painted columns 12–305: units [12, 306), fitted 294 wide.
const END_PAINTED: (f64, f64) = (12.0, 306.0);
/// JPLOGO's fit: 240 × 240 units, enough for the widest jelly (224).
const JP_FIT: f64 = 240.0;

/// The uniform block's `vec4<f32>` slots (see `logos.wgsl`'s `U`).
const VIEW: usize = 0;
const MISC: usize = 1;
const FADE: usize = 2;
const JELLY: usize = 3;
const SIZE: usize = 4;
const BORDER: usize = 5;
const SLOTS: usize = 6;

/// `misc.x`: the mode.
const PICTURE: f32 = 0.0;
const JELLY_MODE: f32 = 1.0;
/// `misc.w` in jelly classic: the entry (analytic rows) or the row table.
const ENTRY: f32 = 0.0;
const TABLE: f32 = 1.0;

/// The fade key of the Held picture the constructor decoded: (Held, 128).
const HELD_KEY: (u32, f32) = (2, 128.0);

type Uniforms = [[f32; 4]; SLOTS];

fn fit(frame: &Framing, fit_w: f64, fit_h: f64) -> (f64, f64) {
    frame.fit_inside(fit_w, fit_h)
}

/// JPLOGO's frame in units: its fitted extent `(ew, eh)` and the unit at the
/// output's top edge (spec §4.1).
///
/// - Classic: the output's bottom edge is unit 240 (row 400, the floor;
///   ruling JL2).
/// - Smooth (review round 3): the picture at rest, units 0–240, is centred
///   between the top and bottom edges. In a frame no taller than it is wide
///   the fit is 240 units tall and the two are the same frame; in a portrait
///   frame the floor is mid-frame, as much stage below it as above the
///   settled picture.
fn jp_frame(frame: &Framing, style: Style) -> (f64, f64, f64) {
    let (ew, eh) = fit(frame, JP_FIT, JP_FIT);
    let top = match style {
        Style::Classic => REF_H - eh,
        Style::Smooth => REF_H / 2.0 - eh / 2.0,
    };
    (ew, eh, top)
}

/// `[kx, ky, cx, cy]`: an output pixel position (pixels, y down) to units
/// `(x, 0.6·row)` of the 320×400 screen, `units = p·k + c` (spec §4.1):
///
/// - BEGLOGO: `fit_inside(320, 240)` centred on (160, 120);
/// - ENDLOGO: `fit_inside(294, 240)` over the painted columns 12–305,
///   centred on x 160 where the output covers them and sliding toward their
///   centre 159 where it does not (TECHNO's `troll_transform`), y centred;
/// - JPLOGO: `fit_inside(240, 240)` centred on x 160; vertically
///   [`jp_frame`]: classic's bottom edge at the floor, smooth's settled
///   picture centred.
///
/// Only JPLOGO's depends on `style`.
pub fn transform(kind: Kind, frame: &Framing, style: Style) -> [f32; 4] {
    let (fit_w, fit_h) = match kind {
        Kind::Beg => (REF_W, REF_H),
        Kind::End => (END_PAINTED.1 - END_PAINTED.0, REF_H),
        Kind::Jp => (JP_FIT, JP_FIT),
    };
    let (ew, eh) = fit(frame, fit_w, fit_h);
    let cx = match kind {
        Kind::End => {
            let (left, right) = END_PAINTED;
            (REF_W / 2.0).max(right - ew / 2.0).min(left + ew / 2.0)
        }
        _ => REF_W / 2.0,
    };
    let top = match kind {
        Kind::Jp => jp_frame(frame, style).2,
        _ => REF_H / 2.0 - eh / 2.0,
    };
    [
        (ew / f64::from(frame.width)) as f32,
        (eh / f64::from(frame.height)) as f32,
        (cx - ew / 2.0) as f32,
        top as f32,
    ]
}

/// JPLOGO's entry scale `k = max(1, rows / 400)`, `rows` the rows from the
/// output's top edge down to the floor (ruling JL3): the falling picture
/// starts just above the output and lands on the floor at tick 83 in every
/// shape. Classic's floor is the bottom edge, so `rows` is the output's
/// height in rows; smooth's centred frame has `(height + 400) / 2`.
pub fn entry_scale(frame: &Framing, style: Style) -> f64 {
    let (_, _, top) = jp_frame(frame, style);
    ((REF_H - top) / ROW_UNITS / HEIGHT as f64).max(1.0)
}

fn fade_code(kind: FadeKind) -> f32 {
    match kind {
        FadeKind::White => 0.0,
        FadeKind::In => 1.0,
        FadeKind::Held => 2.0,
        FadeKind::Out => 3.0,
        FadeKind::Black => 4.0,
    }
}

/// What `uniforms` needs beyond the state: the picture's own palette and
/// background, and whether the smooth picture is hand-made art.
struct Look<'a> {
    background: u8,
    palette: &'a [[u8; 3]; 256],
    is_art: bool,
    /// The smooth picture's scale (1: its own pixels; more for art).
    scale: u32,
}

/// A 6-bit palette entry in linear light.
fn linear(e: [f32; 3]) -> [f32; 3] {
    e.map(|v| srgb::decode((v / 63.0).clamp(0.0, 1.0)))
}

/// The uniform block for `state`.
fn uniforms(
    kind: Kind,
    state: &LogoState<'_>,
    frame: &Framing,
    style: Style,
    look: &Look<'_>,
) -> Uniforms {
    let mut u: Uniforms = [[0.0; 4]; SLOTS];
    u[VIEW] = transform(kind, frame, style);
    // Picture rows per output pixel, times the texture's scale. Rows are the
    // denser axis of a 320×400 picture under the isotropic fit (0.6 units a
    // row against 1 a column), so this is the hand-over's "denser axis"
    // (sharp-pixels spec §2.3, §4) without a `max`.
    let lod = (f64::from(look.scale) * f64::from(u[VIEW][1]) / ROW_UNITS)
        .log2()
        .max(0.0) as f32;
    let bg = look.palette[usize::from(look.background)].map(f32::from);
    let mut art_fade = (0.0, 1.0);
    let (mode, classic, phase) = match state {
        LogoState::Picture { fade } => match fade {
            PictureFade::Classic(_) => (PICTURE, 1.0, 0.0),
            PictureFade::Smooth(f) => {
                let faded = bg.map(|v| fade::apply(f.kind, f.c, f64::from(v)) as f32);
                let [r, g, b] = linear(faded);
                u[FADE] = [r, g, b, 0.0];
                if look.is_art {
                    art_fade = fade::art_fade(f.kind, f.c);
                }
                (PICTURE, 0.0, 0.0)
            }
        },
        LogoState::Jelly { jelly } => {
            let k = entry_scale(frame, style);
            match jelly {
                JellyState::Entry { s } => {
                    let off = crate::jelly::scaled_offset(*s, k);
                    u[JELLY] = [0.0, 0.0, off as f32, 0.0];
                    (JELLY_MODE, 1.0, ENTRY)
                }
                JellyState::Rows(_) => (JELLY_MODE, 1.0, TABLE),
                JellyState::Smooth(sm) => {
                    // The entry's offset moves the whole (rest) jelly up by
                    // s·k rows; xsc follows the spring's height.
                    let off = sm.s * k;
                    let xsc = (f64::from(HEIGHT as i32) - (sm.y2 - sm.y1)) / 8.0;
                    u[JELLY] = [
                        (sm.y1 - off) as f32,
                        (sm.y2 - off) as f32,
                        off as f32,
                        xsc as f32,
                    ];
                    (JELLY_MODE, 0.0, 0.0)
                }
            }
        }
    };
    u[FADE][3] = lod;
    u[MISC] = [mode, classic, f32::from(look.background), phase];
    u[SIZE] = [
        frame.width as f32,
        frame.height as f32,
        art_fade.0 as f32,
        art_fade.1 as f32,
    ];
    if kind == Kind::Jp {
        let [r, g, b] = linear(look.palette[usize::from(STRIP_BORDER)].map(f32::from));
        u[BORDER] = [r, g, b, 0.0];
    }
    u
}

/// The palette buffer's layout: one `vec4<u32>` an entry.
type Palette = [[u32; 4]; 256];

fn palette_entries(out: &mut Palette, palette: &[[u8; 3]; 256]) {
    for (o, c) in out.iter_mut().zip(palette) {
        *o = [u32::from(c[0]), u32::from(c[1]), u32::from(c[2]), 0];
    }
}

/// BEGLOGO's and JPLOGO's smooth picture: the whole 320×400 painting through
/// the enhancer, decoded at its own size, or hand-made art.
struct SmoothPicture {
    enhancer: PictureDecoder,
    picture: PictureTexture,
    /// The whole picture's indices, the enhancer's input.
    index_view: wgpu::TextureView,
    /// The fade `picture` was last built under: (kind code, c).
    last_fade: Option<(u32, f32)>,
    is_art: bool,
}

/// The pass: its pipeline, uniform buffer, buffers and texture.
pub struct LogoPass {
    kind: Kind,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    palette: wgpu::Buffer,
    rows: wgpu::Buffer,
    /// The picture's own palette (smooth; JPLOGO always).
    own_palette: Palette,
    /// Whether `palette` holds `own_palette` (it is rewritten only after a
    /// classic picture draw has replaced it with a DAC).
    palette_is_own: bool,
    /// Per-draw scratch: classic's DAC and JPLOGO classic's row entries.
    dac: Palette,
    row_entries: Vec<[i32; 2]>,
    background: u8,
    /// The whole 320×400 picture (the enhancer's, for BEGLOGO and JPLOGO; its
    /// palette is the strip's for JPLOGO).
    whole: Picture,
    /// The smooth picture; none for ENDLOGO.
    smooth: Option<SmoothPicture>,
    runs: u32,
}

impl LogoPass {
    /// Builds the pipeline and uploads `picture` (the part's 320×400
    /// picture, or JPLOGO's 185×400 strip) as an `R8Uint` texture. For
    /// JPLOGO the smooth picture is the whole painting
    /// ([`picture::jplogo`], loaded here), decoded once; BEGLOGO's is
    /// `picture` itself; ENDLOGO has none (it binds a 1×1 stand-in it never
    /// reads, and draws in classic only).
    pub fn new(gpu: &Gpu, kind: Kind, picture: &Picture) -> LogoPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("logos"),
            source: wgpu::ShaderSource::Wgsl(
                srgb::with_wgsl(&srr_picture::with_wgsl(include_str!("logos.wgsl"))).into(),
            ),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("logos params"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut own_palette: Palette = [[0; 4]; 256];
        palette_entries(&mut own_palette, &picture.palette);
        let palette = storage(gpu, "logos palette", bytemuck::cast_slice(&own_palette));
        let rows = storage(
            gpu,
            "logos rows",
            bytemuck::cast_slice(&vec![[-1i32, 0]; ROWS]),
        );
        let view = index_texture(gpu, "logos picture", picture);
        // JPLOGO's backdrop; the pictures bind a 1×1 stand-in they never read.
        let (bw, bh, brgba) = match kind {
            Kind::Jp => {
                let b = backdrop::build(picture);
                (b.width as u32, b.height as u32, b.rgba)
            }
            _ => (1, 1, vec![0; 4]),
        };
        let bsize = wgpu::Extent3d {
            width: bw,
            height: bh,
            depth_or_array_layers: 1,
        };
        let backdrop_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("logos backdrop"),
            size: bsize,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &backdrop_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &brgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(4 * bw),
                rows_per_image: Some(bh),
            },
            bsize,
        );
        let backdrop_view = backdrop_texture.create_view(&Default::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("logos backdrop"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let picture_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("logos picture"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        // The smooth picture: the whole 320×400 painting through the
        // enhancer (hand-made art instead, when there is some).
        let size = (WIDTH as u32, HEIGHT as u32);
        let mut runs = 0;
        let (whole, smooth) = match kind {
            Kind::Beg | Kind::Jp => {
                let (name, whole) = match kind {
                    Kind::Jp => (
                        "jplogo",
                        picture::jplogo().expect("JPLOGO's painting is embedded and decodes"),
                    ),
                    _ => ("beglogo", picture.clone()),
                };
                let index_view = index_texture(gpu, &format!("logos {name} whole"), &whole);
                let enhancer = PictureDecoder::new(gpu);
                let (enhanced, is_art) = match art::lookup(name) {
                    Some(png) => (
                        PictureTexture::from_art(gpu, png, size, false, art::allowed_scales(name)).unwrap_or_else(|e| {
                            panic!(
                                "assets/art/{name}.png (bundled replacement art) is unusable: {e:#}"
                            )
                        }),
                        true,
                    ),
                    None => {
                        let enhanced = PictureTexture::new(gpu, size);
                        let mut enc =
                            device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                                label: Some("logos decode"),
                            });
                        enhancer.run(
                            gpu,
                            &mut enc,
                            &Input {
                                index: &index_view,
                                size,
                                mask: MaskRule::None,
                                cutout: false,
                            },
                            &PicPalette::from_6bit(&whole.palette),
                            &enhanced,
                        );
                        gpu.queue.submit([enc.finish()]);
                        runs += 1;
                        (enhanced, false)
                    }
                };
                let smooth = SmoothPicture {
                    enhancer,
                    picture: enhanced,
                    index_view,
                    last_fade: Some(HELD_KEY),
                    is_art,
                };
                (whole, Some(smooth))
            }
            Kind::End => (picture.clone(), None),
        };
        // ENDLOGO binds a 1×1 stand-in for the smooth picture.
        let stand_in;
        let smooth_view = match &smooth {
            Some(s) => s.picture.view(),
            None => {
                stand_in = PictureTexture::new(gpu, (1, 1));
                stand_in.view()
            }
        };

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
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("logos"),
            entries: &[
                entry(0, buffer(wgpu::BufferBindingType::Uniform)),
                entry(1, buffer(read_only)),
                entry(2, buffer(read_only)),
                entry(
                    3,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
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
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("logos"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: palette.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: rows.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&backdrop_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(smooth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(&picture_sampler),
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("logos"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("logos"),
            layout: Some(&pipeline_layout),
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
        LogoPass {
            kind,
            pipeline,
            bind_group,
            params,
            palette,
            rows,
            own_palette,
            palette_is_own: true,
            dac: [[0; 4]; 256],
            row_entries: Vec::with_capacity(ROWS),
            background: picture.background,
            whole,
            smooth,
            runs,
        }
    }

    /// How many times the picture enhancer has run (construction included).
    pub fn runs(&self) -> u32 {
        self.runs
    }

    /// Draws `state` over the whole of `target.view` (single-sample).
    /// `style` names the look `state` was taken in.
    ///
    /// The uniforms, palette and rows are written with `queue.write_buffer`,
    /// so draw at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &LogoState<'_>,
        frame: &Framing,
        style: Style,
    ) {
        let classic = matches!(
            state,
            LogoState::Picture {
                fade: PictureFade::Classic(_)
            } | LogoState::Jelly {
                jelly: JellyState::Entry { .. } | JellyState::Rows(_)
            }
        );
        debug_assert_eq!(classic, style == Style::Classic, "state and style differ");
        match state {
            LogoState::Picture {
                fade: PictureFade::Classic(dac),
            } => {
                palette_entries(&mut self.dac, dac);
                gpu.queue
                    .write_buffer(&self.palette, 0, bytemuck::cast_slice(&self.dac));
                self.palette_is_own = false;
            }
            _ if !self.palette_is_own => {
                gpu.queue
                    .write_buffer(&self.palette, 0, bytemuck::cast_slice(&self.own_palette));
                self.palette_is_own = true;
            }
            _ => {}
        }
        if let LogoState::Jelly {
            jelly: JellyState::Rows(rows),
        } = state
        {
            self.row_entries.clear();
            self.row_entries
                .extend(rows.iter().map(|e| [i32::from(e[0]), i32::from(e[1])]));
            gpu.queue
                .write_buffer(&self.rows, 0, bytemuck::cast_slice(&self.row_entries));
        }
        if let (
            Style::Smooth,
            LogoState::Picture {
                fade: PictureFade::Smooth(f),
            },
        ) = (style, state)
        {
            let smooth = self
                .smooth
                .as_mut()
                .expect("ENDLOGO's pass draws in classic only (smooth ENDLOGO is the nuts)");
            let key = (fade_code(f.kind) as u32, f.c as f32);
            if !smooth.is_art && Some(key) != smooth.last_fade {
                // Only BEGLOGO's picture fades here: JPLOGO's state is the jelly.
                let pal = fade::smooth_palette(Part::Beg, &self.whole, *f);
                smooth.enhancer.run(
                    gpu,
                    enc,
                    &Input {
                        index: &smooth.index_view,
                        size: (WIDTH as u32, HEIGHT as u32),
                        mask: MaskRule::None,
                        cutout: false,
                    },
                    &PicPalette::from_6bit_f32(&pal),
                    &smooth.picture,
                );
                self.runs += 1;
            }
            smooth.last_fade = Some(key);
        }
        let look = Look {
            background: self.background,
            palette: &self.whole.palette,
            is_art: self.smooth.as_ref().is_some_and(|s| s.is_art),
            scale: self.smooth.as_ref().map_or(1, |s| s.picture.scale()),
        };
        let u = uniforms(self.kind, state, frame, style, &look);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("logos"),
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

/// `picture`'s indices as an `R8Uint` texture view.
fn index_texture(gpu: &Gpu, label: &str, picture: &Picture) -> wgpu::TextureView {
    let size = wgpu::Extent3d {
        width: picture.width as u32,
        height: picture.height as u32,
        depth_or_array_layers: 1,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &picture.pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    texture.create_view(&Default::default())
}

fn storage(gpu: &Gpu, label: &str, data: &[u8]) -> wgpu::Buffer {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: data.len() as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue.write_buffer(&buffer, 0, data);
    buffer
}

/// The table's first row, as the shader indexes it.
const _: () = assert!(ROW_MIN == -160 && ROWS == 560);
