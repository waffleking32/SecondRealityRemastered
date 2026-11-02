//! The generic object pass (U2E spec §4.8, U2A spec §4.8, §4.9): a frame's
//! [`crate::mesh`] drawn over whatever the part's own first pass left in the
//! target. It never clears.
//!
//! Classic draws the mesh in one draw call, in painter's order (the GPU
//! keeps primitive order), with no depth attachment and one sample, into
//! the target's `view`; flat faces read `pal[flat]`, Gouraud faces
//! `pal[⌊colour / 256⌋]`, where `pal` is the DAC [`ObjectPass::set_palette`]
//! last set. Smooth loads the colour and the reversed-Z depth of
//! `msaa_view` (resolving into `view`), or of `view` with one sample, and
//! draws the mesh with depth compare `Greater`, reading the palette's
//! material ramps plus the 6-bit add [`ObjectUniforms::add6`].
//!
//! Moved from U2E's `pass.rs` and `u2e.wgsl` (U2E's intro and world passes
//! stay there).

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, DEPTH_FORMAT, Gpu, SAMPLES, Target, srgb};

use crate::fixed::math::Projection;
use crate::mesh::Vertex;
use crate::poses::CameraPose;

/// The near plane in camera units (`visu.wgsl`'s `NEAR`, the original's
/// `clipnear` 512): reversed-Z depth is `NEAR / Z`.
pub const NEAR: f64 = 512.0;
/// One coplanar layer's relative depth nudge (`visu.wgsl`'s `LAYER_NUDGE`):
/// a vertex at camera Z with layer L has depth `NEAR·(1 + L·LAYER_NUDGE)/Z`.
pub const LAYER_NUDGE: f64 = 1.0 / 1_048_576.0;

/// The original's window in square units: 320 × 150 rows of 1.2 (U2E spec
/// §4.1).
pub const WINDOW_W: f64 = 320.0;
pub const WINDOW_H: f64 = 180.0;

/// The sub-pixel offsets (δx, δy) from the original's projected pixels to
/// the GPU's (U2E spec §4.1): u = x′ + δx, v = 1.2·(y′ + δy − 25). Measured
/// against the CPU reference over U2E's nine oracle states (ruling U12,
/// `classic_matches_the_reference_on_the_original_grid`).
pub const DELTA: [f32; 2] = [0.0, 0.0];

/// Maps the window, u ∈ [0, 320) and v ∈ [0, 180) in square units
/// (v = 1.2·(row − 25)), onto a whole 320 × 150 target: one target pixel per
/// original pixel (rows 25–174).
pub const ORIGINAL_GRID: [f32; 4] = [2.0 / 320.0, -2.0 / 180.0, -1.0, 1.0];

/// Scale and offset `[sx, sy, ox, oy]` from reference (u, v), in square
/// units, to NDC (y up) through `fit_inside(320, 180)`, centred on the
/// window's centre (160, 90).
pub fn view_transform(frame: &Framing) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(WINDOW_W, WINDOW_H);
    [
        (2.0 / ew) as f32,
        (-2.0 / eh) as f32,
        (-WINDOW_W / ew) as f32,
        (WINDOW_H / eh) as f32,
    ]
}

/// The object pass's uniforms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ObjectUniforms {
    /// Reference (u, v) to NDC: [`view_transform`] or [`ORIGINAL_GRID`].
    pub xform: [f32; 4],
    /// The projection's `(mul_x, mul_y)`: x′ = mul_x·X/Z + add_x.
    pub mul: [f32; 2],
    /// The projection's `(add_x, add_y)` plus (δx, δy).
    pub add: [f32; 2],
    /// The target's width and height in pixels.
    pub size: [f32; 2],
    /// The camera's world-to-camera rotation rows, with its world position's
    /// component in w.
    pub camera: [[f32; 4]; 3],
    /// Smooth's 6-bit add to every colour, `min(63, c + add6)` (U2E's fade,
    /// 4n); classic ignores it (its fade is in the palette).
    pub add6: f32,
}

impl ObjectUniforms {
    /// The uniforms for `projection` shifted by `delta`, `camera` and a
    /// `width` × `height` target.
    pub fn new(
        xform: [f32; 4],
        projection: &Projection,
        delta: [f32; 2],
        (width, height): (u32, u32),
        camera: &CameraPose,
        add6: f32,
    ) -> ObjectUniforms {
        ObjectUniforms {
            xform,
            mul: [projection.mul_x as f32, projection.mul_y as f32],
            add: [
                projection.add_x as f32 + delta[0],
                projection.add_y as f32 + delta[1],
            ],
            size: [width as f32, height as f32],
            camera: camera_rows(camera),
            add6,
        }
    }

    /// The `ObjectParams` block of `visu.wgsl`.
    fn block(&self) -> [[f32; 4]; 6] {
        [
            self.xform,
            [self.mul[0], self.mul[1], self.add[0], self.add[1]],
            [self.size[0], self.size[1], self.add6, 0.0],
            self.camera[0],
            self.camera[1],
            self.camera[2],
        ]
    }
}

/// The camera's world-to-camera rotation rows, with its world position's
/// component `i` in row i's w.
pub fn camera_rows(camera: &CameraPose) -> [[f32; 4]; 3] {
    let r = &camera.r;
    std::array::from_fn(|i| {
        [
            r[i * 3] as f32,
            r[i * 3 + 1] as f32,
            r[i * 3 + 2] as f32,
            camera.p[i] as f32,
        ]
    })
}

/// The uniform block's size: six vec4s.
const PARAMS_BYTES: u64 = 6 * 16;
/// The first vertex buffer's capacity, in vertices.
const INITIAL_VERTICES: u64 = 16 * 1024;

