//! The landscape's GPU side (spec §4.2, §4.5, §4.9, ruling A4), shared by
//! ALKU and U2A: the textures, the palette and the samplers behind
//! [`crate::WGSL`].
//!
//! [`LandscapeGpu::new`] uploads and builds, once:
//!
//! - the index panorama, `R8Uint` 640 × 150 (classic, `textureLoad`);
//! - the 64-entry palette, a uniform `array<vec4<u32>, 64>` of 6-bit values;
//! - the band: the panorama decoded through its palette at its own size
//!   (640 × 150), or replacement art: the bundled `hoi` (the learned-art
//!   round's 2× band), or PAM's `hoi-pam` for its graded landscape
//!   ([`LandscapeGpu::with_art`]);
//! - the canvas (smooth), `Rgba16Float` with its full mip chain, 640 × 950
//!   (1280 × 1900 with art): `canvas.wgsl`'s `fs_canvas` composes level 0
//!   from the 1× star indices, the band and the ground gains, and
//!   `srr-picture`'s mip pass boxes it down.
//!
//! - the stars (review round 3): the near map, `R32Uint` 640 × 550 (the
//!   sky grid of [`crate::stars`]: each texel's offset and count into the
//!   near entries, [`stars::near`]), the near entries and the stars' records
//!   ([`GpuStar`]) in storage buffers, and the landscape clock, a uniform a
//!   part sets with [`LandscapeGpu::set_clock`] before it draws;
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

use crate::canvas::{ART_SCALE, Canvas, EXTEND};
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
    canvas_sampler: wgpu::Sampler,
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

fn extent(w: u32, h: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    }
}

