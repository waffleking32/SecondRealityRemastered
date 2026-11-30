//! ALKU's GPU side (spec §4.6, §4.10): one full-screen pass into the target's
//! resolved `view`, single-sample.
//!
//! Classic is the CPU reference's rules ([`crate::reference`]) in `u32`/`i32`
//! WGSL: the seven level masks are an `R8Uint` 320 × 400 array texture, the
//! panorama and its palette come from [`landscape::LandscapeGpu`], and o, k,
//! a and j are whole numbers from ⌊t⌋.
//!
//! Smooth (spec §4.7) first draws the active block's glyphs, while any text
//! is visible, into an output-size `R16Float` coverage target: one instanced
//! quad per [`text::Glyph`](crate::text::Glyph), each its distance-field
//! atlas cell (`glyphs.wgsl`), blended with `Max`. The composite then reads
//! that coverage α per pixel: a card is α·f, and over the landscape (the
//! canvas at smooth's continuous pan, encoded and faded in display units) the
//! text is the screen blend e + α·f_t·(1 − e), then decoded.

use bytemuck::{Pod, Zeroable};
use landscape::LandscapeGpu;
use landscape::gpu::LANDSCAPE_GROUP;
use srr_core::Style;
use srr_gpu::{COLOR_FORMAT, Gpu, Target};

use crate::Data;
use crate::text::{Block, HEIGHT, WIDTH};
use crate::timeline::AlkuState;

/// Maps the original screen, u ∈ [0, 320) and v ∈ [−30, 210) (lines 0–399),
/// onto a whole 320 × 400 target: one target pixel per original pixel.
pub const ORIGINAL_GRID: [f32; 4] = [2.0 / 320.0, -2.0 / 240.0, -1.0, 0.75];
/// The same screen onto a 320 × 200 target: one target pixel per row of
/// U2A's page, which holds band row 0 in its row 25.
pub const HOLD_GRID: [f32; 4] = ORIGINAL_GRID;

/// Screen line l's v (spec §4.1): v = 0.6·(l − 50).
const LINE_UNITS: f32 = 0.6;
const BAND_TOP_LINE: i32 = 50;
/// The coverage target's format.
const COVERAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R16Float;

/// The phase codes in [`Params::state`].
const BLACK: i32 = 0;
const CARD: i32 = 1;
const LANDSCAPE: i32 = 2;

/// The uniform block (see `alku.wgsl`'s `U`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct Params {
    /// Reference units to NDC: sx, sy, ox, oy.
    xform: [f32; 4],
    /// Width, height, the canvas's level of detail, 1 = smooth.
    misc: [f32; 4],
    /// Phase, mask layer (−1 none), the card's multiplier a (a6, or 64 − a6
    /// fading out), 1 when smooth's coverage target holds this frame's text.
    state: [i32; 4],
    /// Classic's o, k (0–128), j (0–64), unused.
    land: [i32; 4],
    /// Smooth's o, picture fade, text fade, card fade.
    smooth: [f32; 4],
}

impl Params {
    fn new(state: &AlkuState, xform: [f32; 4], size: (u32, u32), style: Style) -> Params {
        let (w, h) = size;
        let mut p = Params {
            xform,
            misc: [
                w as f32,
                h as f32,
                landscape::canvas_lod(xform, w),
                f32::from(u8::from(style == Style::Smooth)),
            ],
            state: [BLACK, -1, 0, 0],
            ..Default::default()
        };
        match *state {
            AlkuState::Black => {}
            AlkuState::Card {
                card,
                a6,
                f,
                fading_out,
            } => {
                let a = if fading_out { 64 - a6 } else { a6 } as i32;
                p.state = [CARD, card as i32, a, 0];
                p.smooth[3] = f;
            }
            AlkuState::Landscape {
                o, k, fade, text, ..
            } => {
                let (layer, j, f_t) =
                    text.map_or((-1, 0, 0.0), |(n, j, f_t)| (3 + n as i32, j as i32, f_t));
                p.state = [LANDSCAPE, layer, 0, 0];
                p.land = [o.floor() as i32, k as i32, j, 0];
                p.smooth = [o, fade, f_t, 0.0];
            }
        }
        p
    }
}

