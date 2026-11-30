//! CRED's and ENDSCRL's GPU side (spec §4.4, §4.5): per frame, in smooth while any text can
//! be visible, the glyph pass into an output-size `R16Float` coverage target, then one
//! full-screen composite, single-sample into the target's resolved `view` (`credscrl.wgsl`).
//!
//! - [`CredPass`]: the 21 pictures (`Rg8Uint`: the index and 1 where it is artwork, 0 on
//!   its [`backdrop::background`]) and classic caption planes (`R8Uint`), the 21 repaired
//!   palettes (a storage buffer), the 21 ambient backdrops and their gains (ruling CR-M1,
//!   [`crate::backdrop`]), CRED's atlas and one glyph instance range per screen. Smooth's
//!   decoded pictures (the bundled `cred-NN` art) are loaded two screens at a time.
//! - [`EndscrlPass`]: the 11,507 rendered rows, 2-bit packed (40 `u32` a row), ENDSCRL's atlas
//!   and its instances, of which the CPU picks the lines whose ink can be on screen by binary
//!   search.
//!
//! The uniforms are written with the queue, so draw each pass at most once per submitted
//! encoder.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};
use srr_picture::{ArtLevels, Input, MaskRule, Palette, PictureDecoder, PictureTexture, art};

use crate::backdrop;
use crate::cred::{
    self, CAPTION_LINES, Credits, LINE_LEN, PICTURE_COLOUR_OFFSET, PICTURE_HEIGHT, PICTURE_WIDTH,
    ROW_UNITS, Screen, TEXT_CENTRE, TEXT_FIRST_LINE, TEXT_LINE_STEP,
};
use crate::endscrl::{self, Scroller};
use crate::glyphs;
use crate::image::SCREEN_COUNT;
use crate::strip::ADVANCE_GAP;

/// CRED's fit (ruling CR1): 256 × 240 units about (160, 120).
pub const CRED_FIT: (f64, f64) = (256.0, 240.0);
const CRED_CENTRE: (f64, f64) = (160.0, 120.0);
/// ENDSCRL's fit (ruling ES2): 600 × 480 units about x = 320, the bottom edge at 480.
pub const ENDSCRL_FIT: (f64, f64) = (600.0, 480.0);
const ENDSCRL_CENTRE_X: f64 = 320.0;
const ENDSCRL_BOTTOM: f64 = 480.0;

/// The picture at the hold: x 80–240, y 0–120 units.
const PICTURE_LEFT: f64 = 80.0;
const HOLD_SPLIT: f64 = 100.0;
/// The caption plane: the even logical lines 0–198 of the caption memory.
const CAPTION_PLANE_ROWS: usize = 100;
/// 640 pixels at 2 bits: 40 words a row.
const ROW_WORDS: usize = endscrl::FRAME_WIDTH / 16;

/// The coverage target's format.
const COVERAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;
/// The composites' group for the coverage target.
const COVERAGE_GROUP: u32 = 1;
/// The decoded picture's texture binding in group 0 (its sampler follows).
const PICTURE_BINDING: u32 = 9;

/// `[kx, ky, cx, cy]` from an output pixel position (pixels, y down) to units,
/// `units = p·k + c`, for an extent `(ew, eh)` whose top-left is `(left, top)`.
fn transform(frame: &Framing, (ew, eh): (f64, f64), left: f64, top: f64) -> [f32; 4] {
    [
        (ew / f64::from(frame.width)) as f32,
        (eh / f64::from(frame.height)) as f32,
        left as f32,
        top as f32,
    ]
}

/// CRED's view: `fit_inside(256, 240)` about (160, 120).
pub fn cred_transform(frame: &Framing) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(CRED_FIT.0, CRED_FIT.1);
    transform(
        frame,
        (ew, eh),
        CRED_CENTRE.0 - ew / 2.0,
        CRED_CENTRE.1 - eh / 2.0,
    )
}

/// ENDSCRL's view: `fit_inside(600, 480)` about x = 320, with the bottom edge at units 480
/// (the original's row 400) in every shape.
pub fn endscrl_transform(frame: &Framing) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(ENDSCRL_FIT.0, ENDSCRL_FIT.1);
    transform(
        frame,
        (ew, eh),
        ENDSCRL_CENTRE_X - ew / 2.0,
        ENDSCRL_BOTTOM - eh,
    )
}

/// ENDSCRL's output height in rows, H: the fitted height in units / 1.2.
pub fn endscrl_height_rows(frame: &Framing) -> f64 {
    frame.fit_inside(ENDSCRL_FIT.0, ENDSCRL_FIT.1).1 / ROW_UNITS
}

/// The glyph pass's units → NDC for a view `[kx, ky, cx, cy]` at `w` × `h`.
fn ndc(view: [f32; 4], w: u32, h: u32) -> [f32; 4] {
    let [kx, ky, cx, cy] = view.map(f64::from);
    let (w, h) = (f64::from(w), f64::from(h));
    [
        2.0 / (kx * w),
        -2.0 / (ky * h),
        -2.0 * cx / (kx * w) - 1.0,
        1.0 + 2.0 * cy / (ky * h),
    ]
    .map(|v| v as f32)
}

/// The uniform block (`credscrl.wgsl`'s `U`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct Params {
    view: [f32; 4],
    ndc: [f32; 4],
    size: [f32; 4],
    mode: [i32; 4],
    ints: [i32; 4],
    motion: [f32; 4],
    glyph: [f32; 4],
}

