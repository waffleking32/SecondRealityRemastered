//! DDSTARS' GPU side (spec §4.8), one shader module (`ddstars.wgsl`) for
//! both styles, with all star arithmetic on the GPU:
//!
//! - classic: every (member, tile, slot) is a point (`vs_grid`), placed at
//!   its cell's texel centre in an effect-owned `Rgba8Unorm` grid texture
//!   (1 sample, cleared to 0) and written as `(plane0, plane1)` with `Max`
//!   blending, which is OR per plane; then `fs_composite`, full screen into
//!   the target: the grid cell, the text on odd scanlines, the scanline-298
//!   clear, the palette and the decode;
//! - smooth (ruling DS4): the compute pre-pass `cs_comets`, one thread per
//!   (member, tile, slot), culls and appends a comet record per survivor
//!   through an atomic counter; `cs_args` turns the counter into
//!   `draw_indirect`'s arguments; then the comets (4 vertices each, `Max`
//!   blending, order-independent) and the text panel and ink (alpha
//!   blended), in one render pass into the target.
//!
//! The lives, the `muldiv` tables and `TEXTS.16` are uploaded once, in
//! [`DdstarsPass::new`]. The grid texture is created on the first classic
//! frame and recreated only when the grid's size changes; the comet buffers
//! on the first smooth frame, sized for the run's busiest frame, and regrown
//! only when the tiles need more. A 0×0 frame touches neither.

use bytemuck::{Pod, Zeroable};
use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};

use crate::comets::output_extent;
use crate::frame::{Family, members};
use crate::grid::{Grid, tiles};
use crate::stars::STARS;
use crate::tables::{muldiv, text_planes};
use crate::timeline::{DURATION_TICKS, DdstarsState, Timeline};

/// The reference frame, 320 × 240 units.
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;
/// The members the uniform block holds (spec §4.8; 280 at tick 5,169).
pub const MAX_MEMBERS: usize = 400;
/// `cs_comets`' workgroup size, and the most workgroups in a dispatch row.
const WORKGROUP: u32 = 256;
const MAX_GROUPS_X: u32 = 65_535;
/// One comet record: head, tail, radius, depth, opacity, padding.
const COMET_BYTES: u64 = 32;
/// The grid texture's format: `(plane0, plane1)` in R and G.
const GRID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The uniform block (`ddstars.wgsl`'s `U`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Uniforms {
    view: [f32; 4],
    to_ref: [f32; 4],
    extent: [f32; 4],
    grid: [i32; 4],
    info: [i32; 4],
    misc: [f32; 4],
    text: [i32; 4],
    sizes: [u32; 4],
    palette: [[f32; 4]; 8],
    members: [[i32; 4]; MAX_MEMBERS / 4],
}

/// `[sx, sy, ox, oy]`: reference units `(x, y)` to NDC (y up),
/// `ndc = ref · s + o`, through `fit_inside(320, 240)` centred on (160, 120).
pub fn view_transform(frame: &Framing) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(REF_W, REF_H);
    [
        (2.0 / ew) as f32,
        (-2.0 / eh) as f32,
        (-REF_W / ew) as f32,
        (REF_H / eh) as f32,
    ]
}

/// `[kx, ky, cx, cy]`: an output pixel position (pixels, y down) to
/// reference units, `ref = px · k + c`. The inverse of [`view_transform`].
fn to_reference(frame: &Framing) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(REF_W, REF_H);
    [
        (ew / f64::from(frame.width)) as f32,
        (eh / f64::from(frame.height)) as f32,
        ((REF_W - ew) / 2.0) as f32,
        ((REF_H - eh) / 2.0) as f32,
    ]
}

fn family_code(f: Family) -> i32 {
    match f {
        Family::Top => 0,
        Family::TopEcho => 1,
        Family::Bottom => 2,
        Family::BottomEcho => 3,
    }
}

/// The pipelines that depend on the target's sample count.
struct Targeted {
    samples: u32,
    composite: wgpu::RenderPipeline,
    comet: wgpu::RenderPipeline,
    text: wgpu::RenderPipeline,
}