/// The classic and smooth object pipelines, their uniforms, the palette and
/// the vertex buffer.
pub struct ObjectPass {
    params: wgpu::Buffer,
    palette: wgpu::Buffer,
    vertices: wgpu::Buffer,
    capacity: u64,
    bind: wgpu::BindGroup,
    classic: wgpu::RenderPipeline,
    /// Indexed by `samples > 1`: for a 1-sample target and a [`SAMPLES`] one.
    smooth: [wgpu::RenderPipeline; 2],
}

impl ObjectPass {
    /// Builds the pipelines. The palette starts all black.
    pub fn new(gpu: &Gpu) -> ObjectPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("visu objects"),
            source: wgpu::ShaderSource::Wgsl(srgb::with_wgsl(include_str!("visu.wgsl")).into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("visu params"),
            size: PARAMS_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let palette = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("visu palette"),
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
            label: Some("visu objects"),
            entries: &[uniform(0), uniform(1)],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("visu objects"),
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
            label: Some("visu objects"),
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
        let pipeline = |label, vs, fs, depth: Option<wgpu::CompareFunction>, samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[Some(vertex_layout.clone())],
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
                depth_stencil: depth.map(|compare| wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(compare),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let classic = pipeline("visu classic", "vs_classic", "fs_classic", None, 1);
        let smooth = [1, SAMPLES].map(|samples| {
            pipeline(
                "visu smooth",
                "vs_smooth",
                "fs_smooth",
                Some(wgpu::CompareFunction::Greater),
                samples,
            )
        });
        ObjectPass {
            params,
            palette,
            vertices,
            capacity: INITIAL_VERTICES,
            bind,
            classic,
            smooth,
        }
    }

    /// Replaces the palette both styles read (6-bit entries): classic's DAC,
    /// smooth's material ramps.
    pub fn set_palette(&self, gpu: &Gpu, pal: &[[u8; 3]; 256]) {
        let entries: Vec<[f32; 4]> = pal
            .iter()
            .map(|c| [f32::from(c[0]), f32::from(c[1]), f32::from(c[2]), 0.0])
            .collect();
        gpu.queue
            .write_buffer(&self.palette, 0, bytemuck::cast_slice(&entries));
    }

    /// Draws `verts` into `target` with `u`, over what is there: classic
    /// into `view` with no depth, smooth into `msaa_view` (loaded, then
    /// resolved into `view`) or `view` (1 sample), loading the depth. The
    /// target may have 1 or [`SAMPLES`] samples; smooth needs its colour and
    /// depth stored by the pass before.
    ///
    /// Smooth **discards** what it does not resolve (`StoreOp::Discard`): the
    /// multisampled colour after its resolve into `view`, and the depth in
    /// every case. A later pass (U2A's end overlay, say) must draw into the
    /// resolved 1-sample `view`, with no depth; it cannot load `msaa_view` or
    /// `depth_view` after this call.
    ///
    /// The uniforms and vertices are written with `queue.write_buffer`, so
    /// draw at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        verts: &[Vertex],
        u: &ObjectUniforms,
        style: Style,
    ) {
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u.block()));
        if !verts.is_empty() {
            let needed = verts.len() as u64;
            if needed > self.capacity {
                self.capacity = needed.next_power_of_two();
                self.vertices = vertex_buffer(gpu, self.capacity);
            }
            gpu.queue
                .write_buffer(&self.vertices, 0, bytemuck::cast_slice(verts));
        }
        match style {
            Style::Classic => self.draw_classic(enc, target, verts),
            Style::Smooth => self.draw_smooth(enc, target, verts),
        }
    }

    fn draw_classic(&self, enc: &mut wgpu::CommandEncoder, target: &Target, verts: &[Vertex]) {
        if verts.is_empty() {
            return;
        }
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("visu classic"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_pipeline(&self.classic);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.draw(0..verts.len() as u32, 0..1);
    }

    /// Always records the pass, even with no vertices, so a multisampled
    /// target is resolved.
    fn draw_smooth(&self, enc: &mut wgpu::CommandEncoder, target: &Target, verts: &[Vertex]) {
        // The multisampled colour is only needed for the resolve, so it is
        // discarded after it (bandwidth at 4K/120); a 1-sample `view` is kept.
        let (view, resolve, store) = match &target.msaa_view {
            Some(msaa) => (msaa, Some(&target.view), wgpu::StoreOp::Discard),
            None => (&target.view, None, wgpu::StoreOp::Store),
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("visu smooth"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        if !verts.is_empty() {
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_pipeline(&self.smooth[usize::from(target.samples() > 1)]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.draw(0..verts.len() as u32, 0..1);
        }
    }
}

fn vertex_buffer(gpu: &Gpu, vertices: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("visu vertices"),
        size: vertices * std::mem::size_of::<Vertex>() as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `NEAR` and `LAYER_NUDGE` are the shader's own constants.
    #[test]
    fn the_constants_are_the_shaders() {
        let wgsl = include_str!("visu.wgsl");
        let value = |name: &str| -> f64 {
            let line = wgsl
                .lines()
                .find(|l| l.starts_with(&format!("const {name}: f32 = ")))
                .unwrap_or_else(|| panic!("visu.wgsl defines {name}"));
            let expr = line.split(" = ").nth(1).unwrap().trim_end_matches(';');
            match expr.split_once(" / ") {
                Some((a, b)) => a.parse::<f64>().unwrap() / b.parse::<f64>().unwrap(),
                None => expr.parse().unwrap(),
            }
        };
        assert_eq!(value("NEAR"), NEAR);
        assert_eq!(value("LAYER_NUDGE"), LAYER_NUDGE);
    }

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
}
