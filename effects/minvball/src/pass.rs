//! MINVBALL's GPU side (spec §4.6), one shader module (`minvball.wgsl`) for
//! both styles:
//!
//! - classic: the CPU index grid ([`raster::classic`] in
//!   [`Grid::for_framing`]) uploaded as an `R8Uint` texture each frame and
//!   drawn full-screen, single-sample, into the target's resolved `view`
//!   through the 256 faded palette entries;
//! - smooth: the floor, the shadow quads (max α, then one darkening step,
//!   so overlaps never darken toward black) and the sorted sphere quads into an
//!   effect-owned 4-sample `Rgba16Float` texture of raw 6-bit values / 63,
//!   resolved, then the composite (the palette effect, the decode) into the
//!   target's `view`.
//!
//! The grid texture is recreated when the grid's size changes, the raw
//! texture when the target's size changes; neither per frame.

use bytemuck::{Pod, Zeroable};
use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};

use crate::palette::{self, Fx};
use crate::raster::{self, Grid};
use crate::replay::DOTS;
use crate::smooth::{self, Ball, Shadow};
use crate::timeline::{MinvballState, Timeline};

/// The reference frame, 320 × 240 units (a 320×200 row is 1.2 units).
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;
/// Smooth's raw texture: its format and samples (effect-owned, spec §4.4).
const RAW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const RAW_SAMPLES: u32 = 4;
/// Two triangles a quad.
const QUAD_VERTICES: u32 = 6;

/// The uniform block's `vec4<f32>` slots (see `minvball.wgsl`'s `U`).
const VIEW: usize = 0;
const TO_REF: usize = 1;
const GRID: usize = 2;
const MISC: usize = 3;
const ADD: usize = 4;
const PAL: usize = 5;
const SLOTS: usize = PAL + 256;

type Uniforms = [[f32; 4]; SLOTS];

/// One sphere instance: `(centre x, centre y, radius, depth group)`.
type BallInstance = [f32; 4];

/// One shadow instance: four corners `(x_ref, y_ref, w, -)`, the strength in
/// the first corner's fourth word.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShadowInstance([[f32; 4]; 4]);

/// `[sx, sy, ox, oy]`: reference units `(x, 1.2·row)` to NDC (y up),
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

/// Smooth's palette effect as `out = clamp(v · mul + add, 0, 63)` (spec §4.5).
fn fx_affine(fx: Fx) -> (f32, [f32; 3]) {
    match fx {
        Fx::FadeIn(b) => (1.0, [-b as f32; 3]),
        Fx::Normal => (1.0, [0.0; 3]),
        Fx::Ramp(a) => {
            let a = a as f32;
            (1.0, [3.0 * a, 3.0 * a, 4.0 * a])
        }
        Fx::Flat(level) => (0.0, [level as f32; 3]),
    }
}

/// The uniform block, except classic's palette.
fn fill_uniforms(u: &mut Uniforms, frame: &Framing, grid: &Grid, fx: Fx) {
    u[VIEW] = view_transform(frame);
    let k = to_reference(frame);
    u[TO_REF] = k;
    u[GRID] = [
        grid.x0 as f32,
        grid.row0 as f32,
        grid.width as f32,
        grid.height as f32,
    ];
    let (mul, add) = fx_affine(fx);
    u[MISC] = [mul, k[0], 0.0, 0.0];
    u[ADD] = [add[0], add[1], add[2], 0.0];
}

/// Smooth's raw texture for one target size.
struct Raw {
    size: (u32, u32),
    msaa: wgpu::TextureView,
    resolved: wgpu::TextureView,
    composite: wgpu::BindGroup,
}

