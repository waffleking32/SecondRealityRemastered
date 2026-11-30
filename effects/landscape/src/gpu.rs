//! The landscape's GPU side (spec §4.2, §4.5, §4.9), shared by ALKU, U2A and
//! PAM: the textures, the palette and the samplers behind [`crate::WGSL`].
//!
//! [`LandscapeGpu::new`] uploads and builds, once:
//!
//! - the index panorama, `R8Uint` 640 × 150 (classic, `textureLoad`);
//! - the 64-entry palette, a uniform `array<vec4<u32>, 64>` of 6-bit values;
//! - the band: the bundled `hoi` replacement art (2× the panorama), or the
//!   panorama decoded through its palette at its own size (640 × 150), or other
//!   art ([`LandscapeGpu::with_art`]: PAM's `hoi-pam`, the band in its grade);
//! - the canvas (smooth), `Rgba16Float` with its full mip chain, 640 × 950
//!   (1280 × 1900 with art): `canvas.wgsl`'s `fs_canvas` composes level 0
//!   from the 1× star indices, the band and the ground gains, and
//!   `srr-picture`'s mip pass boxes it down;
//! - the stars: the near map, `R32Uint` 640 × 550 (the sky grid of
//!   [`crate::stars`]: each texel's offset and count into the near entries,
//!   [`stars::near`]), the near entries and the stars' records ([`GpuStar`]) in
//!   storage buffers, and the landscape clock, a uniform a part sets with
//!   [`LandscapeGpu::set_clock`] before it draws;
//!
//! and makes two samplers: the canvas's (mirror-repeat in u, clamp in v,
//! linear with linear mips) and a linear clamp-to-edge one, which a part may
//! use for its own textures through `landscape_linear_clamp`.
//!
//! The canvas is composed from the sky and the band without their stars
//! ([`Canvas::smooth`]); classic's index panorama keeps them.
//!
//! The WGSL declares all nine in `@group(LANDSCAPE_GROUP)`: a part builds its
//! pipeline layout with [`LandscapeGpu::layout`] at that index and binds
//! [`LandscapeGpu::bind_group`] there.

use srr_gpu::{Gpu, srgb};
use srr_picture::{Input, MaskRule, Palette, PictureDecoder, PictureTexture, art};
use wgpu::util::DeviceExt;

use crate::canvas::{ART_SCALE, Canvas, EXTEND, GROUND_TOP};
use crate::panorama::{BAND_ROWS, PALETTE_ENTRIES, Panorama, WIDTH};
use crate::stars::{self, Star};

/// `canvas.wgsl`: `fs_canvas`, which composes the canvas.
const CANVAS_WGSL: &str = include_str!("canvas.wgsl");

/// The bind group index [`crate::WGSL`] declares its bindings in.
pub const LANDSCAPE_GROUP: u32 = 1;

/// One star as `landscape.wgsl`'s `LandscapeStar` reads it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GpuStar {
    /// The centre on the 1× canvas (column, row positions), the size
    /// ([`Star::size`]), 1 with a glint else 0.
    pub a: [f32; 4],
    /// The peak's colour, linear, through this landscape's palette, lifted
    /// ([`stars::lift`]); the twinkle's depth.
    pub b: [f32; 4],
    /// The twinkle's rate (cycles a tick) and phase (cycles), unused, unused.
    pub c: [f32; 4],
}

impl GpuStar {
    /// `star` through `palette` (6-bit).
    pub fn new(star: &Star, palette: &[[u8; 3]; PALETTE_ENTRIES]) -> GpuStar {
        let [r, g, b] = stars::lift(
            palette[usize::from(star.peak)].map(|v| srgb::decode(f32::from(v) / 63.0)),
            star.peak_luminance,
        );
        let (rate, phase, depth) = star.twinkle();
        GpuStar {
            a: [
                star.x,
                star.y,
                star.size(),
                f32::from(u8::from(star.glint())),
            ],
            b: [r, g, b, depth],
            c: [rate, phase, 0.0, 0.0],
        }
    }
}

/// The landscape's textures, palette, samplers and their bind group.
pub struct LandscapeGpu {
    layout: wgpu::BindGroupLayout,
    clock: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    linear_clamp: wgpu::Sampler,
    band: PictureTexture,
    canvas: PictureTexture,
    enhancer: PictureDecoder,
}

impl std::fmt::Debug for LandscapeGpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LandscapeGpu").finish_non_exhaustive()
    }
}

