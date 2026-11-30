//! The three parts' GPU side (spec §4.1, §4.2, §4.6): one full-screen pass,
//! drawn single-sample into the target's resolved `view`, with a mode branch
//! (picture or jelly).
//!
//! A pass draws one part in one style. Its resources: a uniform block written
//! per draw; a storage buffer with the 256-entry 6-bit palette (classic
//! BEGLOGO and ENDLOGO: the tick's DAC, written per draw; JPLOGO classic: the
//! strip's own, written once); the picture's `R8Uint` indices (320×400, or
//! JPLOGO's 185×400 strip); for JPLOGO classic's doit ticks the 560 row
//! entries −160..399, written per draw; JPLOGO smooth's ambient backdrop
//! ([`crate::backdrop`]) with its linear sampler; and BEGLOGO's and JPLOGO's
//! smooth picture ([`SmoothPicture`]). ENDLOGO's pass is classic only: smooth
//! ENDLOGO draws the nuts ([`crate::nuts_pass`]).
//!
//! The transforms follow TECHNO's (`effects/techno/src/pass.rs`
//! `view_transform`, `troll_transform`).

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};
use srr_picture::{
    Input, MaskRule, Palette as PicPalette, PictureDecoder, PictureTexture, art, stage,
};

use crate::backdrop;
use crate::fade::{self, FadeC, Kind as FadeKind};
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

type Uniforms = [[f32; 4]; SLOTS];

/// JPLOGO's frame in units: its fitted extent `(ew, eh)` and the unit at the
/// output's top edge (spec §4.1).
///
/// - Classic: the output's bottom edge is unit 240 (row 400, the floor), as
///   the original stands the picture on the screen's bottom.
/// - Smooth: the picture at rest, units 0–240, is centred
///   between the top and bottom edges. In a frame no taller than it is wide
///   the fit is 240 units tall and the two are the same frame; in a portrait
///   frame the floor is mid-frame, as much stage below it as above the
///   settled picture.
fn jp_frame(frame: &Framing, style: Style) -> (f64, f64, f64) {
    let (ew, eh) = frame.fit_inside(JP_FIT, JP_FIT);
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
    let (ew, eh) = frame.fit_inside(fit_w, fit_h);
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
/// output's top edge down to the floor: the falling picture
/// starts just above the output and lands on the floor at tick 83 in every
/// shape. Classic's floor is the bottom edge, so `rows` is the output's
/// height in rows; smooth's centred frame has `(height + 400) / 2`.
pub fn entry_scale(frame: &Framing, style: Style) -> f64 {
    let (_, _, top) = jp_frame(frame, style);
    ((REF_H - top) / ROW_UNITS / HEIGHT as f64).max(1.0)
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
    // row against 1 a column), so this is the footprint's larger axis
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
    /// The whole 320×400 painting (JPLOGO: with the strip's palette).
    whole: Picture,
    /// The whole picture's indices, the enhancer's input.
    index_view: wgpu::TextureView,
    /// The fade `picture` was last decoded under.
    last_fade: FadeC,
    is_art: bool,
}

impl SmoothPicture {
    /// Decodes `kind`'s whole painting (BEGLOGO's is `picture` itself), or
    /// loads its bundled art, under the held fade.
    fn new(gpu: &Gpu, kind: Kind, picture: &Picture) -> SmoothPicture {
        let (name, whole) = match kind {
            Kind::Jp => (
                "jplogo",
                picture::jplogo().expect("JPLOGO's painting is embedded and decodes"),
            ),
            _ => ("beglogo", picture.clone()),
        };
        let size = (WIDTH as u32, HEIGHT as u32);
        let art = art::lookup(name).map(|png| {
            PictureTexture::from_art(gpu, png, size, false, art::allowed_scales(name))
                .unwrap_or_else(|e| {
                    panic!("assets/art/{name}.png (bundled replacement art) is unusable: {e:#}")
                })
        });
        let smooth = SmoothPicture {
            enhancer: PictureDecoder::new(gpu),
            is_art: art.is_some(),
            picture: art.unwrap_or_else(|| PictureTexture::new(gpu, size)),
            index_view: index_texture(gpu, &format!("logos {name} whole"), &whole),
            whole,
            last_fade: FadeC {
                kind: FadeKind::Held,
                c: 128.0,
            },
        };
        if !smooth.is_art {
            let mut enc = gpu
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("logos decode"),
                });
            smooth.decode(gpu, &mut enc, &PicPalette::from_6bit(&smooth.whole.palette));
            gpu.queue.submit([enc.finish()]);
        }
        smooth
    }

    fn decode(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, palette: &PicPalette) {
        self.enhancer.run(
            gpu,
            enc,
            &Input {
                index: &self.index_view,
                size: (WIDTH as u32, HEIGHT as u32),
                mask: MaskRule::None,
                cutout: false,
            },
            palette,
            &self.picture,
        );
    }
}

/// The pass: its pipeline, uniform buffer, buffers and texture.
pub struct LogoPass {
    kind: Kind,
    style: Style,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    params: wgpu::Buffer,
    /// The picture's own palette; classic BEGLOGO and ENDLOGO write each
    /// tick's DAC over it.
    palette: wgpu::Buffer,
    rows: wgpu::Buffer,
    /// Per-draw scratch: classic's DAC and JPLOGO classic's row entries.
    dac: Palette,
    row_entries: Vec<[i32; 2]>,
    background: u8,
    /// The picture's own palette (JPLOGO: the strip's, which is the whole
    /// painting's too).
    own_palette: [[u8; 3]; 256],
    /// The smooth picture: BEGLOGO and JPLOGO in smooth only.
    smooth: Option<SmoothPicture>,
    runs: u32,
}