impl Params {
    fn new(view: [f32; 4], (w, h): (u32, u32), style: Style) -> Params {
        Params {
            view,
            ndc: ndc(view, w, h),
            // fit_inside is isotropic: kx = ky.
            size: [w as f32, h as f32, view[0], 0.0],
            mode: [i32::from(style == Style::Classic), 0, 0, 0],
            ..Default::default()
        }
    }
}

/// One glyph quad (the glyph pass's instance attributes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct GlyphInstance {
    /// The padded cell's top-left (before the per-draw offset) and size, in units.
    quad: [f32; 4],
    /// Its texels in normalised atlas coordinates: x, y, width, height.
    rect: [f32; 4],
}

/// `ch`'s quad with its ink origin at `ink`, or `None` when it has no cell (no ink).
fn instance(atlas: &srr_text::Atlas, ch: u8, ink: [f64; 2]) -> Option<GlyphInstance> {
    let cell = atlas.cells[usize::from(ch)]?;
    let (aw, ah) = (atlas.width as f32, atlas.height as f32);
    let [x, y, w, h] = cell.rect.map(|v| v as f32);
    Some(GlyphInstance {
        quad: [
            (ink[0] + f64::from(cell.origin[0])) as f32,
            (ink[1] + f64::from(cell.origin[1])) as f32,
            cell.size[0],
            cell.size[1],
        ],
        rect: [x / aw, y / ah, w / aw, h / ah],
    })
}

/// The coverage target at one output size, and the composite's bind group that reads it.
struct Coverage {
    size: (u32, u32),
    view: wgpu::TextureView,
    bind: wgpu::BindGroup,
}

fn coverage_texture(gpu: &Gpu, (w, h): (u32, u32)) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("credscrl coverage"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COVERAGE_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn texture_entry(
    binding: u32,
    sample_type: wgpu::TextureSampleType,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension,
            multisampled: false,
        },
        count: None,
    }
}

fn uniform_entry(visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding: 0,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn linear_clamp(gpu: &Gpu, label: &str) -> wgpu::Sampler {
    gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    })
}

/// A `width` × `height` × `layers` 2D array texture of `format` holding `bytes`.
fn array_texture(
    gpu: &Gpu,
    label: &str,
    (width, height, layers): (u32, u32, u32),
    format: wgpu::TextureFormat,
    texel_bytes: u32,
    bytes: &[u8],
) -> (wgpu::Texture, wgpu::TextureView) {
    let size = wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: layers,
    };
    assert_eq!(
        bytes.len(),
        (width * height * layers * texel_bytes) as usize,
        "{label}"
    );
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        texture.as_image_copy(),
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(width * texel_bytes),
            rows_per_image: Some(height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    (texture, view)
}

/// A 1 × 1 picture the composite binds where it shows none.
fn stand_in_picture(gpu: &Gpu, label: &str) -> wgpu::TextureView {
    gpu.device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d::default(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&Default::default())
}

fn storage_buffer(gpu: &Gpu, label: &str, words: &[u32]) -> wgpu::Buffer {
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: (std::mem::size_of_val(words) as u64).max(16),
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    gpu.queue
        .write_buffer(&buffer, 0, bytemuck::cast_slice(words));
    buffer
}

/// One of group 0's resources, owned by [`Core`] so it can make a picture's bind group later.
enum Resource {
    Buffer(wgpu::Buffer),
    View(wgpu::TextureView),
    Sampler(wgpu::Sampler),
}

impl Resource {
    fn binding(&self) -> wgpu::BindingResource<'_> {
        match self {
            Resource::Buffer(b) => b.as_entire_binding(),
            Resource::View(v) => wgpu::BindingResource::TextureView(v),
            Resource::Sampler(s) => wgpu::BindingResource::Sampler(s),
        }
    }
}

/// What both parts share: the uniforms, the glyph pass and its coverage target, and the
/// composite's pipeline.
struct Core {
    params: wgpu::Buffer,
    glyph_pipeline: wgpu::RenderPipeline,
    glyph_bind: wgpu::BindGroup,
    instances: wgpu::Buffer,
    composite: wgpu::RenderPipeline,
    /// The composite's group 0, which [`Core::picture_bind`] completes with a picture.
    layout: wgpu::BindGroupLayout,
    /// Group 0's resources but the picture, by binding (the uniform at 0 first).
    resources: Vec<(u32, Resource)>,
    picture_sampler: wgpu::Sampler,
    coverage_layout: wgpu::BindGroupLayout,
    coverage: Option<Coverage>,
    /// A 1 × 1 stand-in the composite binds when it reads no coverage.
    no_coverage: wgpu::BindGroup,
}

