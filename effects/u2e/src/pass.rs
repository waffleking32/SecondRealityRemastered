//! U2E's GPU side (spec §4.8): the intro pass and classic's object pass.
//!
//! The intro (ticks < 282) is a full-screen pass: the column u ∈ [68, 253) at
//! full height and the sides elsewhere (§4.2). From tick 282 classic draws
//! the frame's mesh ([`crate::mesh::build`]) in one draw call, in painter's
//! order (the GPU keeps primitive order), with no depth attachment and one
//! sample, into the target's resolved `view`, cleared to classic's DAC entry
//! 255 (§4.5, §4.7). Both styles draw this way until smooth's pipelines
//! land (plan Task 5).

use srr_core::Framing;
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};

use crate::fixed;
use crate::mesh::Vertex;
use crate::timeline::{Phase, U2eState, fade_dac};

/// The original's window in square units: 320 × 150 rows of 1.2 (§4.1).
pub const WINDOW_W: f64 = 320.0;
pub const WINDOW_H: f64 = 180.0;

/// The sub-pixel offsets (δx, δy) from the original's projected pixels to
/// the GPU's (§4.1): u = x′ + δx, v = 1.2·(y′ + δy − 25). Measured against
/// the CPU reference over the nine oracle states
/// (`classic_matches_the_reference_on_the_original_grid`).
pub const DELTA: [f32; 2] = [0.0, 0.0];

/// Maps the window, u ∈ [0, 320) and v ∈ [0, 180), onto a whole 320 × 150
/// target: one target pixel per original pixel (rows 25–174).
pub const ORIGINAL_GRID: [f32; 4] = [2.0 / 320.0, -2.0 / 180.0, -1.0, 1.0];

/// Scale and offset `[sx, sy, ox, oy]` from reference (u, v) to NDC (y up)
/// through `fit_inside(320, 180)`, centred on the window's centre (160, 90).
pub fn view_transform(frame: &Framing) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(WINDOW_W, WINDOW_H);
    [
        (2.0 / ew) as f32,
        (-2.0 / eh) as f32,
        (-WINDOW_W / ew) as f32,
        (WINDOW_H / eh) as f32,
    ]
}

/// The uniform block: xform, proj, misc, size.
const PARAMS_BYTES: u64 = 4 * 16;
/// The first vertex buffer's capacity, in vertices.
const INITIAL_VERTICES: u64 = 16 * 1024;

/// The intro and classic pipelines, the uniforms, the palette and the
/// vertex buffer.
pub struct U2ePass {
    params: wgpu::Buffer,
    vertices: wgpu::Buffer,
    capacity: u64,
    bind: wgpu::BindGroup,
    intro: wgpu::RenderPipeline,
    classic: wgpu::RenderPipeline,
    /// (δx, δy), [`DELTA`] unless a test measures another.
    pub delta: [f32; 2],
    palette: wgpu::Buffer,
}