/// One glyph quad (`glyphs.wgsl`'s instance attributes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct GlyphInstance {
    /// The padded cell's top-left (u, v) and size, in reference units.
    quad: [f32; 4],
    /// Its texels in normalised atlas coordinates: x, y, width, height.
    rect: [f32; 4],
}

/// Every block's glyph quads, in [`Block::ALL`] order, and each block's
/// instance range.
fn glyph_instances(data: &Data) -> (Vec<GlyphInstance>, [std::ops::Range<u32>; 7]) {
    let atlas = &data.atlas;
    let (aw, ah) = (atlas.width as f32, atlas.height as f32);
    let mut all = Vec::new();
    let ranges = std::array::from_fn(|i| {
        let start = all.len() as u32;
        for g in &data.glyphs[i] {
            let cell = atlas.cells[usize::from(g.ch)]
                .unwrap_or_else(|| panic!("glyph {:#04x} has no atlas cell", g.ch));
            let ink = [g.x as f32, LINE_UNITS * (g.line - BAND_TOP_LINE) as f32];
            let [x, y, w, h] = cell.rect.map(|v| v as f32);
            all.push(GlyphInstance {
                quad: [
                    ink[0] + cell.origin[0],
                    ink[1] + cell.origin[1],
                    cell.size[0],
                    cell.size[1],
                ],
                rect: [x / aw, y / ah, w / aw, h / ah],
            });
        }
        start..all.len() as u32
    });
    (all, ranges)
}

/// The block whose text `state` shows with a fade above 0 (smooth only), and
/// that fade.
fn visible_text(state: &AlkuState) -> Option<(Block, f32)> {
    let (block, f) = match *state {
        AlkuState::Card { card, f, .. } => (Block::Card(card as u8), f),
        AlkuState::Landscape {
            text: Some((n, _, f_t)),
            ..
        } => (Block::Batch(n as u8), f_t),
        _ => return None,
    };
    (f > 0.0).then_some((block, f))
}

/// The coverage target at one output size, and the composite's bind group
/// that reads it.
struct Coverage {
    size: (u32, u32),
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    bind: wgpu::BindGroup,
}

/// The pass: its pipelines, uniforms, masks, glyphs and the landscape.
pub struct AlkuPass {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    bind: wgpu::BindGroup,
    landscape: LandscapeGpu,
    glyph_pipeline: wgpu::RenderPipeline,
    glyph_bind: wgpu::BindGroup,
    instances: wgpu::Buffer,
    ranges: [std::ops::Range<u32>; 7],
    coverage_layout: wgpu::BindGroupLayout,
    /// Smooth's coverage target, created lazily per output size.
    coverage: Option<Coverage>,
    /// A 1 × 1 stand-in the composite binds when it reads no coverage.
    no_coverage: wgpu::BindGroup,
}

fn coverage_texture(gpu: &Gpu, (w, h): (u32, u32)) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("alku coverage"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: COVERAGE_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn coverage_bind(
    gpu: &Gpu,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("alku coverage"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
        }],
    })
}

/// The composite's group for the coverage target.
const COVERAGE_GROUP: u32 = 2;