impl Core {
    /// The pipelines over `credscrl.wgsl`: the glyph pass over `atlas` and `instances`, and
    /// the composite `entry` with `entries` (and the uniform) in group 0, whose bind groups
    /// [`Core::picture_bind`] makes with a picture at bindings 9 and 10.
    fn new(
        gpu: &Gpu,
        label: &str,
        atlas: &srr_text::Atlas,
        instances: &[GlyphInstance],
        entry: &str,
        layout_entries: &[wgpu::BindGroupLayoutEntry],
        resources: Vec<(u32, Resource)>,
    ) -> Core {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(
                srgb::with_wgsl(&srr_picture::with_wgsl(include_str!("credscrl.wgsl"))).into(),
            ),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // The composite.
        let mut entries = vec![uniform_entry(wgpu::ShaderStages::FRAGMENT)];
        entries.extend_from_slice(layout_entries);
        entries.push(texture_entry(
            PICTURE_BINDING,
            wgpu::TextureSampleType::Float { filterable: true },
            wgpu::TextureViewDimension::D2,
        ));
        entries.push(wgpu::BindGroupLayoutEntry {
            binding: PICTURE_BINDING + 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(label),
            entries: &entries,
        });
        let picture_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(label),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let mut owned = vec![(0, Resource::Buffer(params.clone()))];
        owned.extend(resources);
        let coverage_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("credscrl coverage"),
            entries: &[texture_entry(
                0,
                wgpu::TextureSampleType::Float { filterable: false },
                wgpu::TextureViewDimension::D2,
            )],
        });
        let composite_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(label),
            bind_group_layouts: &[Some(&layout), Some(&coverage_layout)],
            immediate_size: 0,
        });
        let composite = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(&composite_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_full"),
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
        });
        let no_coverage = Self::coverage_bind(
            gpu,
            &coverage_layout,
            &coverage_texture(gpu, (1, 1)).create_view(&Default::default()),
        );

        // The glyph pass.
        let size = wgpu::Extent3d {
            width: atlas.width.max(1),
            height: atlas.height.max(1),
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("credscrl atlas"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        if atlas.width > 0 && atlas.height > 0 {
            gpu.queue.write_texture(
                texture.as_image_copy(),
                bytemuck::cast_slice(&atlas.texels),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(atlas.width * 2),
                    rows_per_image: Some(atlas.height),
                },
                size,
            );
        }
        let glyph_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("credscrl glyphs"),
            entries: &[
                uniform_entry(wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT),
                texture_entry(
                    1,
                    wgpu::TextureSampleType::Float { filterable: true },
                    wgpu::TextureViewDimension::D2,
                ),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = linear_clamp(gpu, "credscrl atlas");
        let glyph_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("credscrl glyphs"),
            layout: &glyph_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let glyph_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("credscrl glyphs"),
                bind_group_layouts: &[Some(&glyph_layout)],
                immediate_size: 0,
            });
        let max = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let glyph_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("credscrl glyphs"),
            layout: Some(&glyph_pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_glyph"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GlyphInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_glyph"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COVERAGE_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: max,
                        alpha: max,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("credscrl glyph instances"),
            size: (std::mem::size_of_val(instances) as u64).max(32),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&instance_buffer, 0, bytemuck::cast_slice(instances));

        Core {
            params,
            glyph_pipeline,
            glyph_bind,
            instances: instance_buffer,
            composite,
            layout,
            resources: owned,
            picture_sampler,
            coverage_layout,
            coverage: None,
            no_coverage,
        }
    }

    /// The composite's group 0 with `picture` (an [`PictureTexture`]'s view, or a stand-in) bound.
    fn picture_bind(&self, gpu: &Gpu, picture: &wgpu::TextureView) -> wgpu::BindGroup {
        let mut entries: Vec<wgpu::BindGroupEntry> = self
            .resources
            .iter()
            .map(|(binding, r)| wgpu::BindGroupEntry {
                binding: *binding,
                resource: r.binding(),
            })
            .collect();
        entries.push(wgpu::BindGroupEntry {
            binding: PICTURE_BINDING,
            resource: wgpu::BindingResource::TextureView(picture),
        });
        entries.push(wgpu::BindGroupEntry {
            binding: PICTURE_BINDING + 1,
            resource: wgpu::BindingResource::Sampler(&self.picture_sampler),
        });
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("credscrl composite"),
            layout: &self.layout,
            entries: &entries,
        })
    }

    fn coverage_bind(
        gpu: &Gpu,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("credscrl coverage"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(view),
            }],
        })
    }

    /// Writes `p`, records the glyph pass over `glyphs` (when not empty) into the coverage
    /// target, made at the output's size if it is not already, then the composite with group 0
    /// `picture` (from [`Core::picture_bind`]).
    fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        mut p: Params,
        glyphs: Range<u32>,
        picture: &wgpu::BindGroup,
    ) {
        let size = (target.width(), target.height());
        let text = !glyphs.is_empty();
        p.size[3] = f32::from(u8::from(text));
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        if text {
            if self.coverage.as_ref().is_none_or(|c| c.size != size) {
                let texture = coverage_texture(gpu, size);
                let view = texture.create_view(&Default::default());
                let bind = Self::coverage_bind(gpu, &self.coverage_layout, &view);
                self.coverage = Some(Coverage { size, view, bind });
            }
            let coverage = self.coverage.as_ref().expect("just made");
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("credscrl glyphs"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &coverage.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.glyph_pipeline);
            pass.set_bind_group(0, &self.glyph_bind, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, glyphs);
        }
        let coverage_bind = match (text, &self.coverage) {
            (true, Some(c)) => &c.bind,
            _ => &self.no_coverage,
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("credscrl composite"),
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
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, picture, &[]);
        pass.set_bind_group(COVERAGE_GROUP, coverage_bind, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// CRED's glyph quads, every screen's in order, and each screen's range. Line ℓ's pen starts
/// at `160 − ⌊w/2⌋` and advances `fonaw + 2`; its glyph row i sits at
/// `y = 1.2·s + 0.6·(16 + 42ℓ + i)`, stored at the hold (s = 100), the rise added per draw.
fn cred_instances(
    credits: &Credits,
    atlas: &srr_text::Atlas,
) -> (Vec<GlyphInstance>, Vec<Range<u32>>) {
    let mut all = Vec::new();
    let ranges = credits
        .screens
        .iter()
        .map(|screen| {
            let start = all.len() as u32;
            for (l, line) in screen.lines.iter().enumerate() {
                let width = credits.metrics.line_width(line);
                let mut x = TEXT_CENTRE - width / 2;
                let logical = TEXT_FIRST_LINE + TEXT_LINE_STEP * l;
                let y = ROW_UNITS * HOLD_SPLIT + 0.5 * ROW_UNITS * logical as f64;
                for &ch in line {
                    all.extend(instance(atlas, ch, [x as f64, y]));
                    x += credits.metrics.of(ch).1 + ADVANCE_GAP;
                }
            }
            start..all.len() as u32
        })
        .collect();
    (all, ranges)
}

/// One screen's replacement art, as [`CredPass::with_art`] takes it: the PNG's bytes.
pub type ArtBytes = Option<Cow<'static, [u8]>>;

/// The bundled art for the 21 screens: `assets/art/cred-NN.png` where the folder had it at
/// build time.
pub fn bundled_art() -> Vec<ArtBytes> {
    (0..SCREEN_COUNT)
        .map(|s| art::lookup(&format!("cred-{s:02}")).map(Cow::Borrowed))
        .collect()
}

/// What the screens' loads read, shared with the prefetch thread.
struct Shared {
    screens: Vec<Screen>,
    art: Vec<ArtBytes>,
}

/// One screen's picture worked out on the CPU (off the render thread when prefetched): its art
/// decoded and mipped (none: the index picture, decoded on the GPU at upload), and its backdrop
/// and gain, built from the art when there is some (review round 4) and else from the picture.
struct Prepared {
    screen: usize,
    art: Option<ArtLevels>,
    backdrop: Vec<u8>,
    gain: f32,
}

/// Prepares screen `s` of `shared`. Bundled art that does not decode is a build defect.
fn prepare(shared: &Shared, s: usize) -> Prepared {
    let (art, backdrop) = match &shared.art[s] {
        Some(png) => {
            let name = format!("cred-{s:02}");
            let size = (PICTURE_WIDTH as u32, PICTURE_HEIGHT as u32);
            let image = srr_picture::validate_art(png, size, true, art::allowed_scales(&name))
                .unwrap_or_else(|e| {
                    panic!("assets/art/{name}.png (replacement art) is unusable: {e:#}")
                });
            (Some(image.levels()), backdrop::build_from_art(&image))
        }
        None => (None, backdrop::build(&shared.screens[s])),
    };
    Prepared {
        screen: s,
        art,
        gain: backdrop::gain(&backdrop),
        backdrop,
    }
}

/// A screen's picture on the GPU and the composite's bind group that shows it.
struct Resident {
    screen: usize,
    picture: PictureTexture,
    bind: wgpu::BindGroup,
}

/// CRED's pass.
///
/// Smooth holds at most two screens' pictures on the GPU (review round 4): the one on screen and
/// the next, which a thread decodes during the current screen and which is uploaded as soon as
/// it is ready, so a screen change finds it there. A draw of any other screen (a seek) decodes
/// it on the spot. Classic reads only the index pictures and never loads a picture.
pub struct CredPass {
    core: Core,
    ranges: Vec<Range<u32>>,
    shared: Arc<Shared>,
    /// The index pictures (`Rg8Uint`, 21 layers), which classic reads and smooth decodes for a
    /// screen without art.
    index: wgpu::Texture,
    /// The 21 backdrops (`Rgba8Unorm`), each layer written when its screen is loaded.
    backdrops: wgpu::Texture,
    /// Each screen's backdrop gain, set when its screen is loaded.
    gains: Vec<f32>,
    enhancer: Option<PictureDecoder>,
    resident: Vec<Resident>,
    /// The screen the prefetch thread is preparing, and where its result arrives.
    pending: Option<(usize, Receiver<Prepared>)>,
    /// Group 0 with a 1 × 1 stand-in picture, for classic and for black frames.
    stand_in: wgpu::BindGroup,
    loads: Loads,
}

/// What [`CredPass`] has loaded, for tests and measurements.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loads {
    /// Pictures uploaded (each screen's load counts once).
    pub uploads: u32,
    /// Of those, the ones prepared on the render thread (a seek, or a prefetch not ready).
    pub on_the_spot: u32,
    /// The longest upload (the GPU half only), in seconds.
    pub longest_upload: f64,
}

/// Classic's recomposed offset: `x` in whole original pixels or rows, rounded away from the
/// hold (`sign(x)·⌈|x|⌉`), so a quantised slide or rise never shows more than the real one
/// (ruling candidate CR-M2: with `⌊rise·k_y⌋` the 9:16 caption's first row shows at τ 3).
/// At 4:3 (k_x = k_y = 1) the offsets are whole and this is the identity; at 16:9 the rise
/// is whole and the slide `dx·k_x` lands at most one pixel further out than a floor.
pub fn classic_offset(x: f64) -> i32 {
    (x.signum() * x.abs().ceil()) as i32
}

impl CredPass {
    /// [`CredPass::with_art`] with the bundled art ([`bundled_art`]).
    pub fn new(gpu: &Gpu, credits: &Credits) -> CredPass {
        CredPass::with_art(gpu, credits, bundled_art())
    }

    /// Uploads the 21 index pictures and caption planes and the palettes, and builds CRED's
    /// atlas and instances. `art` holds each screen's replacement art (21 entries; `None`: the
    /// screen's own picture). Nothing of it is decoded until smooth draws its screen.
    pub fn with_art(gpu: &Gpu, credits: &Credits, art: Vec<ArtBytes>) -> CredPass {
        let layers = SCREEN_COUNT as u32;
        assert_eq!(credits.screens.len(), SCREEN_COUNT);
        assert_eq!(art.len(), SCREEN_COUNT, "one art entry a screen");
        let pictures: Vec<u8> = credits
            .screens
            .iter()
            .flat_map(|s| {
                let background = backdrop::background(s);
                s.picture
                    .iter()
                    .zip(background)
                    .flat_map(|(&p, bg)| [p, u8::from(!bg)])
                    .collect::<Vec<u8>>()
            })
            .collect();
        let (index, pictures) = array_texture(
            gpu,
            "cred pictures",
            (PICTURE_WIDTH as u32, PICTURE_HEIGHT as u32, layers),
            wgpu::TextureFormat::Rg8Uint,
            2,
            &pictures,
        );
        let captions: Vec<u8> = credits
            .screens
            .iter()
            .flat_map(|s| {
                (0..CAPTION_PLANE_ROWS).flat_map(move |r| {
                    let line = 2 * r;
                    debug_assert!(line < CAPTION_LINES);
                    s.caption[line * LINE_LEN..][..LINE_LEN].iter().copied()
                })
            })
            .collect();
        let captions = array_texture(
            gpu,
            "cred captions",
            (LINE_LEN as u32, CAPTION_PLANE_ROWS as u32, layers),
            wgpu::TextureFormat::R8Uint,
            1,
            &captions,
        )
        .1;
        let palettes: Vec<u32> = credits
            .screens
            .iter()
            .flat_map(|s| {
                s.palette
                    .iter()
                    .map(|&[r, g, b]| u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16))
            })
            .collect();
        let palettes = storage_buffer(gpu, "cred palettes", &palettes);
        let (backdrops, backdrop_view) = array_texture(
            gpu,
            "cred backdrops",
            (PICTURE_WIDTH as u32, PICTURE_HEIGHT as u32, layers),
            wgpu::TextureFormat::Rgba8Unorm,
            4,
            &vec![0; PICTURE_WIDTH * PICTURE_HEIGHT * 4 * SCREEN_COUNT],
        );
        let sampler = linear_clamp(gpu, "cred backdrops");

        let atlas = glyphs::cred_atlas(credits);
        let (instances, ranges) = cred_instances(credits, &atlas);
        let uint = wgpu::TextureSampleType::Uint;
        let array = wgpu::TextureViewDimension::D2Array;
        let core = Core::new(
            gpu,
            "cred",
            &atlas,
            &instances,
            "fs_cred",
            &[
                texture_entry(3, uint, array),
                texture_entry(4, uint, array),
                storage_entry(5),
                texture_entry(
                    6,
                    wgpu::TextureSampleType::Float { filterable: true },
                    array,
                ),
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
            vec![
                (3, Resource::View(pictures)),
                (4, Resource::View(captions)),
                (5, Resource::Buffer(palettes)),
                (6, Resource::View(backdrop_view)),
                (7, Resource::Sampler(sampler)),
            ],
        );
        let stand_in = core.picture_bind(gpu, &stand_in_picture(gpu, "cred no picture"));
        CredPass {
            core,
            ranges,
            shared: Arc::new(Shared {
                screens: credits.screens.clone(),
                art,
            }),
            index,
            backdrops,
            gains: vec![0.0; SCREEN_COUNT],
            enhancer: None,
            resident: Vec::new(),
            pending: None,
            stand_in,
            loads: Loads::default(),
        }
    }

    /// The screens whose pictures are on the GPU, in the order they were loaded.
    pub fn resident_screens(&self) -> Vec<usize> {
        self.resident.iter().map(|r| r.screen).collect()
    }

    /// The GPU memory the resident pictures take, in bytes.
    pub fn resident_bytes(&self) -> u64 {
        self.resident.iter().map(|r| r.picture.bytes()).sum()
    }

    /// What has been loaded so far.
    pub fn loads(&self) -> Loads {
        self.loads
    }

    /// Loads screen `s`'s picture now (and starts the next one's prefetch), as smooth's first
    /// draw of it would: `Cred::prepare` loads screen 0 so the part's first frame does not.
    pub fn preload(&mut self, gpu: &Gpu, s: usize) {
        self.ensure(gpu, s);
    }

    /// Whether screen `s`'s picture is on the GPU.
    fn has(&self, s: usize) -> bool {
        self.resident.iter().any(|r| r.screen == s)
    }

    /// Makes screen `s`'s picture resident (keeping only it and the next), and starts or
    /// collects the next screen's prefetch.
    fn ensure(&mut self, gpu: &Gpu, s: usize) {
        self.resident.retain(|r| r.screen == s || r.screen == s + 1);
        if !self.has(s) {
            let prepared = match self.pending.take() {
                // The prefetch is under way: wait for it (it is the shorter way).
                Some((p, rx)) if p == s => rx.recv().ok(),
                other => {
                    self.pending = other;
                    None
                }
            }
            .unwrap_or_else(|| prepare(&self.shared, s));
            self.loads.on_the_spot += 1;
            self.upload(gpu, prepared);
        }
        let next = s + 1;
        if next >= SCREEN_COUNT || self.has(next) {
            return;
        }
        match &self.pending {
            Some((p, rx)) if *p == next => {
                if let Ok(prepared) = rx.try_recv() {
                    self.pending = None;
                    self.upload(gpu, prepared);
                }
            }
            _ => {
                let (tx, rx) = mpsc::channel();
                let shared = Arc::clone(&self.shared);
                let spawned = std::thread::Builder::new()
                    .name("cred prefetch".into())
                    .spawn(move || {
                        // A receiver that has moved on is not an error.
                        let _ = tx.send(prepare(&shared, next));
                    });
                // Without a thread the next screen is loaded on the spot when it comes.
                self.pending = spawned.is_ok().then_some((next, rx));
            }
        }
    }

    /// Puts `p` on the GPU: its backdrop layer and gain, and its picture (the art, or the
    /// index picture decoded through its palette).
    fn upload(&mut self, gpu: &Gpu, p: Prepared) {
        let started = Instant::now();
        let s = p.screen;
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.backdrops,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: s as u32,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &p.backdrop,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(PICTURE_WIDTH as u32 * 4),
                rows_per_image: Some(PICTURE_HEIGHT as u32),
            },
            wgpu::Extent3d {
                width: PICTURE_WIDTH as u32,
                height: PICTURE_HEIGHT as u32,
                depth_or_array_layers: 1,
            },
        );
        self.gains[s] = p.gain;
        let picture = match &p.art {
            Some(levels) => PictureTexture::from_levels(gpu, levels),
            None => self.decode_index(gpu, s),
        };
        let bind = self.core.picture_bind(gpu, picture.view());
        self.resident.push(Resident {
            screen: s,
            picture,
            bind,
        });
        self.loads.uploads += 1;
        self.loads.longest_upload = self
            .loads
            .longest_upload
            .max(started.elapsed().as_secs_f64());
    }

    /// Screen `s`'s picture decoded at its own size (sharp-pixels spec §4.5). The enhancer's
    /// index `i` reads the screen's palette entry `i + 16`, the drawn colour's offset.
    fn decode_index(&mut self, gpu: &Gpu, s: usize) -> PictureTexture {
        let size = (PICTURE_WIDTH as u32, PICTURE_HEIGHT as u32);
        let enhancer = self
            .enhancer
            .get_or_insert_with(|| PictureDecoder::new(gpu));
        let layer = self.index.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2),
            base_array_layer: s as u32,
            array_layer_count: Some(1),
            ..Default::default()
        });
        let out = PictureTexture::new(gpu, size);
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("cred decode"),
            });
        enhancer.run(
            gpu,
            &mut enc,
            &Input {
                index: &layer,
                size,
                mask: MaskRule::Green,
                cutout: true,
            },
            &Palette::from_6bit(&self.shared.screens[s].palette).shifted(PICTURE_COLOUR_OFFSET),
            &out,
        );
        gpu.queue.submit([enc.finish()]);
        out
    }

    /// Draws `state` over the whole of `target.view` (single-sample), framed by `frame`
    /// (the target's size). Classic quantises the offsets to whole original pixels and rows;
    /// smooth draws them as they are, with the caption's glyphs and the backdrop. A parked
    /// state is black. A target with no pixels records nothing.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &cred::State,
        frame: &Framing,
        style: Style,
    ) {
        let size = (target.width(), target.height());
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let shows_picture = style == Style::Smooth && !state.parked;
        if shows_picture {
            self.ensure(gpu, state.screen);
        }
        let (p, glyphs) = self.params(state, frame, size, style);
        let bind = match self.resident.iter().find(|r| r.screen == state.screen) {
            Some(r) if shows_picture => &r.bind,
            _ => &self.stand_in,
        };
        self.core.draw(gpu, enc, target, p, glyphs, bind);
    }

    fn params(
        &self,
        state: &cred::State,
        frame: &Framing,
        size: (u32, u32),
        style: Style,
    ) -> (Params, Range<u32>) {
        let view = cred_transform(frame);
        let mut p = Params::new(view, size, style);
        if state.parked {
            return (p, 0..0);
        }
        let (w_units, h_units) = frame.fit_inside(CRED_FIT.0, CRED_FIT.1);
        let (k_x, k_y) = cred::anchors(w_units, h_units);
        p.mode[1] = 1;
        p.mode[2] = state.screen as i32;
        if style == Style::Classic {
            p.ints = [
                classic_offset(state.dx * k_x),
                classic_offset(state.rise * k_y),
                0,
                0,
            ];
            return (p, 0..0);
        }
        let left = PICTURE_LEFT + state.dx * k_x;
        let out_left = f64::from(view[2]);
        let share = backdrop::share(left, out_left, out_left + w_units);
        p.motion = [
            left as f32,
            self.gains[state.screen] * share as f32,
            (w_units / PICTURE_WIDTH as f64) as f32,
            (h_units / (PICTURE_HEIGHT as f64 * ROW_UNITS)) as f32,
        ];
        let rise = ROW_UNITS * state.rise * k_y;
        // The decoded picture's level of detail: (its scale, 1 unless art) texels per source texel
        // across the larger of an output pixel's two footprints.
        let scale = self
            .resident
            .iter()
            .find(|r| r.screen == state.screen)
            .map_or(1.0, |r| f64::from(r.picture.scale()));
        let lod = (scale * f64::from(view[0]).max(f64::from(view[1]) / ROW_UNITS))
            .log2()
            .max(0.0);
        p.glyph = [0.0, rise as f32, lod as f32, 0.0];
        // Nothing of the caption can be on screen once its first line's top is past the
        // bottom edge.
        let bottom = f64::from(view[3]) + h_units;
        let on = cred::first_line_top(HOLD_SPLIT + state.rise, k_y) < bottom;
        let glyphs = if on {
            self.ranges[state.screen].clone()
        } else {
            0..0
        };
        (p, glyphs)
    }
}