impl LandscapeGpu {
    /// Uploads `panorama`'s indices and palette, decodes the band (or loads
    /// the bundled `hoi` art) and composes the canvas from it and `canvas`,
    /// in one submitted encoder.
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
        let (pw, ph) = (WIDTH as u32, BAND_ROWS as u32);
        let band = art.map(|png| {
            PictureTexture::from_art(gpu, png, (pw, ph), false, art::allowed_scales("hoi"))
                .unwrap_or_else(|e| {
                    panic!("the landscape band's replacement art is unusable: {e:#}")
                })
        });
        LandscapeGpu::build(gpu, panorama, canvas, band)
    }

    /// [`LandscapeGpu::new`] over a given `band`: a scale-1 picture is read at
    /// its level 0 and makes the 1× canvas; a larger one is replacement art,
    /// read at the level that is [`ART_SCALE`]× the panorama, and makes the
    /// 2× canvas. For tests of the art path.
    #[doc(hidden)]
    pub fn with_band(
        gpu: &Gpu,
        panorama: &Panorama,
        canvas: &Canvas,
        band: PictureTexture,
    ) -> LandscapeGpu {
        LandscapeGpu::build(gpu, panorama, canvas, Some(band))
    }

    /// `band`: replacement art, or `None` to decode the panorama.
    fn build(
        gpu: &Gpu,
        panorama: &Panorama,
        canvas: &Canvas,
        band: Option<PictureTexture>,
    ) -> LandscapeGpu {
        let device = &gpu.device;
        let (pw, ph) = (WIDTH as u32, BAND_ROWS as u32);
        assert_eq!(panorama.pixels.len(), WIDTH * BAND_ROWS, "panorama size");
        let indices = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("landscape panorama"),
            size: extent(pw, ph),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &indices,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &panorama.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pw),
                rows_per_image: Some(ph),
            },
            extent(pw, ph),
        );

        let entries: Vec<[u32; 4]> = panorama
            .palette
            .iter()
            .map(|c| [u32::from(c[0]), u32::from(c[1]), u32::from(c[2]), 0])
            .collect();
        assert_eq!(entries.len(), PALETTE_ENTRIES);
        let palette = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("landscape palette"),
            size: (PALETTE_ENTRIES * 16) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&palette, 0, bytemuck::cast_slice(&entries));

        let enhancer = PictureDecoder::new(gpu);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("landscape canvas"),
        });
        assert_eq!(
            canvas.smooth.band().len(),
            WIDTH * BAND_ROWS,
            "the starless band"
        );
        let starless = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("landscape band without its stars"),
            size: extent(pw, ph),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &starless,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            canvas.smooth.band(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(pw),
                rows_per_image: Some(ph),
            },
            extent(pw, ph),
        );
        let band = match band {
            Some(band) => band,
            None => {
                let band = PictureTexture::new(gpu, (pw, ph));
                let index = starless.create_view(&Default::default());
                enhancer.run(
                    gpu,
                    &mut enc,
                    &Input {
                        index: &index,
                        size: (pw, ph),
                        mask: MaskRule::None,
                        cutout: false,
                    },
                    &Palette::from_entries(&panorama.palette),
                    &band,
                );
                band
            }
        };
        // The canvas's scale and the band level whose texels are the canvas's. The decoded
        // panorama: 1×, its level 0. Replacement art: ART_SCALE×, its level 0 at 2×; art at
        // 4× or 8× is read from its level 1 or 2.
        let (scale, band_level) = if band.scale() == 1 {
            (1, 0)
        } else {
            assert!(
                art::allowed_scales("hoi").contains(&band.scale()),
                "the landscape band's art is {}x the picture: it must be {:?}x (the canvas reads the band's 2x mip level)",
                band.scale(),
                art::allowed_scales("hoi")
            );
            let level = (0..band.mip_levels())
                .find(|&l| {
                    (band.size().0 >> l) == ART_SCALE * pw && (band.size().1 >> l) == ART_SCALE * ph
                })
                .unwrap_or_else(|| {
                    panic!(
                        "the landscape band's art is {}x{}: the landscape needs 2, 4 or 8 times 640x150",
                        band.size().0,
                        band.size().1
                    )
                });
            (ART_SCALE, level)
        };

        assert_eq!(canvas.sky.len(), WIDTH * EXTEND, "the sky's size");
        assert_eq!(canvas.gains.len(), EXTEND, "the ground gains");
        let (sw, sh) = (WIDTH as u32, EXTEND as u32);
        let sky = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("landscape sky"),
            size: extent(sw, sh),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &sky,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            canvas.smooth.field(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(sw),
                rows_per_image: Some(sh),
            },
            extent(sw, sh),
        );
        let gains: Vec<[f32; 4]> = canvas
            .gains
            .iter()
            .map(|g| [g[0], g[1], g[2], 1.0])
            .collect();
        let gains_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("landscape ground gains"),
            size: (EXTEND * 16) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&gains_buffer, 0, bytemuck::cast_slice(&gains));

        let canvas_tex = PictureTexture::new(gpu, (scale * pw, scale * (ph + 2 * EXTEND as u32)));
        compose_canvas(
            gpu,
            &mut enc,
            &[
                wgpu::BindingResource::TextureView(&sky.create_view(&Default::default())),
                palette.as_entire_binding(),
                wgpu::BindingResource::TextureView(band.level_view(band_level)),
                gains_buffer.as_entire_binding(),
            ],
            canvas_tex.level_view(0),
        );
        enhancer.mips(&mut enc, &canvas_tex);
        gpu.queue.submit([enc.finish()]);

        let sampler = |label, u| {
            device.create_sampler(&wgpu::SamplerDescriptor {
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
        let (star_map, star_buffer, near_buffer, clock) =
            upload_stars(gpu, &canvas.smooth.stars, &panorama.palette);
        let canvas_sampler = sampler("landscape canvas", wgpu::AddressMode::MirrorRepeat);
        let linear_clamp = sampler("landscape linear clamp", wgpu::AddressMode::ClampToEdge);

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("landscape"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(3, filtering),
                entry(4, filtering),
                entry(
                    5,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    6,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    7,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    8,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
            ],
        });
        let star_map_view = star_map.create_view(&Default::default());
        let indices_view = indices.create_view(&Default::default());
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("landscape"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&indices_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: palette.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(canvas_tex.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&canvas_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&linear_clamp),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&star_map_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: star_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: clock.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: near_buffer.as_entire_binding(),
                },
            ],
        });
        LandscapeGpu {
            layout,
            clock,
            bind_group,
            canvas_sampler,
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

    /// The canvas's sampler: mirror-repeat in u, clamp in v, linear with mips.
    pub fn canvas_sampler(&self) -> &wgpu::Sampler {
        &self.canvas_sampler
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

    /// The `srr-picture` passes that decoded the band and built the canvas's mips.
    pub fn enhancer(&self) -> &PictureDecoder {
        &self.enhancer
    }
}

/// The near map, the stars' records (through `palette`), the near entries
/// and the clock uniform (0).
fn upload_stars(
    gpu: &Gpu,
    list: &[Star],
    palette: &[[u8; 3]; PALETTE_ENTRIES],
) -> (wgpu::Texture, wgpu::Buffer, wgpu::Buffer, wgpu::Buffer) {
    let device = &gpu.device;
    let (w, h) = (WIDTH as u32, stars::ROWS as u32);
    let stars::Near { map, mut entries } = stars::near(list);
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("landscape near map"),
        size: extent(w, h),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Uint,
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
        bytemuck::cast_slice(&map),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        },
        extent(w, h),
    );
    let mut records: Vec<GpuStar> = list.iter().map(|s| GpuStar::new(s, palette)).collect();
    if records.is_empty() {
        // A storage binding is never empty; the near map points at none.
        records.push(GpuStar::default());
    }
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("landscape stars"),
        size: std::mem::size_of_val(records.as_slice()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&buffer, 0, bytemuck::cast_slice(&records));
    if entries.is_empty() {
        entries.push(0);
    }
    let near = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("landscape near stars"),
        size: std::mem::size_of_val(entries.as_slice()) as u64,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&near, 0, bytemuck::cast_slice(&entries));
    let clock = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("landscape clock"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&clock, 0, bytemuck::cast_slice(&[0.0f32; 4]));
    (texture, buffer, near, clock)
}

/// `fs_canvas` into `target` (the canvas's level 0), over group 0's
/// `resources`: the sky indices, the palette, the band level and the gains.
fn compose_canvas(
    gpu: &Gpu,
    enc: &mut wgpu::CommandEncoder,
    resources: &[wgpu::BindingResource; 4],
    target: &wgpu::TextureView,
) {
    let device = &gpu.device;
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("landscape canvas"),
        source: wgpu::ShaderSource::Wgsl(srgb::with_wgsl(CANVAS_WGSL).into()),
    });
    let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    };
    let texture = |sample_type| wgpu::BindingType::Texture {
        sample_type,
        view_dimension: wgpu::TextureViewDimension::D2,
        multisampled: false,
    };
    let uniform = wgpu::BindingType::Buffer {
        ty: wgpu::BufferBindingType::Uniform,
        has_dynamic_offset: false,
        min_binding_size: None,
    };
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("landscape canvas"),
        entries: &[
            entry(0, texture(wgpu::TextureSampleType::Uint)),
            entry(1, uniform),
            entry(
                2,
                texture(wgpu::TextureSampleType::Float { filterable: false }),
            ),
            entry(3, uniform),
        ],
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("landscape canvas"),
        layout: &layout,
        entries: &std::array::from_fn::<_, 4, _>(|i| wgpu::BindGroupEntry {
            binding: i as u32,
            resource: resources[i].clone(),
        }),
    });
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
            entry_point: Some("vs_canvas"),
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
            view: target,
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
}