impl U2ePass {
    /// Builds the pipelines and uploads the main palette.
    pub fn new(gpu: &Gpu) -> U2ePass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("u2e"),
            source: wgpu::ShaderSource::Wgsl(srgb::with_wgsl(include_str!("u2e.wgsl")).into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("u2e params"),
            size: PARAMS_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let palette = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("u2e palette"),
            size: 256 * 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vertices = vertex_buffer(gpu, INITIAL_VERTICES);

        let uniform = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("u2e"),
            entries: &[uniform(0), uniform(1)],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("u2e"),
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
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("u2e"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, 1 => Float32, 2 => Float32x3, 3 => Uint32x4, 4 => Float32
            ],
        };
        let pipeline = |label, vs, fs, buffers: &[Option<wgpu::VertexBufferLayout>]| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(COLOR_FORMAT.into())],
                }),
                // Facing is decided on the CPU, in float at s.
                primitive: wgpu::PrimitiveState {
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let intro = pipeline("u2e intro", "vs_full", "fs_intro_classic", &[]);
        let classic = pipeline(
            "u2e classic",
            "vs_classic",
            "fs_classic",
            &[Some(vertex_layout)],
        );
        let pass = U2ePass {
            params,
            vertices,
            capacity: INITIAL_VERTICES,
            bind,
            intro,
            classic,
            delta: DELTA,
            palette,
        };
        pass.upload_palette(gpu, &crate::scene::palette());
        pass
    }

    /// Replaces the palette classic reads (6-bit entries); [`U2ePass::new`]
    /// uploads the main palette.
    pub fn upload_palette(&self, gpu: &Gpu, palette: &[[u8; 3]; 256]) {
        let entries: Vec<[f32; 4]> = palette
            .iter()
            .map(|c| [f32::from(c[0]), f32::from(c[1]), f32::from(c[2]), 0.0])
            .collect();
        gpu.queue
            .write_buffer(&self.palette, 0, bytemuck::cast_slice(&entries));
    }

    /// Draws `state` into `target`'s resolved `view` (any sample count): the
    /// intro, or `mesh` in painter's order over the cleared void, through
    /// `xform` ([`view_transform`] or [`ORIGINAL_GRID`]).
    ///
    /// The uniforms and vertices are written with `queue.write_buffer`, so
    /// draw at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &U2eState,
        mesh: &[Vertex],
        xform: [f32; 4],
    ) {
        let projection = fixed::projection();
        let params: [[f32; 4]; 4] = [
            xform,
            [
                projection.mul_x as f32,
                projection.mul_y as f32,
                projection.add_x as f32 + self.delta[0],
                projection.add_y as f32 + self.delta[1],
            ],
            [0.0, state.fade, state.intro.0, state.intro.1],
            [target.width() as f32, target.height() as f32, 0.0, 0.0],
        ];
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&params));

        let intro = state.phase == Phase::Intro;
        if !intro && !mesh.is_empty() {
            let needed = mesh.len() as u64;
            if needed > self.capacity {
                self.capacity = needed.next_power_of_two();
                self.vertices = vertex_buffer(gpu, self.capacity);
            }
            gpu.queue
                .write_buffer(&self.vertices, 0, bytemuck::cast_slice(mesh));
        }
        let clear = if intro {
            wgpu::Color::BLACK
        } else {
            void_colour(state.fade)
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("u2e"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.bind, &[]);
        if intro {
            pass.set_pipeline(&self.intro);
            pass.draw(0..3, 0..1);
        } else if !mesh.is_empty() {
            pass.set_pipeline(&self.classic);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..mesh.len() as u32, 0..1);
        }
    }
}

/// The page clear, index 255, through classic's DAC at fade step `fade`, in
/// linear light.
fn void_colour(fade: f32) -> wgpu::Color {
    let entry = fade_dac(fade as u32)[usize::from(crate::reference::CLEAR)];
    let c = |v: u8| f64::from(srgb::decode(f32::from(v) / 63.0));
    wgpu::Color {
        r: c(entry[0]),
        g: c(entry[1]),
        b: c(entry[2]),
        a: 1.0,
    }
}

fn vertex_buffer(gpu: &Gpu, vertices: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("u2e vertices"),
        size: vertices * std::mem::size_of::<Vertex>() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(t: [f32; 4], u: f32, v: f32) -> (f32, f32) {
        (u * t[0] + t[2], v * t[1] + t[3])
    }

    #[test]
    fn the_window_fills_16_9_and_the_grid() {
        let t = view_transform(&Framing {
            width: 3840,
            height: 2160,
        });
        for g in [t, ORIGINAL_GRID] {
            let (x0, y0) = apply(g, 0.0, 0.0);
            let (x1, y1) = apply(g, 320.0, 180.0);
            assert!((x0 + 1.0).abs() < 1e-6 && (y0 - 1.0).abs() < 1e-6);
            assert!((x1 - 1.0).abs() < 1e-6 && (y1 + 1.0).abs() < 1e-6);
        }
    }

    #[test]
    fn other_shapes_keep_the_window_centred() {
        for (w, h, ew, eh) in [(320, 240, 320.0, 240.0), (180, 320, 320.0, 568.888_9)] {
            let t = view_transform(&Framing {
                width: w,
                height: h,
            });
            let (cx, cy) = apply(t, 160.0, 90.0);
            assert!(cx.abs() < 1e-6 && cy.abs() < 1e-6);
            let (x1, y1) = apply(t, 160.0 + ew / 2.0, 90.0 + eh / 2.0);
            assert!(
                (x1 - 1.0).abs() < 1e-4 && (y1 + 1.0).abs() < 1e-4,
                "{w}x{h}"
            );
        }
    }

    #[test]
    fn the_shader_projects_with_the_originals_multipliers() {
        let p = fixed::projection();
        assert_eq!((p.mul_x, p.mul_y, p.add_x, p.add_y), (446, 391, 159, 99));
    }

    #[test]
    fn the_void_is_black_and_fades_from_main_0() {
        assert_eq!(
            void_colour(0.0),
            wgpu::Color {
                a: 1.0,
                ..wgpu::Color::BLACK
            }
        );
        let half = void_colour(8.0);
        let grey = f64::from(srgb::decode(32.0 / 63.0));
        assert!((half.r - grey).abs() < 1e-6 && half.r == half.g && half.g == half.b);
    }
}