/// One ENDSCRL line with ink: its glyph instances and its first and last ink rows.
#[derive(Clone, Debug, PartialEq)]
struct InkLine {
    instances: Range<u32>,
    first_ink: usize,
    last_ink: usize,
}

/// ENDSCRL's glyph quads, line by line (pen x from `tstart`, advancing `fonaw + 2`; the
/// line's font row 0 at `y = 1.2·start_row`, the scroll added per draw), and the lines that
/// have ink.
fn endscrl_instances(
    scroller: &Scroller,
    atlas: &srr_text::Atlas,
) -> (Vec<GlyphInstance>, Vec<InkLine>) {
    let mut all = Vec::new();
    let mut lines = Vec::new();
    for line in &scroller.lines {
        let start = all.len() as u32;
        let mut x = line.tstart as f64;
        let y = ROW_UNITS * line.start_row as f64;
        for &ch in &line.chars {
            all.extend(instance(atlas, ch, [x, y]));
            x += (scroller.metrics.of(ch).1 + ADVANCE_GAP) as f64;
        }
        let rows = line.start_row..line.start_row + line.rows;
        let inked = |g: &usize| scroller.rows[*g].iter().any(|&v| v != 0);
        let (Some(first_ink), Some(last_ink)) =
            (rows.clone().find(inked), rows.clone().rev().find(inked))
        else {
            continue;
        };
        if start < all.len() as u32 {
            lines.push(InkLine {
                instances: start..all.len() as u32,
                first_ink,
                last_ink,
            });
        }
    }
    (all, lines)
}