/// A `w` × `h` texture of `format` holding `bytes`, for binding.
fn upload(
    gpu: &Gpu,
    label: &str,
    format: wgpu::TextureFormat,
    (w, h): (u32, u32),
    bytes: &[u8],
) -> wgpu::Texture {
    gpu.device.create_texture_with_data(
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
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytes,
    )
}

/// A buffer of `usage` holding `bytes`.
fn buffer(gpu: &Gpu, label: &str, usage: wgpu::BufferUsages, bytes: &[u8]) -> wgpu::Buffer {
    gpu.device
        .create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage,
        })
}

/// The 6-bit palette as `array<vec4<u32>, 64>`.
fn palette_buffer(gpu: &Gpu, palette: &[[u8; 3]; PALETTE_ENTRIES]) -> wgpu::Buffer {
    let entries = palette.map(|c| [u32::from(c[0]), u32::from(c[1]), u32::from(c[2]), 0]);
    buffer(
        gpu,
        "landscape palette",
        wgpu::BufferUsages::UNIFORM,
        bytemuck::cast_slice(&entries),
    )
}

/// A bind group layout of fragment bindings 0, 1, … of `types`.
fn layout(gpu: &Gpu, label: &str, types: &[wgpu::BindingType]) -> wgpu::BindGroupLayout {
    let entries: Vec<wgpu::BindGroupLayoutEntry> = types
        .iter()
        .enumerate()
        .map(|(i, &ty)| wgpu::BindGroupLayoutEntry {
            binding: i as u32,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        })
        .collect();
    gpu.device
        .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &entries,
        })
}

/// A bind group over `layout` of bindings 0, 1, … of `resources`.
fn bind(
    gpu: &Gpu,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    resources: Vec<wgpu::BindingResource>,
) -> wgpu::BindGroup {
    let entries: Vec<wgpu::BindGroupEntry> = resources
        .into_iter()
        .enumerate()
        .map(|(i, resource)| wgpu::BindGroupEntry {
            binding: i as u32,
            resource,
        })
        .collect();
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &entries,
    })
}

fn texture_type(sample_type: wgpu::TextureSampleType) -> wgpu::BindingType {
    wgpu::BindingType::Texture {
        sample_type,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    }
}

fn buffer_type(ty: wgpu::BufferBindingType) -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty,
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

const UNIFORM: wgpu::BufferBindingType = wgpu::BufferBindingType::Uniform;
const STORAGE: wgpu::BufferBindingType = wgpu::BufferBindingType::Storage { read_only: true };

impl LandscapeGpu {
    /// Uploads `panorama`'s indices and palette, loads the bundled `hoi` art
    /// as the band and composes the canvas from it and `canvas`, in one
    /// submitted encoder.
    pub fn new(gpu: &Gpu, panorama: &Panorama, canvas: &Canvas) -> LandscapeGpu {
        LandscapeGpu::with_art(gpu, panorama, canvas, art::lookup("hoi"))
    }