/// Classic's grid texture for one grid size.
struct GridTexture {
    size: (u32, u32),
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

/// The pipelines, the uniform block, the instance buffers and the
/// size-dependent textures.
pub struct MinvballPass {
    params: wgpu::Buffer,
    params_group: wgpu::BindGroup,
    grid_layout: wgpu::BindGroupLayout,
    raw_layout: wgpu::BindGroupLayout,
    classic: wgpu::RenderPipeline,
    floor: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
    darken: wgpu::RenderPipeline,
    ball: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    ball_buffer: wgpu::Buffer,
    shadow_buffer: wgpu::Buffer,
    raw: Option<Raw>,
    grid: Option<GridTexture>,
    raw_builds: u32,
    grid_builds: u32,
    uniforms: Box<Uniforms>,
    /// `palette::base()`, built once.
    base: [[u8; 3]; 256],
    balls: Vec<Ball>,
    shadows: Vec<Shadow>,
    ball_data: Vec<BallInstance>,
    shadow_data: Vec<ShadowInstance>,
}

impl MinvballPass {
    pub fn new(gpu: &Gpu) -> MinvballPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("minvball"),
            source: wgpu::ShaderSource::Wgsl(srgb::with_wgsl(include_str!("minvball.wgsl")).into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("minvball params"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = |label, size| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: (DOTS * size) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let ball_buffer = instances("minvball balls", std::mem::size_of::<BallInstance>());
        let shadow_buffer = instances("minvball shadows", std::mem::size_of::<ShadowInstance>());

        let params_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("minvball params"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let params_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("minvball params"),
            layout: &params_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            }],
        });
        let texture_layout = |label, sample_type| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            })
        };
        let grid_layout = texture_layout("minvball grid", wgpu::TextureSampleType::Uint);
        let raw_layout = texture_layout(
            "minvball raw",
            wgpu::TextureSampleType::Float { filterable: false },
        );
        let layout = |label, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let params_only = layout("minvball raw pass", &[Some(&params_layout)]);
        let with_grid = layout(
            "minvball classic",
            &[Some(&params_layout), Some(&grid_layout)],
        );
        let with_raw = layout(
            "minvball composite",
            &[Some(&params_layout), Some(&raw_layout)],
        );

        struct Spec<'a> {
            label: &'a str,
            layout: &'a wgpu::PipelineLayout,
            vs: &'a str,
            fs: &'a str,
            buffers: &'a [Option<wgpu::VertexBufferLayout<'a>>],
            format: wgpu::TextureFormat,
            blend: Option<wgpu::BlendState>,
            samples: u32,
        }
        let pipeline = |s: Spec| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(s.label),
                layout: Some(s.layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(s.vs),
                    compilation_options: Default::default(),
                    buffers: s.buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(s.fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: s.format,
                        blend: s.blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState {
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
        };
        use wgpu::BlendFactor::{One, OneMinusDstAlpha, OneMinusSrcAlpha, Zero};
        let component = |src_factor, dst_factor| wgpu::BlendComponent {
            src_factor,
            dst_factor,
            operation: wgpu::BlendOperation::Add,
        };
        let over = component(One, OneMinusSrcAlpha);
        // Bounded shadows in two steps. Each shadow leaves the
        // colour and keeps the largest α at the pixel (the floor's is 0)...
        let shadow_max = wgpu::BlendState {
            color: component(Zero, One),
            alpha: wgpu::BlendComponent {
                src_factor: One,
                dst_factor: One,
                operation: wgpu::BlendOperation::Max,
            },
        };
        // ...then one full-screen step darkens by it, `dst · (1 − dst α)`,
        // and resets α to 0 before the spheres.
        let unshadow = wgpu::BlendState {
            color: component(Zero, OneMinusDstAlpha),
            alpha: component(Zero, Zero),
        };
        let classic = pipeline(Spec {
            label: "minvball classic",
            layout: &with_grid,
            vs: "vs_full",
            fs: "fs_classic",
            buffers: &[],
            format: COLOR_FORMAT,
            blend: None,
            samples: 1,
        });
        let floor = pipeline(Spec {
            label: "minvball floor",
            layout: &params_only,
            vs: "vs_full",
            fs: "fs_floor",
            buffers: &[],
            format: RAW_FORMAT,
            blend: None,
            samples: RAW_SAMPLES,
        });
        let shadow = pipeline(Spec {
            label: "minvball shadows",
            layout: &params_only,
            vs: "vs_shadow",
            fs: "fs_shadow",
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<ShadowInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4
                ],
            })],
            format: RAW_FORMAT,
            blend: Some(shadow_max),
            samples: RAW_SAMPLES,
        });
        let darken = pipeline(Spec {
            label: "minvball darken",
            layout: &params_only,
            vs: "vs_full",
            fs: "fs_darken",
            buffers: &[],
            format: RAW_FORMAT,
            blend: Some(unshadow),
            samples: RAW_SAMPLES,
        });
        let ball = pipeline(Spec {
            label: "minvball balls",
            layout: &params_only,
            vs: "vs_ball",
            fs: "fs_ball",
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<BallInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![0 => Float32x4],
            })],
            format: RAW_FORMAT,
            blend: Some(wgpu::BlendState {
                color: over,
                alpha: over,
            }),
            samples: RAW_SAMPLES,
        });
        let composite = pipeline(Spec {
            label: "minvball composite",
            layout: &with_raw,
            vs: "vs_full",
            fs: "fs_composite",
            buffers: &[],
            format: COLOR_FORMAT,
            blend: None,
            samples: 1,
        });
        MinvballPass {
            params,
            params_group,
            grid_layout,
            raw_layout,
            classic,
            floor,
            shadow,
            darken,
            ball,
            composite,
            ball_buffer,
            shadow_buffer,
            raw: None,
            grid: None,
            raw_builds: 0,
            grid_builds: 0,
            uniforms: Box::new([[0.0; 4]; SLOTS]),
            base: palette::base(),
            balls: Vec::with_capacity(DOTS),
            shadows: Vec::with_capacity(DOTS),
            ball_data: Vec::with_capacity(DOTS),
            shadow_data: Vec::with_capacity(DOTS),
        }
    }

    /// How many times smooth's raw texture has been (re)built: once per
    /// change of the target's size.
    pub fn raw_builds(&self) -> u32 {
        self.raw_builds
    }

    /// How many times classic's grid texture has been (re)built: once per
    /// change of the grid's size.
    pub fn grid_builds(&self) -> u32 {
        self.grid_builds
    }

    /// Draws `state` into `target`'s resolved `view` (any sample count). A
    /// frame with no pixels draws nothing.
    ///
    /// The uniforms, instances and grid are written with the queue, so draw
    /// at most once per submitted encoder.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        timeline: &Timeline,
        state: &MinvballState,
        frame: &Framing,
        style: Style,
    ) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        match style {
            Style::Classic => {
                let grid = Grid::for_framing(frame).within(gpu.max_texture_side());
                fill_uniforms(&mut self.uniforms, frame, &grid, state.fx);
                self.draw_classic(gpu, enc, target, timeline, state, &grid)
            }
            Style::Smooth => self.draw_smooth(gpu, enc, target, timeline, state, frame),
        }
    }

    fn draw_classic(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        timeline: &Timeline,
        state: &MinvballState,
        grid: &Grid,
    ) {
        for (slot, entry) in self.uniforms[PAL..].iter_mut().zip(self.base) {
            let v = palette::apply(entry.map(f32::from), state.fx, Style::Classic);
            *slot = [v[0], v[1], v[2], 0.0];
        }
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&self.uniforms[..]));
        // Frame 0 is the bare floor (before tick 130).
        let f = state.frame.map_or(0, |f| f as usize);
        let cells = raster::classic(timeline.replay(), f, grid);
        self.ensure_grid(gpu, grid.width, grid.height);
        let tex = self.grid.as_ref().expect("ensured above");
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &tex.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &cells,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(grid.width),
                rows_per_image: Some(grid.height),
            },
            wgpu::Extent3d {
                width: grid.width,
                height: grid.height,
                depth_or_array_layers: 1,
            },
        );
        let mut pass = begin(enc, "minvball classic", &target.view, None);
        pass.set_pipeline(&self.classic);
        pass.set_bind_group(0, &self.params_group, &[]);
        pass.set_bind_group(1, &tex.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }

    fn draw_smooth(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        timeline: &Timeline,
        state: &MinvballState,
        frame: &Framing,
    ) {
        let mut balls = std::mem::take(&mut self.balls);
        let mut shadows = std::mem::take(&mut self.shadows);
        balls.clear();
        shadows.clear();
        if let Some(f) = state.frame {
            smooth::scene_into(timeline.replay(), f, &mut balls, &mut shadows);
        }
        self.draw_scene(gpu, enc, target, frame, state.fx, &balls, &shadows);
        self.balls = balls;
        self.shadows = shadows;
    }

    /// Smooth's two stages for a given scene: the floor, `shadows`, `balls`
    /// (sorted far to near) into the raw texture, then the composite with
    /// `fx` into `target`'s resolved `view`. [`MinvballPass::draw`] calls it
    /// with the timeline's scene; tests call it with their own.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_scene(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        frame: &Framing,
        fx: Fx,
        balls: &[Ball],
        shadows: &[Shadow],
    ) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        assert!(
            balls.len() <= DOTS && shadows.len() <= DOTS,
            "at most {DOTS} balls and shadows"
        );
        fill_uniforms(&mut self.uniforms, frame, &Grid::for_framing(frame), fx);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&self.uniforms[..PAL]));
        self.ball_data.clear();
        self.ball_data.extend(
            balls
                .iter()
                .map(|b| [b.centre[0], b.centre[1], b.radius, b.group]),
        );
        self.shadow_data.clear();
        self.shadow_data.extend(shadows.iter().map(|s| {
            let c = s.corners;
            ShadowInstance([
                [c[0][0], c[0][1], c[0][2], s.strength],
                [c[1][0], c[1][1], c[1][2], 0.0],
                [c[2][0], c[2][1], c[2][2], 0.0],
                [c[3][0], c[3][1], c[3][2], 0.0],
            ])
        }));
        if !self.ball_data.is_empty() {
            gpu.queue
                .write_buffer(&self.ball_buffer, 0, bytemuck::cast_slice(&self.ball_data));
        }
        if !self.shadow_data.is_empty() {
            gpu.queue.write_buffer(
                &self.shadow_buffer,
                0,
                bytemuck::cast_slice(&self.shadow_data),
            );
        }
        self.ensure_raw(gpu, target.width(), target.height());
        let raw = self.raw.as_ref().expect("ensured above");
        {
            let mut pass = begin(enc, "minvball raw", &raw.msaa, Some(&raw.resolved));
            pass.set_bind_group(0, &self.params_group, &[]);
            pass.set_pipeline(&self.floor);
            pass.draw(0..3, 0..1);
            if !self.shadow_data.is_empty() {
                pass.set_pipeline(&self.shadow);
                pass.set_vertex_buffer(0, self.shadow_buffer.slice(..));
                pass.draw(0..QUAD_VERTICES, 0..self.shadow_data.len() as u32);
                pass.set_pipeline(&self.darken);
                pass.draw(0..3, 0..1);
            }
            if !self.ball_data.is_empty() {
                pass.set_pipeline(&self.ball);
                pass.set_vertex_buffer(0, self.ball_buffer.slice(..));
                pass.draw(0..QUAD_VERTICES, 0..self.ball_data.len() as u32);
            }
        }
        let mut pass = begin(enc, "minvball composite", &target.view, None);
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &self.params_group, &[]);
        pass.set_bind_group(1, &raw.composite, &[]);
        pass.draw(0..3, 0..1);
    }

    /// Classic's `w`×`h` grid texture, rebuilt only when the size changes.
    fn ensure_grid(&mut self, gpu: &Gpu, w: u32, h: u32) {
        if self.grid.as_ref().is_some_and(|g| g.size == (w, h)) {
            return;
        }
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("minvball grid"),
            size: extent(w, h),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("minvball grid"),
            layout: &self.grid_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        self.grid = Some(GridTexture {
            size: (w, h),
            texture,
            bind_group,
        });
        self.grid_builds += 1;
    }

    /// Smooth's raw texture for a `w`×`h` target, rebuilt only when the size
    /// changes.
    fn ensure_raw(&mut self, gpu: &Gpu, w: u32, h: u32) {
        if self.raw.as_ref().is_some_and(|r| r.size == (w, h)) {
            return;
        }
        let make = |label, samples, usage| {
            gpu.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: extent(w, h),
                    mip_level_count: 1,
                    sample_count: samples,
                    dimension: wgpu::TextureDimension::D2,
                    format: RAW_FORMAT,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let msaa = make("minvball raw msaa", RAW_SAMPLES, attach);
        let resolved = make(
            "minvball raw",
            1,
            attach | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let composite = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("minvball raw"),
            layout: &self.raw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&resolved),
            }],
        });
        self.raw = Some(Raw {
            size: (w, h),
            msaa,
            resolved,
            composite,
        });
        self.raw_builds += 1;
    }
}

fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// A render pass into `view` (resolving into `resolve`), cleared to black.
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
    fn the_fx_is_affine() {
        let ramp = fx_affine(Fx::Ramp(20.0));
        assert_eq!(ramp, (1.0, [60.0, 60.0, 80.0]));
        assert_eq!(fx_affine(Fx::Flat(63.0)), (0.0, [63.0; 3]));
        assert_eq!(fx_affine(Fx::FadeIn(14.5)), (1.0, [-14.5; 3]));
        // Against `palette::apply` in smooth.
        for fx in [Fx::FadeIn(14.5), Fx::Normal, Fx::Ramp(7.25), Fx::Flat(30.5)] {
            let (mul, add) = fx_affine(fx);
            for v in [[0.0f32, 13.0, 55.0], [16.0, 50.0, 63.0]] {
                let want = palette::apply(v, fx, Style::Smooth);
                for c in 0..3 {
                    let got = (v[c] * mul + add[c]).clamp(0.0, 63.0);
                    assert!((got - want[c]).abs() < 1e-5, "{fx:?} {v:?}");
                }
            }
        }
    }
}
