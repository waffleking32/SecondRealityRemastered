//! The `endlogo-3d` experiment's GPU side: `nuts.wgsl`'s three passes. The camera is still, so
//! the geometry is marched once per output size: the geometry pass stores each pixel's centre
//! surface in an `Rgba32Float` buffer, and the edge pass (compute) marks the pixels whose 3×3
//! neighbourhood shows an edge and stores four more surfaces inside each (up to
//! [`EDGE_SHARE`] of the pixels). The shading pass runs every frame into the target's resolved
//! `view`: it lights the stored surfaces under the sweeping key light (marching only the soft
//! shadows) and averages an edge pixel's five.

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};

use crate::fade::{self, FadeC};
use crate::nuts::{self, FACES, Pose};
use crate::pass::transform;
use crate::timeline::Kind;

const GBUF_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
/// The share of the output's pixels the edge buffer has room for (measured: 1.4% at 4K, more
/// at smaller sizes); an edge pixel past it would be drawn from its centre alone, and which
/// pixels those were would depend on the GPU's order, so outputs up to [`EDGE_ALL`] pixels have
/// room for every pixel.
pub const EDGE_SHARE: f64 = 0.08;
/// Up to this many pixels (640×480 and a little more), the edge buffer holds every pixel.
pub const EDGE_ALL: u64 = 1 << 19;

/// The edge buffer's slots for an output of `pixels` pixels.
pub fn edge_slots(pixels: u64) -> u64 {
    ((pixels as f64 * EDGE_SHARE).ceil() as u64)
        .max(pixels.min(EDGE_ALL))
        .max(64)
}

/// The uniform block: 6 slots, 4 per nut, then 3 per lamp (see `nuts.wgsl`'s `U`).
type Uniforms = [[f32; 4]; 14 + 3 * nuts::LAMPS.len()];

fn nut_slots(pose: &Pose) -> [[f32; 4]; 4] {
    let r = &pose.r;
    let col = |j: usize| [r[0][j] as f32, r[1][j] as f32, r[2][j] as f32, 0.0];
    [
        col(0),
        col(1),
        col(2),
        [
            pose.t[0] as f32,
            pose.t[1] as f32,
            pose.t[2] as f32,
            pose.scale as f32,
        ],
    ]
}

/// The uniforms for the frame at tick `t` under fade `f`.
pub fn uniforms(frame: &Framing, f: FadeC, t: f64) -> Uniforms {
    let view = transform(Kind::End, frame, Style::Smooth);
    let key = nuts::key_light(t);
    let (k, show) = fade::art_fade(f.kind, f.c);
    let mut u: Uniforms = [[0.0; 4]; 14 + 3 * nuts::LAMPS.len()];
    u[0] = view;
    u[1] = [
        nuts::FOCAL as f32,
        (nuts::HEIGHT / 2.0) as f32,
        nuts::TOP_RADIUS as f32,
        nuts::CHAMFER_SLOPE as f32,
    ];
    u[2] = [
        nuts::RIM_RADIUS as f32,
        nuts::THREAD_MAJOR as f32,
        nuts::THREAD_DEPTH as f32,
        nuts::PITCH as f32,
    ];
    // Units per output pixel over the focal length: the angle one pixel subtends.
    u[3] = [
        nuts::ENGRAVE_DEPTH as f32,
        (f64::from(view[1]) / nuts::FOCAL) as f32,
        0.0,
        0.0,
    ];
    u[4] = [key[0] as f32, key[1] as f32, key[2] as f32, 0.0];
    u[5] = [
        k as f32,
        show as f32,
        frame.width as f32,
        frame.height as f32,
    ];
    for (i, pose) in nuts::poses().iter().enumerate() {
        u[6 + 4 * i..10 + 4 * i].copy_from_slice(&nut_slots(pose));
    }
    for (i, lamp) in nuts::LAMPS.iter().enumerate() {
        let lobe = lamp.frame(t);
        let c = nuts::LAMP_COLOUR.map(|v| (v * lamp.peak) as f32);
        let v = |a: [f64; 3], w: f64| [a[0] as f32, a[1] as f32, a[2] as f32, w as f32];
        u[14 + 3 * i] = v(lobe.axis, lobe.sigma_along);
        u[15 + 3 * i] = v(lobe.along, lobe.sigma_across);
        u[16 + 3 * i] = [c[0], c[1], c[2], 0.0];
    }
    u
}