/// The instances of the lines with an ink row g on screen, `v·(s − 1) − H < g < 1 + v·(s − 1)`
/// (row g covers output rows `[H − d, H − d + 1)`, `d = 1 + v·(s − 1) − g`): by binary search
/// over the lines' ink rows, which rise with the line.
fn visible(lines: &[InkLine], s: f64, v: f64, h: f64) -> Range<u32> {
    let hi = 1.0 + v * (s - 1.0);
    let lo = hi - 1.0 - h;
    let first = lines.partition_point(|l| l.last_ink as f64 <= lo);
    let end = lines.partition_point(|l| (l.first_ink as f64) < hi);
    if first >= end {
        return 0..0;
    }
    lines[first].instances.start..lines[end - 1].instances.end
}

/// ENDSCRL's pass.
pub struct EndscrlPass {
    core: Core,
    /// Group 0, with a stand-in picture.
    picture: wgpu::BindGroup,
    lines: Vec<InkLine>,
    rows: usize,
    last_ink_row: usize,
}

impl EndscrlPass {
    /// Uploads the rows, 2-bit packed, and builds ENDSCRL's atlas and instances.
    pub fn new(gpu: &Gpu, scroller: &Scroller) -> EndscrlPass {
        let words: Vec<u32> = scroller
            .rows
            .iter()
            .flat_map(|row| {
                row.chunks(16).map(|px| {
                    px.iter()
                        .enumerate()
                        .fold(0u32, |w, (i, &v)| w | (u32::from(v.min(3)) << (2 * i)))
                })
            })
            .collect();
        assert_eq!(words.len(), scroller.rows.len() * ROW_WORDS);
        let rows = storage_buffer(gpu, "endscrl rows", &words);
        let atlas = glyphs::endscrl_atlas(scroller);
        let (instances, lines) = endscrl_instances(scroller, &atlas);
        let core = Core::new(
            gpu,
            "endscrl",
            &atlas,
            &instances,
            "fs_endscrl",
            &[storage_entry(8)],
            vec![(8, Resource::Buffer(rows))],
        );
        // ENDSCRL shows no picture; the composite's binding gets a 1 × 1 stand-in.
        let picture = core.picture_bind(gpu, &stand_in_picture(gpu, "endscrl no picture"));
        EndscrlPass {
            core,
            picture,
            lines,
            rows: scroller.rows.len(),
            last_ink_row: scroller.last_ink_row,
        }
    }