impl LogoPass {
    /// Builds the pipeline and uploads `picture` (the part's 320×400
    /// picture, or JPLOGO's 185×400 strip) as an `R8Uint` texture, for
    /// drawing in `style`. Smooth BEGLOGO and JPLOGO also decode their smooth
    /// picture (JPLOGO's is the whole painting, [`picture::jplogo`]) and
    /// smooth JPLOGO builds its backdrop; elsewhere the pass binds 1×1
    /// stand-ins it never reads. ENDLOGO's pass draws in classic only
    /// (smooth ENDLOGO is the nuts).
    pub fn new(gpu: &Gpu, kind: Kind, picture: &Picture, style: Style) -> LogoPass {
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
        let mut own: Palette = [[0; 4]; 256];
        palette_entries(&mut own, &picture.palette);
        let palette = storage(gpu, "logos palette", bytemuck::cast_slice(&own));
        let rows = storage(
            gpu,
            "logos rows",
            bytemuck::cast_slice(&vec![[-1i32, 0]; ROWS]),
        );
        let view = index_texture(gpu, "logos picture", picture);
        let smooth = (style == Style::Smooth && kind != Kind::End)
            .then(|| SmoothPicture::new(gpu, kind, picture));
        let runs = u32::from(smooth.as_ref().is_some_and(|s| !s.is_art));
        let backdrop = match (kind, style) {
            (Kind::Jp, Style::Smooth) => backdrop::build(picture),
            _ => stage::build(1, 1, |_, _| [0.0; 3]),
        }
        .upload(gpu, "logos backdrop");
        let sampler = stage::sampler(gpu, "logos backdrop");
        let picture_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("logos picture"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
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
        let texture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let read_only = wgpu::BufferBindingType::Storage { read_only: true };
        let filterable = wgpu::TextureSampleType::Float { filterable: true };
        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("logos"),
            entries: &[
                entry(0, buffer(wgpu::BufferBindingType::Uniform)),
                entry(1, buffer(read_only)),
                entry(2, buffer(read_only)),
                entry(3, texture(wgpu::TextureSampleType::Uint)),
                entry(4, texture(filterable)),
                entry(5, filtering),
                entry(6, texture(filterable)),
                entry(7, filtering),
            ],
        });
        let resources = [
            params.as_entire_binding(),
            palette.as_entire_binding(),
            rows.as_entire_binding(),
            wgpu::BindingResource::TextureView(&view),
            wgpu::BindingResource::TextureView(&backdrop),
            wgpu::BindingResource::Sampler(&sampler),
            wgpu::BindingResource::TextureView(smooth_view),
            wgpu::BindingResource::Sampler(&picture_sampler),
        ];
        let entries: Vec<wgpu::BindGroupEntry> = resources
            .into_iter()
            .enumerate()
            .map(|(binding, resource)| wgpu::BindGroupEntry {
                binding: binding as u32,
                resource,
            })
            .collect();
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("logos"),
            layout: &layout,
            entries: &entries,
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
            style,
            pipeline,
            bind_group,
            params,
            palette,
            rows,
            dac: [[0; 4]; 256],
            row_entries: Vec::with_capacity(ROWS),
            background: picture.background,
            own_palette: picture.palette,
            smooth,
            runs,
        }
    }

    /// How many times the picture enhancer has run (construction included).
    pub fn runs(&self) -> u32 {
        self.runs
    }

    /// Draws `state`, taken in the pass's style, over the whole of
    /// `target.view` (single-sample).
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
    ) {
        match state {
            LogoState::Picture {
                fade: PictureFade::Classic(dac),
            } => {
                palette_entries(&mut self.dac, dac);
                gpu.queue
                    .write_buffer(&self.palette, 0, bytemuck::cast_slice(&self.dac));
            }
            LogoState::Jelly {
                jelly: JellyState::Rows(rows),
            } => {
                self.row_entries.clear();
                self.row_entries
                    .extend(rows.iter().map(|e| [i32::from(e[0]), i32::from(e[1])]));
                gpu.queue
                    .write_buffer(&self.rows, 0, bytemuck::cast_slice(&self.row_entries));
            }
            LogoState::Picture {
                fade: PictureFade::Smooth(f),
            } => {
                let smooth = self
                    .smooth
                    .as_mut()
                    .expect("a smooth BEGLOGO pass has its smooth picture");
                // Only BEGLOGO's picture fades: JPLOGO's state is the jelly.
                if !smooth.is_art && *f != smooth.last_fade {
                    let pal = fade::smooth_palette(&smooth.whole, *f);
                    smooth.decode(gpu, enc, &PicPalette::from_6bit_f32(&pal));
                    smooth.last_fade = *f;
                    self.runs += 1;
                }
            }
            _ => {}
        }
        let look = Look {
            background: self.background,
            palette: &self.own_palette,
            is_art: self.smooth.as_ref().is_some_and(|s| s.is_art),
            scale: self.smooth.as_ref().map_or(1, |s| s.picture.scale()),
        };
        let u = uniforms(self.kind, state, frame, self.style, &look);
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