    /// [`LandscapeGpu::new`] with the band from the replacement-art PNG `art`
    /// (2, 4 or 8 times 640 × 150; PAM's graded landscape passes the bundled
    /// `hoi-pam`, the band in its grade), or decoded from `panorama` when
    /// `None`.
    ///
    /// # Panics
    ///
    /// If `art` is not a valid landscape band (`srr_picture::validate_art`).
    pub fn with_art(
        gpu: &Gpu,
        panorama: &Panorama,
        canvas: &Canvas,
        art: Option<&[u8]>,
    ) -> LandscapeGpu {
        let band = art.map(|png| {
            PictureTexture::from_art(
                gpu,
                png,
                (WIDTH as u32, BAND_ROWS as u32),
                false,
                art::allowed_scales("hoi"),
            )
            .unwrap_or_else(|e| panic!("the landscape band's replacement art is unusable: {e:#}"))
        });
        assert_eq!(panorama.pixels.len(), WIDTH * BAND_ROWS, "panorama size");
        assert_eq!(canvas.sky.len(), WIDTH * EXTEND, "the sky's size");
        assert_eq!(canvas.gains.len(), EXTEND, "the ground gains");
        let enhancer = PictureDecoder::new(gpu);
        let palette = palette_buffer(gpu, &panorama.palette);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("landscape canvas"),
            });
        let band = band.unwrap_or_else(|| decode_band(gpu, &mut enc, &enhancer, panorama, canvas));
        let canvas_tex = compose_canvas(gpu, &mut enc, canvas, &palette, &band);
        enhancer.mips(&mut enc, &canvas_tex);
        gpu.queue.submit([enc.finish()]);

        let sampler = |label, u| {
            gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: u,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let canvas_sampler = sampler("landscape canvas", wgpu::AddressMode::MirrorRepeat);
        let linear_clamp = sampler("landscape linear clamp", wgpu::AddressMode::ClampToEdge);
        let Stars {
            map,
            records,
            near,
            clock,
        } = upload_stars(gpu, &canvas.smooth.stars, &panorama.palette);
        let indices = upload(
            gpu,
            "landscape panorama",
            wgpu::TextureFormat::R8Uint,
            (WIDTH as u32, BAND_ROWS as u32),
            &panorama.pixels,
        );

        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let layout = layout(
            gpu,
            "landscape",
            &[
                texture_type(wgpu::TextureSampleType::Uint),
                buffer_type(UNIFORM),
                texture_type(wgpu::TextureSampleType::Float { filterable: true }),
                filtering,
                filtering,
                texture_type(wgpu::TextureSampleType::Uint),
                buffer_type(STORAGE),
                buffer_type(UNIFORM),
                buffer_type(STORAGE),
            ],
        );
        let bind_group = bind(
            gpu,
            "landscape",
            &layout,
            vec![
                wgpu::BindingResource::TextureView(&indices.create_view(&Default::default())),
                palette.as_entire_binding(),
                wgpu::BindingResource::TextureView(canvas_tex.view()),
                wgpu::BindingResource::Sampler(&canvas_sampler),
                wgpu::BindingResource::Sampler(&linear_clamp),
                wgpu::BindingResource::TextureView(&map.create_view(&Default::default())),
                records.as_entire_binding(),
                clock.as_entire_binding(),
                near.as_entire_binding(),
            ],
        );
        LandscapeGpu {
            layout,
            clock,
            bind_group,
            linear_clamp,
            band,
            canvas: canvas_tex,
            enhancer,
        }
    }

    /// Sets the landscape clock the stars twinkle on, in ticks: the part's
    /// tick plus its start on the clock ([`stars::ALKU_CLOCK`],
    /// [`stars::U2A_CLOCK`], [`stars::PAM_CLOCK`]). Written with the queue,
    /// like a part's own uniforms: once per submitted encoder.
    pub fn set_clock(&self, gpu: &Gpu, ticks: f64) {
        gpu.queue.write_buffer(
            &self.clock,
            0,
            bytemuck::cast_slice(&[ticks as f32, 0.0, 0.0, 0.0]),
        );
    }

    /// The bind group layout, for a pipeline layout's [`LANDSCAPE_GROUP`] slot.
    pub fn layout(&self) -> &wgpu::BindGroupLayout {
        &self.layout
    }

    /// The bind group, to set at [`LANDSCAPE_GROUP`].
    pub fn bind_group(&self) -> &wgpu::BindGroup {
        &self.bind_group
    }

    /// A linear clamp-to-edge sampler with linear mips, for a part's own textures.
    pub fn linear_clamp(&self) -> &wgpu::Sampler {
        &self.linear_clamp
    }

    /// The canvas (640 × 950, or 1280 × 1900 with replacement art;
    /// `Rgba16Float`, full mips): binding 2.
    pub fn canvas_texture(&self) -> &wgpu::Texture {
        self.canvas.texture()
    }

    /// The band: the decoded panorama (640 × 150) or the replacement art
    /// (`Rgba16Float`, full mips).
    pub fn band_texture(&self) -> &wgpu::Texture {
        self.band.texture()
    }

    /// The `srr-picture` passes that decoded the band and built the canvas's
    /// mips, for a part's own pictures.
    pub fn enhancer(&self) -> &PictureDecoder {
        &self.enhancer
    }
}

/// The stars on the GPU ([`upload_stars`]).
struct Stars {
    map: wgpu::Texture,
    records: wgpu::Buffer,
    near: wgpu::Buffer,
    clock: wgpu::Buffer,
}

/// The near map, the stars' records (through `palette`), the near entries
/// and the clock uniform (0).
fn upload_stars(gpu: &Gpu, list: &[Star], palette: &[[u8; 3]; PALETTE_ENTRIES]) -> Stars {
    let stars::Near { map, mut entries } = stars::near(list);
    let map = upload(
        gpu,
        "landscape near map",
        wgpu::TextureFormat::R32Uint,
        (WIDTH as u32, stars::ROWS as u32),
        bytemuck::cast_slice(&map),
    );
    let mut records: Vec<GpuStar> = list.iter().map(|s| GpuStar::new(s, palette)).collect();
    // A storage binding is never empty; the near map points at none of these.
    if records.is_empty() {
        records.push(GpuStar::default());
    }
    if entries.is_empty() {
        entries.push(0);
    }
    let storage = wgpu::BufferUsages::STORAGE;
    Stars {
        map,
        records: buffer(
            gpu,
            "landscape stars",
            storage,
            bytemuck::cast_slice(&records),
        ),
        near: buffer(
            gpu,
            "landscape near stars",
            storage,
            bytemuck::cast_slice(&entries),
        ),
        clock: buffer(
            gpu,
            "landscape clock",
            wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            bytemuck::cast_slice(&[0.0f32; 4]),
        ),
    }
}