/// The letters' table: 12 (first piece, count) entries, one per nut and face, then 5 `vec4`s a
/// piece (the ring, four half-planes; unused ones never bind).
pub fn letter_table() -> Vec<[f32; 4]> {
    let mut index = [[0.0f32; 4]; 12];
    let mut pieces: Vec<[f32; 4]> = Vec::new();
    let mut count = 0usize;
    for face in &FACES {
        let ps = nuts::face_pieces(face);
        index[face.nut * 6 + face.index] = [count as f32, ps.len() as f32, 0.0, 0.0];
        for p in &ps {
            assert!(p.planes.len() <= 4, "a piece has at most four half-planes");
            pieces.push(
                p.ring
                    .map_or([0.0, 0.0, 0.0, -1.0], |r| r.map(|v| v as f32)),
            );
            for j in 0..4 {
                pieces.push(p.planes.get(j).map_or([0.0, 0.0, -1e9, 0.0], |&[a, b, c]| {
                    [a as f32, b as f32, c as f32, 0.0]
                }));
            }
        }
        count += ps.len();
    }
    let mut out = index.to_vec();
    out.extend(pieces);
    out
}

/// The per-size resources: the geometry buffer, the edge buffers and their bind groups.
struct Geometry {
    size: (u32, u32),
    gbuf_group: wgpu::BindGroup,
    edge_rw_group: wgpu::BindGroup,
    edge_ro_group: wgpu::BindGroup,
    view: wgpu::TextureView,
    count: wgpu::Buffer,
}

/// The three passes and their resources.
pub struct NutsPass {
    geometry_pipeline: wgpu::RenderPipeline,
    edge_pipeline: wgpu::ComputePipeline,
    shade_pipeline: wgpu::RenderPipeline,
    scene_group: wgpu::BindGroup,
    gbuf_layout: wgpu::BindGroupLayout,
    edge_rw_layout: wgpu::BindGroupLayout,
    edge_ro_layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    geometry: Option<Geometry>,
    geometry_runs: u32,
}

fn layout_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    ty: wgpu::BindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    }
}

fn buffer_type(ty: wgpu::BufferBindingType) -> wgpu::BindingType {
    wgpu::BindingType::Buffer {
        ty,
        has_dynamic_offset: false,
        min_binding_size: None,
    }
}