/// Classic's grid texture for one grid size.
struct GridTexture {
    size: (u32, u32),
    texture: wgpu::Texture,
    target: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

/// Smooth's comet records, counter, indirect arguments and counter readback.
struct CometBuffers {
    capacity: u32,
    count: wgpu::Buffer,
    staging: wgpu::Buffer,
    args: wgpu::Buffer,
    compute_group: wgpu::BindGroup,
    draw_group: wgpu::BindGroup,
}

/// The pipelines, the uploaded data and the lazily created resources.
pub struct DdstarsPass {
    shader: wgpu::ShaderModule,
    params: wgpu::Buffer,
    data_group: wgpu::BindGroup,
    grid_layout: wgpu::BindGroupLayout,
    compute_layout: wgpu::BindGroupLayout,
    draw_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::PipelineLayout,
    comet_layout: wgpu::PipelineLayout,
    text_layout: wgpu::PipelineLayout,
    grid_pipeline: wgpu::RenderPipeline,
    cs_comets: wgpu::ComputePipeline,
    cs_args: wgpu::ComputePipeline,
    targeted: Vec<Targeted>,
    grid: Option<GridTexture>,
    comets: Option<CometBuffers>,
    grid_builds: u32,
    comet_builds: u32,
    uniforms: Box<Uniforms>,
}

impl DdstarsPass {
    /// Builds the pipelines and uploads the lives (`offset`, and `xy` packed
    /// `i16` × 2 in a `u32`, x low), the `muldiv` tables and `TEXTS.16`
    /// (`R8Uint` 320×200, `p0 | p1 << 1`), once.
    pub fn new(gpu: &Gpu, timeline: &Timeline) -> DdstarsPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ddstars"),
            source: wgpu::ShaderSource::Wgsl(srgb::with_wgsl(include_str!("ddstars.wgsl")).into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ddstars params"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let init = |label, contents: &[u8], usage| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: contents.len() as u64,
                usage,
                mapped_at_creation: true,
            });
            buffer
                .slice(..)
                .get_mapped_range_mut()
                .expect("mapped at creation")
                .copy_from_slice(contents);
            buffer.unmap();
            buffer
        };
        let lives = timeline.lives();
        let xy: Vec<u32> = lives
            .xy
            .iter()
            .map(|&[x, y]| u32::from(x as u16) | u32::from(y as u16) << 16)
            .collect();
        let storage = wgpu::BufferUsages::STORAGE;
        let offsets = init(
            "ddstars offsets",
            bytemuck::cast_slice(&lives.offset),
            storage,
        );
        let xys = init("ddstars lives", bytemuck::cast_slice(&xy), storage);
        let tables: Vec<u32> = muldiv().iter().flatten().map(|&v| u32::from(v)).collect();
        let tables = init(
            "ddstars muldiv",
            bytemuck::cast_slice(&tables),
            wgpu::BufferUsages::UNIFORM,
        );
        let [p0, p1] = text_planes();
        let texels: Vec<u8> = (0..320 * 200)
            .map(|k| {
                let (byte, bit) = (k / 8, 0x80u8 >> (k % 8));
                u8::from(p0[byte] & bit != 0) | u8::from(p1[byte] & bit != 0) << 1
            })
            .collect();
        let text = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ddstars text"),
            size: extent(320, 200),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &text,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(320),
                rows_per_image: Some(200),
            },
            extent(320, 200),
        );
        let text_view = text.create_view(&Default::default());

        let all = wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE;
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let storage_ty = |read_only| wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only },
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture_ty = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let data_layout = layout(
            "ddstars data",
            &[
                entry(0, all, uniform),
                entry(1, all, uniform),
                entry(2, all, storage_ty(true)),
                entry(3, all, storage_ty(true)),
                entry(4, all, texture_ty(wgpu::TextureSampleType::Uint)),
            ],
        );
        let compute_layout = layout(
            "ddstars comets out",
            &[
                entry(0, wgpu::ShaderStages::COMPUTE, storage_ty(false)),
                entry(1, wgpu::ShaderStages::COMPUTE, storage_ty(false)),
                entry(2, wgpu::ShaderStages::COMPUTE, storage_ty(false)),
            ],
        );
        let draw_layout = layout(
            "ddstars comets in",
            &[entry(3, wgpu::ShaderStages::VERTEX, storage_ty(true))],
        );
        let grid_layout = layout(
            "ddstars grid",
            &[entry(
                4,
                wgpu::ShaderStages::FRAGMENT,
                texture_ty(wgpu::TextureSampleType::Float { filterable: false }),
            )],
        );
        let data_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ddstars data"),
            layout: &data_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: tables.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: offsets.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: xys.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&text_view),
                },
            ],
        });
        let pipeline_layout = |label, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let data_only = pipeline_layout("ddstars grid points", &[Some(&data_layout)]);
        let composite_layout = pipeline_layout(
            "ddstars composite",
            &[Some(&data_layout), Some(&grid_layout)],
        );
        let comet_layout =
            pipeline_layout("ddstars comets", &[Some(&data_layout), Some(&draw_layout)]);
        let compute_pipeline_layout = pipeline_layout(
            "ddstars compute",
            &[Some(&data_layout), Some(&compute_layout)],
        );
        let text_layout = pipeline_layout("ddstars text", &[Some(&data_layout)]);
        let grid_pipeline = render_pipeline(
            device,
            &shader,
            RenderSpec {
                label: "ddstars grid points",
                layout: &data_only,
                vs: "vs_grid",
                fs: "fs_grid",
                topology: wgpu::PrimitiveTopology::PointList,
                format: GRID_FORMAT,
                blend: Some(MAX_BLEND),
                samples: 1,
            },
        );
        let compute = |label, entry_point| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&compute_pipeline_layout),
                module: &shader,
                entry_point: Some(entry_point),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let cs_comets = compute("ddstars cs_comets", "cs_comets");
        let cs_args = compute("ddstars cs_args", "cs_args");
        DdstarsPass {
            shader,
            params,
            data_group,
            grid_layout,
            compute_layout,
            draw_layout,
            composite_layout,
            comet_layout,
            text_layout,
            grid_pipeline,
            cs_comets,
            cs_args,
            targeted: Vec::new(),
            grid: None,
            comets: None,
            grid_builds: 0,
            comet_builds: 0,
            uniforms: Box::new(Zeroable::zeroed()),
        }
    }

    /// The grid texture of the last classic frame, for the readback test.
    #[doc(hidden)]
    pub fn grid_texture(&self) -> Option<&wgpu::Texture> {
        self.grid.as_ref().map(|g| &g.texture)
    }

    /// How many times `(the grid texture, the comet buffers)` have been
    /// (re)built: the grid once per change of the grid's size, the comet
    /// buffers once per growth.
    #[doc(hidden)]
    pub fn builds(&self) -> (u32, u32) {
        (self.grid_builds, self.comet_builds)
    }

    /// The last smooth frame's atomic counter (the comets `cs_comets`
    /// appended, before the capacity clamp), read back; 0 before any. The
    /// frame must have been submitted. Blocks on the device.
    #[doc(hidden)]
    pub fn comet_count(&self, gpu: &Gpu) -> u32 {
        let Some(c) = &self.comets else { return 0 };
        let (tx, rx) = std::sync::mpsc::channel();
        c.staging.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        gpu.device
            .poll(wgpu::PollType::wait_indefinitely())
            .expect("device poll failed");
        rx.recv()
            .expect("map callback dropped")
            .expect("counter readback failed to map");
        let n = {
            let view = c.staging.get_mapped_range(..).expect("mapped range");
            u32::from_le_bytes([view[0], view[1], view[2], view[3]])
        };
        c.staging.unmap();
        n
    }

    /// Builds ahead of the first frame what a `frame`-sized `style` run at
    /// `samples` needs: the pipelines and, in smooth, the comet buffers
    /// (classic's grid texture is cheap and stays lazy). A 0×0 frame builds
    /// nothing.
    pub fn prepare(&mut self, gpu: &Gpu, frame: &Framing, style: Style, samples: u32) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        self.ensure_targeted(gpu, samples);
        if style == Style::Smooth {
            let (ta, tb) = tiles(frame);
            self.ensure_comets(gpu, 0, ((2 * ta + 1) * (tb + 1)) as u32);
        }
    }

    /// Records `state` into `target` (any sample count; into `msaa_view`,
    /// resolved into `view`, when it has samples). A frame with no pixels
    /// records nothing.
    ///
    /// The uniforms are written with the queue, so draw at most once per
    /// submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &DdstarsState,
        frame: &Framing,
        style: Style,
    ) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        let grid = Grid::for_framing(frame);
        let n = self.fill_uniforms(frame, &grid, state, style);
        self.ensure_targeted(gpu, target.samples());
        match style {
            Style::Classic => self.draw_classic(gpu, enc, target, &grid, n),
            Style::Smooth => self.draw_smooth(gpu, enc, target, n),
        }
    }

    /// The uniform block for this frame, except the comet capacity; the
    /// number of star indices.
    fn fill_uniforms(
        &mut self,
        frame: &Framing,
        grid: &Grid,
        state: &DdstarsState,
        style: Style,
    ) -> u32 {
        let u = &mut *self.uniforms;
        debug_assert!(
            state.members.len() <= MAX_MEMBERS,
            "{}",
            state.members.len()
        );
        let members = &state.members[..state.members.len().min(MAX_MEMBERS)];
        let (ta, tb) = tiles(frame);
        let (extent, px) = output_extent(frame);
        u.view = view_transform(frame);
        u.to_ref = to_reference(frame);
        u.extent = extent;
        u.grid = [grid.c0, grid.q0, grid.cols as i32, grid.rows as i32];
        u.info = [
            members.len() as i32,
            ta,
            tb,
            i32::from(style == Style::Classic),
        ];
        let (src0, a) = state.text.unwrap_or((0, 0.0));
        u.misc = [
            state.f as f32,
            px,
            a as f32,
            (a - 4.0).clamp(0.0, 1.0) as f32,
        ];
        u.text = [
            src0 as i32,
            a as i32,
            i32::from(state.text.is_some()),
            i32::from(state.clear_298),
        ];
        for (slot, c) in u.palette.iter_mut().zip(state.palette) {
            *slot = [c[0], c[1], c[2], 0.0];
        }
        for (k, &(s, family)) in members.iter().enumerate() {
            u.members[k / 4][k % 4] = s * 4 + family_code(family);
        }
        let n = members.len() as u32 * ((2 * ta + 1) * (tb + 1)) as u32 * STARS as u32;
        // The dispatch's row width, as `draw_smooth` dispatches.
        let row = n.div_ceil(WORKGROUP).min(MAX_GROUPS_X);
        u.sizes = [n, 0, row * WORKGROUP, 0];
        n
    }

    fn write_uniforms(&self, gpu: &Gpu) {
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&*self.uniforms));
    }

    fn draw_classic(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        grid: &Grid,
        n: u32,
    ) {
        self.write_uniforms(gpu);
        self.ensure_grid(gpu, grid.cols.max(1), grid.rows.max(1));
        let tex = self.grid.as_ref().expect("ensured above");
        {
            let mut pass = begin(enc, "ddstars grid points", &tex.target, None);
            if n > 0 {
                pass.set_pipeline(&self.grid_pipeline);
                pass.set_bind_group(0, &self.data_group, &[]);
                pass.draw(0..n, 0..1);
            }
        }
        let p = self.targeted(target.samples());
        let (view, resolve) = attachments(target);
        let mut pass = begin(enc, "ddstars composite", view, resolve);
        pass.set_pipeline(&p.composite);
        pass.set_bind_group(0, &self.data_group, &[]);
        pass.set_bind_group(1, &tex.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn draw_smooth(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, target: &Target, n: u32) {
        let [members, ta, tb, _] = self.uniforms.info;
        let tiles = ((2 * ta + 1) * (tb + 1)) as u32;
        debug_assert_eq!(n, members as u32 * tiles * STARS as u32);
        self.ensure_comets(gpu, n, tiles);
        let c = self.comets.as_ref().expect("ensured above");
        self.uniforms.sizes[1] = c.capacity;
        self.write_uniforms(gpu);
        enc.clear_buffer(&c.count, 0, None);
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("ddstars comets"),
                timestamp_writes: None,
            });
            pass.set_bind_group(0, &self.data_group, &[]);
            pass.set_bind_group(1, &c.compute_group, &[]);
            if n > 0 {
                let groups = n.div_ceil(WORKGROUP);
                let x = groups.min(MAX_GROUPS_X);
                pass.set_pipeline(&self.cs_comets);
                pass.dispatch_workgroups(x, groups.div_ceil(x), 1);
            }
            pass.set_pipeline(&self.cs_args);
            pass.dispatch_workgroups(1, 1, 1);
        }
        enc.copy_buffer_to_buffer(&c.count, 0, &c.staging, 0, 4);
        let p = self.targeted(target.samples());
        let (view, resolve) = attachments(target);
        let mut pass = begin(enc, "ddstars smooth", view, resolve);
        pass.set_bind_group(0, &self.data_group, &[]);
        pass.set_bind_group(1, &c.draw_group, &[]);
        pass.set_pipeline(&p.comet);
        pass.draw_indirect(&c.args, 0);
        pass.set_pipeline(&p.text);
        pass.draw(0..3, 0..1);
    }

    fn targeted(&self, samples: u32) -> &Targeted {
        self.targeted
            .iter()
            .find(|t| t.samples == samples)
            .expect("ensured in draw")
    }

    /// The composite, comet and text pipelines for `samples`, built once.
    fn ensure_targeted(&mut self, gpu: &Gpu, samples: u32) {
        if self.targeted.iter().any(|t| t.samples == samples) {
            return;
        }
        let make = |label, layout, vs, fs, topology, blend| {
            render_pipeline(
                &gpu.device,
                &self.shader,
                RenderSpec {
                    label,
                    layout,
                    vs,
                    fs,
                    topology,
                    format: COLOR_FORMAT,
                    blend,
                    samples,
                },
            )
        };
        let list = wgpu::PrimitiveTopology::TriangleList;
        let over = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let targeted = Targeted {
            samples,
            composite: make(
                "ddstars composite",
                &self.composite_layout,
                "vs_full",
                "fs_composite",
                list,
                None,
            ),
            comet: make(
                "ddstars comets",
                &self.comet_layout,
                "vs_comet",
                "fs_comet",
                wgpu::PrimitiveTopology::TriangleStrip,
                Some(MAX_BLEND),
            ),
            text: make(
                "ddstars text",
                &self.text_layout,
                "vs_full",
                "fs_text",
                list,
                Some(wgpu::BlendState {
                    color: over,
                    alpha: over,
                }),
            ),
        };
        self.targeted.push(targeted);
    }

    /// Classic's `w`×`h` grid texture, rebuilt only when the size changes.
    fn ensure_grid(&mut self, gpu: &Gpu, w: u32, h: u32) {
        if self.grid.as_ref().is_some_and(|g| g.size == (w, h)) {
            return;
        }
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ddstars grid"),
            size: extent(w, h),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: GRID_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target = texture.create_view(&Default::default());
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ddstars grid"),
            layout: &self.grid_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&target),
            }],
        });
        self.grid = Some(GridTexture {
            size: (w, h),
            texture,
            target,
            bind_group,
        });
        self.grid_builds += 1;
    }

    /// The comet buffers, for `n` records and for every star index of the
    /// run's busiest frame at this frame's tiles ([`most_members`] ×
    /// `tiles` × [`STARS`]), up to the device's binding limit: built on the
    /// first smooth frame, regrown only when the tiles need more (a new
    /// output shape), never shrunk. A playback at one size builds them once.
    /// Records past the capacity are dropped (the draw is clamped).
    fn ensure_comets(&mut self, gpu: &Gpu, n: u32, tiles: u32) {
        let limit = gpu
            .device
            .limits()
            .max_storage_buffer_binding_size
            .min(gpu.device.limits().max_buffer_size);
        let most = (limit / COMET_BYTES).min(u64::from(u32::MAX)) as u32;
        let run = (most_members() as u64 * u64::from(tiles) * STARS as u64).min(u64::from(u32::MAX))
            as u32;
        let want = n.max(run).max(STARS as u32).min(most);
        if want < n {
            // Past the capacity `cs_comets` drops records, and which ones it
            // keeps depends on the append order: the picture is no longer
            // deterministic. The default 128 MiB binding limit holds about
            // 4.19 M records (683 members × 6 tiles); with the run's 280
            // members drops begin only past 14 tiles, at very tall outputs.
            static WARNED: std::sync::Once = std::sync::Once::new();
            WARNED.call_once(|| {
                eprintln!(
                    "ddstars: {n} star indices exceed the comet capacity {want}; \
                     comets past it are dropped"
                );
            });
        }
        if self.comets.as_ref().is_some_and(|c| c.capacity >= want) {
            return;
        }
        let device = &gpu.device;
        let buffer = |label, size, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage,
                mapped_at_creation: false,
            })
        };
        use wgpu::BufferUsages as B;
        let records = buffer("ddstars comets", u64::from(want) * COMET_BYTES, B::STORAGE);
        let count = buffer(
            "ddstars comet count",
            4,
            B::STORAGE | B::COPY_DST | B::COPY_SRC,
        );
        let staging = buffer("ddstars comet count readback", 4, B::COPY_DST | B::MAP_READ);
        let args = buffer("ddstars comet args", 16, B::STORAGE | B::INDIRECT);
        let compute_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ddstars comets out"),
            layout: &self.compute_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: records.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: count.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: args.as_entire_binding(),
                },
            ],
        });
        let draw_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ddstars comets in"),
            layout: &self.draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 3,
                resource: records.as_entire_binding(),
            }],
        });
        self.comets = Some(CometBuffers {
            capacity: want,
            count,
            staging,
            args,
            compute_group,
            draw_group,
        });
        self.comet_builds += 1;
    }
}

