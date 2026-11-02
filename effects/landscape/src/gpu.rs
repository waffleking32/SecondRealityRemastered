//! The landscape's GPU side (spec §4.2, §4.9), shared by ALKU and U2A: the
//! textures, the palette and the samplers behind [`crate::WGSL`].
//!
//! [`LandscapeGpu::new`] uploads, once:
//!
//! - the index panorama, `R8Uint` 640 × 150 (classic, `textureLoad`);
//! - the 64-entry palette, a uniform `array<vec4<u32>, 64>` of 6-bit values;
//! - the canvas, `Rgba16Float` 640 × 950 with its full mip chain (smooth).
//!
//! and makes two samplers: the canvas's (mirror-repeat in u, clamp in v,
//! linear with linear mips) and a linear clamp-to-edge one, which a part may
//! use for its own textures through `landscape_linear_clamp`.
//!
//! The WGSL declares all five in `@group(LANDSCAPE_GROUP)`: a part builds its
//! pipeline layout with [`LandscapeGpu::layout`] at that index and binds
//! [`LandscapeGpu::bind_group`] there.

use srr_gpu::Gpu;

use crate::canvas::Canvas;
use crate::panorama::{BAND_ROWS, PALETTE_ENTRIES, Panorama, WIDTH};

/// The bind group index [`crate::WGSL`] declares its bindings in.
pub const LANDSCAPE_GROUP: u32 = 1;

/// The landscape's textures, palette, samplers and their bind group.
pub struct LandscapeGpu {
    layout: wgpu::BindGroupLayout,
    bind_group: wgpu::BindGroup,
    canvas_sampler: wgpu::Sampler,
    linear_clamp: wgpu::Sampler,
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
    /// Uploads `panorama`'s indices and palette and `canvas` with its mips.
    pub fn new(gpu: &Gpu, panorama: &Panorama, canvas: &Canvas) -> LandscapeGpu {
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

        let chain = canvas.mips();
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("landscape canvas"),
            size: extent(canvas.width, canvas.height),
            mip_level_count: chain.len() as u32,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let (mut lw, mut lh) = (canvas.width, canvas.height);
        for (level, texels) in chain.iter().enumerate() {
            assert_eq!(texels.len(), (lw * lh) as usize, "mip {level}'s size");
            let bytes: Vec<u8> = texels
                .iter()
                .flat_map(|t| {
                    t.iter()
                        .flat_map(|&v| srr_text::f32_to_f16(v).to_le_bytes())
                })
                .collect();
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                &bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(lw * 8),
                    rows_per_image: Some(lh),
                },
                extent(lw, lh),
            );
            (lw, lh) = ((lw / 2).max(1), (lh / 2).max(1));
        }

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
            ],
        });
        let indices_view = indices.create_view(&Default::default());
        let canvas_view = texture.create_view(&Default::default());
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
                    resource: wgpu::BindingResource::TextureView(&canvas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&canvas_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&linear_clamp),
                },
            ],
        });
        LandscapeGpu {
            layout,
            bind_group,
            canvas_sampler,
            linear_clamp,
        }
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
}