impl NutsPass {
    pub fn new(gpu: &Gpu) -> NutsPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("endlogo-3d"),
            source: wgpu::ShaderSource::Wgsl(srgb::with_wgsl(include_str!("nuts.wgsl")).into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("endlogo-3d params"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let table = letter_table();
        let letters = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("endlogo-3d letters"),
            size: (table.len() * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&letters, 0, bytemuck::cast_slice(&table));
        let both = wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE;
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("endlogo-3d scene"),
            entries: &[
                layout_entry(0, both, buffer_type(wgpu::BufferBindingType::Uniform)),
                layout_entry(
                    1,
                    both,
                    buffer_type(wgpu::BufferBindingType::Storage { read_only: true }),
                ),
            ],
        });
        let gbuf_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("endlogo-3d geometry"),
            entries: &[layout_entry(
                0,
                both,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            )],
        });
        let rw = buffer_type(wgpu::BufferBindingType::Storage { read_only: false });
        let ro = buffer_type(wgpu::BufferBindingType::Storage { read_only: true });
        let compute = wgpu::ShaderStages::COMPUTE;
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let edge_rw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("endlogo-3d edges (write)"),
            entries: &[
                layout_entry(0, compute, rw),
                layout_entry(1, compute, rw),
                layout_entry(2, compute, rw),
            ],
        });
        let edge_ro_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("endlogo-3d edges (read)"),
            entries: &[layout_entry(0, fragment, ro), layout_entry(1, fragment, ro)],
        });
        let scene_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("endlogo-3d scene"),
            layout: &scene_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: letters.as_entire_binding(),
                },
            ],
        });
        let pipeline_layout = |label: &str, layouts: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: layouts,
                immediate_size: 0,
            })
        };
        let render = |label: &str,
                      layout: &wgpu::PipelineLayout,
                      entry: &str,
                      format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let geometry_pipeline = render(
            "endlogo-3d geometry",
            &pipeline_layout("endlogo-3d geometry", &[Some(&scene_layout)]),
            "fs_geometry",
            GBUF_FORMAT,
        );
        let shade_pipeline = render(
            "endlogo-3d shade",
            &pipeline_layout(
                "endlogo-3d shade",
                &[
                    Some(&scene_layout),
                    Some(&gbuf_layout),
                    None,
                    Some(&edge_ro_layout),
                ],
            ),
            "fs_shade",
            COLOR_FORMAT,
        );
        let edge_pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("endlogo-3d edges"),
            layout: Some(&pipeline_layout(
                "endlogo-3d edges",
                &[
                    Some(&scene_layout),
                    Some(&gbuf_layout),
                    Some(&edge_rw_layout),
                ],
            )),
            module: &shader,
            entry_point: Some("cs_edges"),
            compilation_options: Default::default(),
            cache: None,
        });
        NutsPass {
            geometry_pipeline,
            edge_pipeline,
            shade_pipeline,
            scene_group,
            gbuf_layout,
            edge_rw_layout,
            edge_ro_layout,
            params,
            geometry: None,
            geometry_runs: 0,
        }
    }

    /// How many times the geometry and edge passes have run (once per output size).
    pub fn geometry_runs(&self) -> u32 {
        self.geometry_runs
    }

    /// The edge pass's count of edge pixels for the current size and the slots it had (test
    /// support: blocks on a readback).
    pub fn edge_count(&self, gpu: &Gpu) -> Option<(u32, u64)> {
        let g = self.geometry.as_ref()?;
        let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("endlogo-3d edge count readback"),
            size: 4,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = gpu.device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(&g.count, 0, &staging, 0, 4);
        let index = gpu.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging.map_async(wgpu::MapMode::Read, .., move |r| {
            let _ = tx.send(r);
        });
        gpu.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(index),
                timeout: None,
            })
            .expect("poll");
        rx.recv().ok()?.ok()?;
        let count = {
            let view = staging.get_mapped_range(..).expect("mapped range");
            u32::from_le_bytes([view[0], view[1], view[2], view[3]])
        };
        staging.unmap();
        let pixels = u64::from(g.size.0) * u64::from(g.size.1);
        Some((count, edge_slots(pixels)))
    }

    /// The per-size resources for `size`.
    fn geometry_for(&self, gpu: &Gpu, size: (u32, u32)) -> Geometry {
        let device = &gpu.device;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("endlogo-3d geometry"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: GBUF_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let pixels = u64::from(size.0) * u64::from(size.1);
        let slots = edge_slots(pixels);
        let storage = |label: &str, bytes: u64, extra: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::STORAGE | extra,
                mapped_at_creation: false,
            })
        };
        let count = storage(
            "endlogo-3d edge count",
            4,
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        );
        let index = storage(
            "endlogo-3d edge index",
            4 * pixels,
            wgpu::BufferUsages::empty(),
        );
        let subs = storage(
            "endlogo-3d edge samples",
            4 * 16 * slots,
            wgpu::BufferUsages::empty(),
        );
        let gbuf_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("endlogo-3d geometry"),
            layout: &self.gbuf_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        let edge_rw_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("endlogo-3d edges (write)"),
            layout: &self.edge_rw_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: count.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: index.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: subs.as_entire_binding(),
                },
            ],
        });
        let edge_ro_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("endlogo-3d edges (read)"),
            layout: &self.edge_ro_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: index.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: subs.as_entire_binding(),
                },
            ],
        });
        Geometry {
            size,
            gbuf_group,
            edge_rw_group,
            edge_ro_group,
            view,
            count,
        }
    }

    /// Builds the geometry and edge buffers for `frame` now, if its size is new (they take
    /// tens of milliseconds at 4K, so the player does it before the part's first frame).
    pub fn prepare(&mut self, gpu: &Gpu, frame: &Framing) {
        if self
            .geometry
            .as_ref()
            .is_some_and(|g| g.size == (frame.width, frame.height))
        {
            return;
        }
        let f = fade::smooth_c(fade::Part::End, 0.0);
        let u = uniforms(frame, f, 0.0);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u));
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("endlogo-3d geometry"),
            });
        self.build_geometry(gpu, &mut enc, (frame.width, frame.height));
        gpu.queue.submit([enc.finish()]);
    }

    /// Marches the geometry and edge buffers for `size` (the uniforms must hold its view).
    fn build_geometry(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, size: (u32, u32)) {
        let g = self.geometry_for(gpu, size);
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("endlogo-3d geometry"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &g.view,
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
            pass.set_pipeline(&self.geometry_pipeline);
            pass.set_bind_group(0, &self.scene_group, &[]);
            pass.draw(0..3, 0..1);
        }
        enc.clear_buffer(&g.count, 0, None);
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("endlogo-3d edges"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.edge_pipeline);
            pass.set_bind_group(0, &self.scene_group, &[]);
            pass.set_bind_group(1, &g.gbuf_group, &[]);
            pass.set_bind_group(2, &g.edge_rw_group, &[]);
            pass.dispatch_workgroups(size.0.div_ceil(8), size.1.div_ceil(8), 1);
        }
        self.geometry = Some(g);
        self.geometry_runs += 1;
    }

    /// Draws the nuts at tick `t` under fade `f` over the whole of `target.view`.
    ///
    /// The uniforms are written with `queue.write_buffer`, so draw at most once per submitted
    /// encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        f: FadeC,
        t: f64,
        frame: &Framing,
    ) {
        let u = uniforms(frame, f, t);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u));
        let size = (frame.width, frame.height);
        if self.geometry.as_ref().is_none_or(|g| g.size != size) {
            self.build_geometry(gpu, enc, size);
        }
        let g = self.geometry.as_ref().expect("built above");
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("endlogo-3d shade"),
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
        pass.set_pipeline(&self.shade_pipeline);
        pass.set_bind_group(0, &self.scene_group, &[]);
        pass.set_bind_group(1, &g.gbuf_group, &[]);
        pass.set_bind_group(3, &g.edge_ro_group, &[]);
        pass.draw(0..3, 0..1);
    }
}