    /// Draws the scroll after `steps` steps (classic: whole, [`endscrl::steps`]; smooth:
    /// [`endscrl::smooth_steps`]) over the whole of `target.view`, framed by `frame`. A target
    /// with no pixels records nothing.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        steps: f64,
        frame: &Framing,
        style: Style,
    ) {
        let size = (target.width(), target.height());
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let (p, glyphs) = self.params(steps, frame, size, style);
        self.core.draw(gpu, enc, target, p, glyphs, &self.picture);
    }

    fn params(
        &self,
        s: f64,
        frame: &Framing,
        size: (u32, u32),
        style: Style,
    ) -> (Params, Range<u32>) {
        let view = endscrl_transform(frame);
        let mut p = Params::new(view, size, style);
        let h = endscrl_height_rows(frame);
        let v = endscrl::rate_for(h, self.last_ink_row);
        p.motion[0] = (f64::from(view[1]) / ROW_UNITS) as f32;
        if style == Style::Classic {
            let n = s.floor();
            if n >= 1.0 {
                p.mode[1] = 1;
                p.ints = [
                    endscrl::classic_lead(n as i64, v) as i32,
                    self.rows as i32,
                    0,
                    0,
                ];
            }
            return (p, 0..0);
        }
        let glyphs = visible(&self.lines, s, v, h);
        p.mode[1] = i32::from(!glyphs.is_empty());
        p.glyph = [
            0.0,
            (ENDSCRL_BOTTOM - ROW_UNITS * (1.0 + v * (s - 1.0))) as f32,
            0.0,
            0.0,
        ];
        (p, glyphs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_offsets_round_away_from_the_hold() {
        assert_eq!(classic_offset(0.0), 0);
        assert_eq!(classic_offset(92.0), 92);
        assert_eq!(classic_offset(-60.0), -60);
        assert_eq!(classic_offset(181.63), 182);
        assert_eq!(classic_offset(-70.01), -71);
        // CRED 9:16 at τ 3 (s = 192): the caption's first line top stays below the bottom.
        let (w, h) = (256.0, 256.0 * 16.0 / 9.0);
        let (_, k_y) = cred::anchors(w, h);
        let rise = f64::from(classic_offset(92.0 * k_y));
        let top = cred::first_line_top(HOLD_SPLIT + rise, 1.0);
        assert!(top >= 120.0 + h / 2.0, "{top}");
    }

    fn frame(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    #[test]
    fn the_transforms_fit_and_anchor() {
        // 4:3: one original pixel per 5 × 6 output pixels at 1600 × 1200.
        assert_eq!(cred_transform(&frame(1600, 1200)), [0.2, 0.2, 0.0, 0.0]);
        assert_eq!(
            endscrl_transform(&frame(1920, 1440)),
            [1.0 / 3.0, 1.0 / 3.0, 0.0, 0.0]
        );
        // 16:9 CRED is height-limited, 9:16 width-limited at 256.
        let [k, _, cx, cy] = cred_transform(&frame(320, 180));
        assert!((k - 240.0 / 180.0).abs() < 1e-6 && cy == 0.0);
        assert!((cx - (160.0 - 213.333_33)).abs() < 1e-3);
        let [k, _, cx, cy] = cred_transform(&frame(180, 320));
        assert!((k - 256.0 / 180.0).abs() < 1e-6 && cx == 32.0);
        assert!((f64::from(cy) - (120.0 - 0.5 * 256.0 * 16.0 / 9.0)).abs() < 1e-3);
        // ENDSCRL's bottom edge is units 480 in every shape.
        for (w, h) in [
            (320, 180),
            (180, 320),
            (3840, 2160),
            (2160, 3840),
            (640, 480),
        ] {
            let [_, ky, _, cy] = endscrl_transform(&frame(w, h));
            assert!((f64::from(cy) + f64::from(ky) * f64::from(h) - 480.0).abs() < 1e-3);
        }
        assert_eq!(endscrl_height_rows(&frame(640, 480)), 400.0);
        assert!((endscrl_height_rows(&frame(180, 320)) - 8000.0 / 9.0).abs() < 1e-9);
    }

    #[test]
    fn the_ndc_inverts_the_view() {
        for (w, h) in [(320, 180), (180, 320)] {
            let view = cred_transform(&frame(w, h));
            let n = ndc(view, w, h);
            for (px, py) in [(0.0f32, 0.0f32), (w as f32, h as f32), (17.5, 33.25)] {
                let u = [px * view[0] + view[2], py * view[1] + view[3]];
                let x = u[0] * n[0] + n[2];
                let y = u[1] * n[1] + n[3];
                assert!((x - (2.0 * px / w as f32 - 1.0)).abs() < 1e-4);
                assert!((y - (1.0 - 2.0 * py / h as f32)).abs() < 1e-4);
            }
        }
    }

    /// Every glyph quad holds its ink with at least 2 units to spare, and CRED's quads are
    /// exactly the caption memory's inked glyph runs.
    #[test]
    fn the_glyph_quads_hold_their_ink() {
        let credits = Credits::new().unwrap();
        let atlas = glyphs::cred_atlas(&credits);
        let (all, ranges) = cred_instances(&credits, &atlas);
        assert_eq!(ranges.len(), SCREEN_COUNT);
        assert_eq!(ranges.last().unwrap().end as usize, all.len());
        let inked: usize = credits
            .screens
            .iter()
            .flat_map(|s| s.lines.iter().flatten())
            .filter(|&&ch| atlas.cells[usize::from(ch)].is_some())
            .count();
        assert_eq!(all.len(), inked);
        // Screen 0's first glyph: the line's pen at 160 − ⌊205/2⌋ = 58, logical line 16.
        let first = all[ranges[0].start as usize];
        let ch = credits.screens[0].lines[0][0];
        let cell = atlas.cells[usize::from(ch)].unwrap();
        assert!((f64::from(first.quad[0] - cell.origin[0]) - 58.0).abs() < 1e-4);
        assert!((f64::from(first.quad[1] - cell.origin[1]) - (120.0 + 0.6 * 16.0)).abs() < 1e-4);
        for q in &all {
            assert!(q.quad[2] >= 6.0 && q.quad[3] >= 18.0 + 4.0, "{q:?}");
        }

        let scroller = Scroller::new().unwrap();
        let atlas = glyphs::endscrl_atlas(&scroller);
        let (all, lines) = endscrl_instances(&scroller, &atlas);
        assert_eq!(all.len(), 4_034, "the inked glyph instances");
        assert_eq!(lines.len(), 267, "the lines with ink");
        assert_eq!(lines.last().unwrap().last_ink, 10_774);
        assert!(lines.windows(2).all(|w| w[0].last_ink < w[1].first_ink));
    }

    #[test]
    fn the_visible_lines_are_the_on_screen_ink() {
        let scroller = Scroller::new().unwrap();
        let atlas = glyphs::endscrl_atlas(&scroller);
        let (_, lines) = endscrl_instances(&scroller, &atlas);
        for h in [400.0, 8000.0 / 9.0] {
            let v = endscrl::rate(h);
            // Nothing before the first step, nothing once the last ink row has left.
            assert_eq!(visible(&lines, 0.0, v, h), 0..0);
            assert_eq!(visible(&lines, 11_175.0, v, h), 0..0, "H {h}");
            assert_ne!(visible(&lines, 11_174.0, v, h), 0..0, "H {h}");
            // By brute force at a few steps.
            for s in [1.0, 37.5, 2_499.0, 6_000.25, 11_100.0] {
                let hi = 1.0 + v * (s - 1.0);
                let lo = hi - 1.0 - h;
                let want: Vec<&InkLine> = lines
                    .iter()
                    .filter(|l| (l.last_ink as f64) > lo && (l.first_ink as f64) < hi)
                    .collect();
                let got = visible(&lines, s, v, h);
                match (want.first(), want.last()) {
                    (Some(a), Some(b)) => {
                        assert_eq!(got, a.instances.start..b.instances.end, "s {s}")
                    }
                    _ => assert_eq!(got, 0..0),
                }
            }
        }
    }
}