impl AlkuPass {
    /// Builds the pipeline and uploads the masks and the landscape.
    pub fn new(gpu: &Gpu, data: &Data) -> AlkuPass {
        let device = &gpu.device;
        let landscape = LandscapeGpu::new(gpu, &data.panorama, &data.canvas);
        let source = landscape::shader(include_str!("alku.wgsl"));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("alku"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("alku params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let layers = data.masks.len() as u32;
        let size = wgpu::Extent3d {
            width: WIDTH as u32,
            height: HEIGHT as u32,
            depth_or_array_layers: layers,
        };
        let masks = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("alku masks"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bytes: Vec<u8> = data.masks.iter().flatten().copied().collect();
        assert_eq!(bytes.len(), WIDTH * HEIGHT * layers as usize, "mask sizes");
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &masks,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH as u32),
                rows_per_image: Some(HEIGHT as u32),
            },
            size,
        );
        let masks_view = masks.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("alku"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("alku"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&masks_view),
                },
            ],
        });
        assert_eq!(LANDSCAPE_GROUP, 1, "alku's group 0, the landscape's 1");
        let coverage_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("alku coverage"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("alku"),
            bind_group_layouts: &[
                Some(&layout),
                Some(landscape.layout()),
                Some(&coverage_layout),
            ],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("alku"),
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
        let no_coverage = coverage_bind(
            gpu,
            &coverage_layout,
            &coverage_texture(gpu, (1, 1)).create_view(&Default::default()),
        );

        let (glyph_pipeline, glyph_bind) = glyph_pipeline(gpu, data, &params, &landscape);
        let (all, ranges) = glyph_instances(data);
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("alku glyphs"),
            size: (std::mem::size_of_val(all.as_slice()) as u64).max(16),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&instances, 0, bytemuck::cast_slice(&all));

        AlkuPass {
            pipeline,
            params,
            bind,
            landscape,
            glyph_pipeline,
            glyph_bind,
            instances,
            ranges,
            coverage_layout,
            coverage: None,
            no_coverage,
        }
    }

    /// Makes the coverage target `size`, if it is not already.
    fn ensure_coverage(&mut self, gpu: &Gpu, size: (u32, u32)) -> &Coverage {
        if self.coverage.as_ref().is_none_or(|c| c.size != size) {
            let texture = coverage_texture(gpu, size);
            let view = texture.create_view(&Default::default());
            let bind = coverage_bind(gpu, &self.coverage_layout, &view);
            self.coverage = Some(Coverage {
                size,
                texture,
                view,
                bind,
            });
        }
        self.coverage.as_ref().expect("just made")
    }

    /// Records the glyph pass: `block`'s glyphs into the coverage target,
    /// cleared to 0. The uniforms (the xform) must already be written.
    fn record_glyphs(
        &self,
        enc: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        block: Block,
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("alku glyphs"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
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
        pass.draw(0..4, self.ranges[block.index()].clone());
    }

    /// Smooth's coverage α at `state` in a `size` frame through `xform`, read
    /// back row-major (for tests and diagnostics): all 0 when no text is
    /// visible.
    pub fn coverage(
        &mut self,
        gpu: &Gpu,
        state: &AlkuState,
        xform: [f32; 4],
        size: (u32, u32),
    ) -> Vec<f32> {
        let (w, h) = size;
        let Some((block, _)) = visible_text(state) else {
            return vec![0.0; (w * h) as usize];
        };
        let p = Params::new(state, xform, size, Style::Smooth);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        self.ensure_coverage(gpu, size);
        let coverage = self.coverage.as_ref().expect("made");
        let row = (w * 2).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("alku coverage readback"),
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("alku coverage"),
            });
        self.record_glyphs(&mut enc, &coverage.view, block);
        enc.copy_texture_to_buffer(
            coverage.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let submission = gpu.queue.submit([enc.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| {
            r.expect("map coverage readback");
        });
        gpu.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .expect("device poll failed");
        let bytes = buffer.get_mapped_range(..).expect("mapped range");
        let mut out = Vec::with_capacity((w * h) as usize);
        for r in 0..h as usize {
            let line = &bytes[r * row as usize..][..w as usize * 2];
            out.extend(
                line.chunks(2)
                    .map(|b| srr_gpu::f16::f16_to_f32(u16::from_le_bytes([b[0], b[1]]))),
            );
        }
        out
    }

    /// Draws `state` over the whole of `target.view` (single-sample), with
    /// `xform` from reference units to NDC ([`landscape::band_transform`],
    /// [`ORIGINAL_GRID`] or [`HOLD_GRID`]). A target with no pixels records
    /// nothing.
    ///
    /// The uniforms are written with the queue, so draw at most once per
    /// submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &AlkuState,
        xform: [f32; 4],
        style: Style,
    ) {
        let size = (target.width(), target.height());
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        debug_assert!(
            style != Style::Smooth || isotropic(xform, size),
            "smooth's glyph pass needs an isotropic view, got {xform:?} at {size:?}"
        );
        let mut p = Params::new(state, xform, size, style);
        let text = (style == Style::Smooth)
            .then(|| visible_text(state))
            .flatten();
        p.state[3] = i32::from(text.is_some());
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        if let AlkuState::Landscape { clock, .. } = *state {
            self.landscape.set_clock(gpu, clock);
        }
        if let Some((block, _)) = text {
            self.ensure_coverage(gpu, size);
            let coverage = self.coverage.as_ref().expect("made");
            self.record_glyphs(enc, &coverage.view, block);
        }
        let coverage_bind = match (&text, &self.coverage) {
            (Some(_), Some(c)) => &c.bind,
            _ => &self.no_coverage,
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("alku"),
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
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_bind_group(LANDSCAPE_GROUP, self.landscape.bind_group(), &[]);
        pass.set_bind_group(COVERAGE_GROUP, coverage_bind, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// Whether `xform` at `size` maps one output pixel to the same number of units
/// across and down, as `band_transform` does: the glyph pass's pixel scale
/// (`glyphs.wgsl`'s `units_per_px`) is exact only then.
fn isotropic(xform: [f32; 4], (w, h): (u32, u32)) -> bool {
    let across = xform[0].abs() * w as f32;
    let down = xform[1].abs() * h as f32;
    (across - down).abs() <= 1e-4 * across.max(down)
}

/// The glyph pass's pipeline (`glyphs.wgsl`) and its bind group: `params`
/// (its leading xform), the atlas and the landscape's linear clamp sampler.
fn glyph_pipeline(
    gpu: &Gpu,
    data: &Data,
    params: &wgpu::Buffer,
    landscape: &LandscapeGpu,
) -> (wgpu::RenderPipeline, wgpu::BindGroup) {
    let device = &gpu.device;
    let atlas = &data.atlas;
    let size = wgpu::Extent3d {
        width: atlas.width.max(1),
        height: atlas.height.max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("alku atlas"),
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
    let view = texture.create_view(&Default::default());
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("alku glyphs"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    });
    let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("alku glyphs"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(landscape.linear_clamp()),
            },
        ],
    });
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("alku glyphs"),
        source: wgpu::ShaderSource::Wgsl(include_str!("glyphs.wgsl").into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("alku glyphs"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let max = wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    };
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("alku glyphs"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GlyphInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs"),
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
    (pipeline, bind)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline;

    /// On the original grid every pixel centre lands inside its own line and
    /// column, with the margins the shader's floors need (review focus 4): l
    /// is the target row + ½, Y the band row + ¼ or ¾, u the column + ½.
    #[test]
    fn the_original_grid_lands_on_whole_lines() {
        let [sx, sy, ox, oy] = ORIGINAL_GRID;
        let (w, h) = (WIDTH as f32, HEIGHT as f32);
        for r in 0..HEIGHT {
            let ndc_y = 1.0 - (r as f32 + 0.5) / h * 2.0;
            let v = (ndc_y - oy) / sy;
            let l = v / 0.6 + 50.0;
            assert!((l - (r as f32 + 0.5)).abs() < 0.01, "line {r}: {l}");
            let y = v / 1.2;
            let want = (r as f32 - 50.0) / 2.0 + 0.25;
            assert!((y - want).abs() < 0.01, "line {r}: Y {y}");
        }
        for c in 0..WIDTH {
            let ndc_x = (c as f32 + 0.5) / w * 2.0 - 1.0;
            let u = (ndc_x - ox) / sx;
            assert!((u - (c as f32 + 0.5)).abs() < 0.01, "column {c}: {u}");
        }
        // The hold page: row r is band row r − 25, Y = r − 24.5.
        for r in 0..200 {
            let ndc_y = 1.0 - (r as f32 + 0.5) / 200.0 * 2.0;
            let y = (ndc_y - HOLD_GRID[3]) / HOLD_GRID[1] / 1.2;
            assert!((y - (r as f32 - 24.5)).abs() < 0.01, "page row {r}: {y}");
        }
    }

    #[test]
    fn the_band_view_is_isotropic() {
        for (w, h) in [
            (320, 180),
            (180, 320),
            (420, 180),
            (3840, 2160),
            (2160, 3840),
        ] {
            let xform = landscape::band_transform(&srr_core::Framing {
                width: w,
                height: h,
            });
            assert!(isotropic(xform, (w, h)), "{w}x{h}");
        }
        assert!(!isotropic(ORIGINAL_GRID, (320, 400)));
    }

    /// Each glyph's quad is its padded atlas cell about its ink: the ink
    /// (width × 29 lines from its origin) lies inside with at least 2 units to
    /// spare, and the quad's texels are the cell's.
    #[test]
    fn the_glyph_quads_hold_their_ink() {
        let data = Data::load().unwrap();
        let (all, ranges) = glyph_instances(&data);
        assert_eq!(ranges[6].end as usize, all.len());
        for (i, glyphs) in data.glyphs.iter().enumerate() {
            assert_eq!(ranges[i].len(), glyphs.len());
            for (g, q) in glyphs.iter().zip(&all[ranges[i].start as usize..]) {
                let width = data.strip.width(g.ch) as f32;
                let ink = [
                    g.x as f32,
                    LINE_UNITS * (g.line - BAND_TOP_LINE) as f32,
                    width,
                    LINE_UNITS * crate::font::CONVERTED_ROWS as f32,
                ];
                let [x, y, w, h] = q.quad;
                assert!(x <= ink[0] - 2.0 && x + w >= ink[0] + ink[2] + 2.0, "{g:?}");
                assert!(y <= ink[1] - 2.0 && y + h >= ink[1] + ink[3] + 2.0, "{g:?}");
                let cell = data.atlas.cells[usize::from(g.ch)].unwrap();
                let texels = [
                    q.rect[2] * data.atlas.width as f32,
                    q.rect[3] * data.atlas.height as f32,
                ];
                assert!((texels[0] - cell.rect[2] as f32).abs() < 1e-2, "{g:?}");
                assert!((texels[1] - cell.rect[3] as f32).abs() < 1e-2, "{g:?}");
            }
        }
    }

    #[test]
    fn the_params_carry_classics_whole_values() {
        let card = Params::new(
            &timeline::at(1500.0, Style::Classic),
            ORIGINAL_GRID,
            (320, 400),
            Style::Classic,
        );
        assert_eq!(card.state, [CARD, 0, 64, 0]);
        let held = Params::new(
            &timeline::at(1300.0, Style::Classic),
            ORIGINAL_GRID,
            (320, 400),
            Style::Classic,
        );
        assert_eq!(held.state, [CARD, 0, 63, 0]);
        let land = Params::new(
            &timeline::at(3426.0, Style::Classic),
            ORIGINAL_GRID,
            (320, 400),
            Style::Classic,
        );
        assert_eq!(land.state, [LANDSCAPE, 3, 0, 0]);
        assert_eq!(land.land, [(3426 - 2669) / 9, 128, 28, 0]);
        // misc.z is smooth's canvas lod (classic does not read it): a unit a
        // pixel is level 0 of the 1× canvas.
        assert_eq!(land.misc, [320.0, 400.0, 0.0, 0.0]);
        let black = Params::new(&AlkuState::Black, ORIGINAL_GRID, (320, 400), Style::Smooth);
        assert_eq!((black.state[0], black.misc[3]), (BLACK, 1.0));
    }
}