/// The most members any frame of the run shows (280, at tick 5,169),
/// computed once.
pub fn most_members() -> usize {
    static MOST: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *MOST.get_or_init(|| {
        (0..DURATION_TICKS as i64)
            .map(|t| members(t).len())
            .max()
            .unwrap_or(0)
    })
}

/// `Max` per channel: OR per plane in classic's grid, order-independent
/// comets in smooth.
const MAX_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    },
};

struct RenderSpec<'a> {
    label: &'a str,
    layout: &'a wgpu::PipelineLayout,
    vs: &'a str,
    fs: &'a str,
    topology: wgpu::PrimitiveTopology,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    samples: u32,
}

fn render_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    s: RenderSpec,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(s.label),
        layout: Some(s.layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(s.vs),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(s.fs),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: s.format,
                blend: s.blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: s.topology,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: s.samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

/// The colour attachment and its resolve target: `msaa_view` resolved into
/// `view` when the target has samples, else `view`.
fn attachments(target: &Target) -> (&wgpu::TextureView, Option<&wgpu::TextureView>) {
    match &target.msaa_view {
        Some(msaa) => (msaa, Some(&target.view)),
        None => (&target.view, None),
    }
}

fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// A render pass into `view` (resolving into `resolve`), cleared to opaque black (the grid reads only R and G).
fn begin<'e>(
    enc: &'e mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    resolve: Option<&wgpu::TextureView>,
) -> wgpu::RenderPass<'e> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: resolve,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_reference_inverts_the_view_transform() {
        for (w, h) in [(320, 240), (320, 180), (180, 320), (3840, 2160)] {
            let frame = Framing {
                width: w,
                height: h,
            };
            let t = view_transform(&frame);
            let k = to_reference(&frame);
            for (px, py) in [(0.0f32, 0.0f32), (w as f32, h as f32), (17.5, 3.25)] {
                let (rx, ry) = (px * k[0] + k[2], py * k[1] + k[3]);
                let (nx, ny) = (rx * t[0] + t[2], ry * t[1] + t[3]);
                assert!((nx - (px / w as f32 * 2.0 - 1.0)).abs() < 1e-5);
                assert!((ny - (1.0 - py / h as f32 * 2.0)).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn the_run_shows_at_most_280_members() {
        assert_eq!(most_members(), 280);
        assert_eq!(members(5169).len(), 280);
        assert!(most_members() <= MAX_MEMBERS);
    }

    #[test]
    fn the_uniform_block_matches_the_shader() {
        // 8 vec4 + 8 palette entries + 100 member vec4s.
        assert_eq!(std::mem::size_of::<Uniforms>(), (8 + 8 + 100) * 16);
        assert_eq!(MAX_MEMBERS % 4, 0);
        assert_eq!(
            Family::ALL.map(family_code),
            [0, 1, 2, 3],
            "the shader's bottom test is family >= 2"
        );
    }
}