/// The band decoded from `panorama` through its palette at its own size, its
/// stars out (`canvas.smooth`), recorded into `enc`.
fn decode_band(
    gpu: &Gpu,
    enc: &mut wgpu::CommandEncoder,
    enhancer: &PictureDecoder,
    panorama: &Panorama,
    canvas: &Canvas,
) -> PictureTexture {
    let size = (WIDTH as u32, BAND_ROWS as u32);
    let starless = upload(
        gpu,
        "landscape band without its stars",
        wgpu::TextureFormat::R8Uint,
        size,
        canvas.smooth.band(),
    );
    let band = PictureTexture::new(gpu, size);
    enhancer.run(
        gpu,
        enc,
        &Input {
            index: &starless.create_view(&Default::default()),
            size,
            mask: MaskRule::None,
            cutout: false,
        },
        &Palette::from_entries(&panorama.palette),
        &band,
    );
    band
}

/// `canvas.wgsl`'s constants: the Rust values it reads.
fn canvas_constants() -> String {
    format!(
        "const CANVAS_WIDTH: i32 = {WIDTH};\nconst CANVAS_SKY_ROWS: i32 = {EXTEND};\n\
         const CANVAS_BAND_ROWS: i32 = {BAND_ROWS};\nconst CANVAS_GROUND_TOP: i32 = {GROUND_TOP};\n"
    )
}

/// The canvas, its level 0 composed by `fs_canvas` into `enc` from `canvas`'s
/// sky indices and gains, `palette` and `band`. The decoded panorama makes the
/// 1× canvas from its level 0; art (2×, 4× or 8×, as `from_art` checked) makes
/// the [`ART_SCALE`]× canvas from its 2× level.
fn compose_canvas(
    gpu: &Gpu,
    enc: &mut wgpu::CommandEncoder,
    canvas: &Canvas,
    palette: &wgpu::Buffer,
    band: &PictureTexture,
) -> PictureTexture {
    let (scale, band_level) = match band.scale() {
        1 => (1, 0),
        s => (ART_SCALE, (s / ART_SCALE).trailing_zeros()),
    };
    let sky = upload(
        gpu,
        "landscape sky",
        wgpu::TextureFormat::R8Uint,
        (WIDTH as u32, EXTEND as u32),
        canvas.smooth.field(),
    );
    let gains: Vec<[f32; 4]> = canvas
        .gains
        .iter()
        .map(|g| [g[0], g[1], g[2], 1.0])
        .collect();
    let gains = buffer(
        gpu,
        "landscape ground gains",
        wgpu::BufferUsages::UNIFORM,
        bytemuck::cast_slice(&gains),
    );
    let target = PictureTexture::new(
        gpu,
        (
            scale * WIDTH as u32,
            scale * (BAND_ROWS + 2 * EXTEND) as u32,
        ),
    );

    let device = &gpu.device;
    let source = srr_gpu::with_wgsl(&format!("{}{CANVAS_WGSL}", canvas_constants()));
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("landscape canvas"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = layout(
        gpu,
        "landscape canvas",
        &[
            texture_type(wgpu::TextureSampleType::Uint),
            buffer_type(UNIFORM),
            texture_type(wgpu::TextureSampleType::Float { filterable: false }),
            buffer_type(UNIFORM),
        ],
    );
    let bind_group = bind(
        gpu,
        "landscape canvas",
        &layout,
        vec![
            wgpu::BindingResource::TextureView(&sky.create_view(&Default::default())),
            palette.as_entire_binding(),
            wgpu::BindingResource::TextureView(band.level_view(band_level)),
            gains.as_entire_binding(),
        ],
    );
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("landscape canvas"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("landscape canvas"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_fullscreen"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_canvas"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::TextureFormat::Rgba16Float.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    });
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("landscape canvas"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target.level_view(0),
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
    pass.set_bind_group(0, &bind_group, &[]);
    pass.draw(0..3, 0..1);
    drop(pass);
    target
}
