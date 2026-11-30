//! Smooth ENDLOGO's nuts on the GPU: `nuts.wgsl`'s three passes, every frame (the camera
//! moves, so each frame has its own geometry). The geometry
//! pass stores each pixel's centre surface in an `Rgba32Float` buffer; the edge pass (compute)
//! marks the pixels whose 3×3 neighbourhood shows an edge and stores four more surfaces inside
//! each (up to [`EDGE_SHARE`] of the pixels); the shading pass, into the target's resolved
//! `view`, lights the stored surfaces (marching the soft shadows) and averages an edge pixel's
//! five. The buffers are made once per output size.

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target};

use crate::fade::{self, FadeC};
use crate::nuts::{self, FACES, Pose};
use crate::pass::transform;
use crate::timeline::Kind;

const GBUF_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
/// Each pixel's edge slot (`nuts.wgsl`'s `NONE`: none).
const EDGE_INDEX_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;
/// The share of the output's pixels the edge buffer has room for (measured: 1.4% at 4K, more
/// at smaller sizes); an edge pixel past it would be drawn from its centre alone, and which
/// pixels those were would depend on the GPU's order, so outputs up to [`EDGE_ALL`] pixels have
/// room for every pixel.
pub const EDGE_SHARE: f64 = 0.08;
/// Up to this many pixels (640×480 and a little more), the edge buffer holds every pixel.
pub const EDGE_ALL: u64 = 1 << 19;

/// The bytes an edge slot takes in the largest edge buffer (four `vec4<f32>` samples).
const SLOT_BYTES: u64 = 64;

/// The edge buffer's slots for an output of `pixels` pixels, on a device that binds at most
/// `max_binding` bytes of one buffer.
fn edge_slots(pixels: u64, max_binding: u64) -> u64 {
    ((pixels as f64 * EDGE_SHARE).ceil() as u64)
        .max(pixels.min(EDGE_ALL))
        .max(64)
        .min(max_binding / SLOT_BYTES)
}

/// The most bytes this device binds of one storage buffer.
fn max_binding(gpu: &Gpu) -> u64 {
    let limits = gpu.device.limits();
    limits
        .max_storage_buffer_binding_size
        .min(limits.max_buffer_size)
}

/// The uniform block's slots before the lamps: 6, 4 per nut, the camera's eye and its 3 axes.
const LAMPS_AT: usize = 18;
/// The lamps' slots, 4 per lamp.
const LAMP_SLOTS: usize = 4 * nuts::LAMPS.len();
/// The uniform block: [`LAMPS_AT`] slots, then the lamps' (see `nuts.wgsl`'s `U`).
type Uniforms = [[f32; 4]; LAMPS_AT + LAMP_SLOTS];

/// `nuts.wgsl`'s constants that the CPU side defines.
fn shader_prelude() -> String {
    format!(
        "const N_LAMPS: i32 = {};\nconst LAMP_SLOTS: u32 = {LAMP_SLOTS};\n\
         const GRAIN_CELLS: f32 = {:?};\nconst GRAIN_GRAD: f32 = {:?};\n",
        nuts::LAMPS.len(),
        nuts::GRAIN_CELLS as f32,
        nuts::GRAIN_GRAD as f32,
    )
}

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

fn vec4(a: [f64; 3], w: f64) -> [f32; 4] {
    [a[0] as f32, a[1] as f32, a[2] as f32, w as f32]
}

/// The lamps' uniform slots (see `nuts.wgsl`'s `U`); they do not change with the frame.
fn lamp_slots() -> [[f32; 4]; LAMP_SLOTS] {
    let mut u = [[0.0; 4]; LAMP_SLOTS];
    for (i, lamp) in nuts::LAMPS.iter().enumerate() {
        let lobe = lamp.frame();
        let c = nuts::LAMP_COLOUR.map(|v| (v * lamp.peak) as f32);
        let face = &nuts::FACES[lamp.face];
        u[4 * i] = vec4(lobe.axis, lobe.sigma_along);
        u[4 * i + 1] = vec4(lobe.along, lobe.sigma_across);
        u[4 * i + 2] = [c[0], c[1], c[2], (face.nut * 6 + face.index) as f32];
        u[4 * i + 3] = vec4(lobe.position, 0.0);
    }
    u
}

/// The uniforms for the frame at tick `t` under fade `f`, with the lamps' slots `lamps`.
fn uniforms(frame: &Framing, f: FadeC, t: f64, lamps: &[[f32; 4]; LAMP_SLOTS]) -> Uniforms {
    let view = transform(Kind::End, frame, Style::Smooth);
    let key = nuts::key_light();
    let cam = nuts::Camera::at(t);
    let (k, show) = fade::art_fade(f.kind, f.c);
    let mut u: Uniforms = [[0.0; 4]; LAMPS_AT + LAMP_SLOTS];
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
    u[14] = vec4(cam.eye, 0.0);
    for j in 0..3 {
        u[15 + j] = vec4([cam.r[0][j], cam.r[1][j], cam.r[2][j]], 0.0);
    }
    u[LAMPS_AT..].copy_from_slice(lamps);
    u
}

/// The letters' table: 12 (first piece, piece count, the first letter's piece count) entries,
/// one per nut and face; then two boxes per nut and face, one per letter (its cell: centre and
/// half extents in face coordinates, which `glyphs_are_inside_their_cells` bounds), so the
/// shader skips a letter far from the point; then 5 `vec4`s a piece (the ring, four
/// half-planes; unused ones never bind).
pub fn letter_table() -> Vec<[f32; 4]> {
    let mut index = [[0.0f32; 4]; 12];
    let mut boxes = [[0.0f32, 0.0, -1.0, -1.0]; 24];
    let mut pieces: Vec<[f32; 4]> = Vec::new();
    let mut count = 0usize;
    for face in &FACES {
        let ps = nuts::face_pieces(face);
        let at = face.nut * 6 + face.index;
        let first = nuts::glyph(face.letters[0].ch).len();
        index[at] = [count as f32, ps.len() as f32, first as f32, 0.0];
        for (k, l) in face.letters.iter().enumerate() {
            boxes[2 * at + k] = [
                l.s as f32,
                l.z as f32,
                (l.cap * nuts::advance(l.ch) / 2.0) as f32,
                (l.cap / 2.0) as f32,
            ];
        }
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
    out.extend(boxes);
    out.extend(pieces);
    out
}

/// Dispatches `n` invocations of a 64-wide compute entry as rows of at most 65,535 workgroups
/// (`nuts.wgsl`'s `linear_id`).
fn dispatch_linear(pass: &mut wgpu::ComputePass, n: u64) {
    let groups = n.div_ceil(64).max(1);
    let x = groups.min(65_535);
    pass.dispatch_workgroups(x as u32, groups.div_ceil(x) as u32, 1);
}

/// The per-size resources: the geometry buffer, the edge buffers and their bind groups (made
/// once per output size; written every frame).
struct Geometry {
    size: (u32, u32),
    slots: u64,
    gbuf_group: wgpu::BindGroup,
    edge_rw_group: wgpu::BindGroup,
    edge_ro_group: wgpu::BindGroup,
    view: wgpu::TextureView,
    count: wgpu::Buffer,
}

/// The metal's grain: [`nuts::grain_texels`]
/// as a 3D texture that repeats, sampled with linear filtering.
fn grain_texture(gpu: &Gpu) -> (wgpu::TextureView, wgpu::Sampler) {
    let n = nuts::GRAIN_SIZE as u32;
    let size = wgpu::Extent3d {
        width: n,
        height: n,
        depth_or_array_layers: n,
    };
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("endlogo nuts grain"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba8Snorm,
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
        nuts::grain_texels(),
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * n),
            rows_per_image: Some(n),
        },
        size,
    );
    let sampler = gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("endlogo nuts grain"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    (texture.create_view(&Default::default()), sampler)
}

/// The three passes and their resources.
pub struct NutsPass {
    geometry_pipeline: wgpu::RenderPipeline,
    edge_pipeline: wgpu::ComputePipeline,
    edge_rays_pipeline: wgpu::ComputePipeline,
    edge_shade_pipeline: wgpu::ComputePipeline,
    shade_pipeline: wgpu::RenderPipeline,
    scene_group: wgpu::BindGroup,
    gbuf_layout: wgpu::BindGroupLayout,
    edge_rw_layout: wgpu::BindGroupLayout,
    edge_ro_layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    lamps: [[f32; 4]; LAMP_SLOTS],
    geometry: Option<Geometry>,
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
            label: Some("endlogo nuts"),
            source: wgpu::ShaderSource::Wgsl(
                srr_gpu::with_wgsl(&(shader_prelude() + include_str!("nuts.wgsl"))).into(),
            ),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("endlogo nuts params"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let table = letter_table();
        let letters = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("endlogo nuts letters"),
            size: (table.len() * 16) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&letters, 0, bytemuck::cast_slice(&table));
        let (grain_view, grain_sampler) = grain_texture(gpu);
        let both = wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE;
        let scene_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("endlogo nuts scene"),
            entries: &[
                layout_entry(0, both, buffer_type(wgpu::BufferBindingType::Uniform)),
                layout_entry(
                    1,
                    both,
                    buffer_type(wgpu::BufferBindingType::Storage { read_only: true }),
                ),
                layout_entry(
                    2,
                    both,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                ),
                layout_entry(
                    3,
                    both,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let gbuf_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("endlogo nuts geometry"),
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
            label: Some("endlogo nuts edges (write)"),
            entries: &[
                layout_entry(0, compute, rw),
                layout_entry(
                    1,
                    compute,
                    wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: EDGE_INDEX_FORMAT,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                ),
                layout_entry(2, compute, rw),
                layout_entry(3, compute, rw),
                layout_entry(4, compute, rw),
            ],
        });
        let edge_ro_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("endlogo nuts edges (read)"),
            entries: &[
                layout_entry(
                    0,
                    fragment,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                layout_entry(1, fragment, ro),
            ],
        });
        let scene_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("endlogo nuts scene"),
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
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&grain_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&grain_sampler),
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
                    entry_point: Some("vs_fullscreen"),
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
            "endlogo nuts geometry",
            &pipeline_layout("endlogo nuts geometry", &[Some(&scene_layout)]),
            "fs_geometry",
            GBUF_FORMAT,
        );
        let shade_pipeline = render(
            "endlogo nuts shade",
            &pipeline_layout(
                "endlogo nuts shade",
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
        let edge_layout = pipeline_layout(
            "endlogo nuts edges",
            &[
                Some(&scene_layout),
                Some(&gbuf_layout),
                Some(&edge_rw_layout),
            ],
        );
        let compute_pipeline = |label: &str, entry: &str, layout: &wgpu::PipelineLayout| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                module: &shader,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        let edge_pipeline = compute_pipeline("endlogo nuts edges", "cs_edges", &edge_layout);
        let edge_rays_pipeline =
            compute_pipeline("endlogo nuts edge rays", "cs_edge_rays", &edge_layout);
        let edge_shade_pipeline =
            compute_pipeline("endlogo nuts edge shade", "cs_edge_shade", &edge_layout);

        NutsPass {
            geometry_pipeline,
            edge_pipeline,
            edge_rays_pipeline,
            edge_shade_pipeline,
            shade_pipeline,
            scene_group,
            gbuf_layout,
            edge_rw_layout,
            edge_ro_layout,
            params,
            lamps: lamp_slots(),
            geometry: None,
        }
    }

    /// The edge pass's count of edge pixels for the current size and the slots it had (test
    /// support: blocks on a readback).
    pub fn edge_count(&self, gpu: &Gpu) -> Option<(u32, u64)> {
        let g = self.geometry.as_ref()?;
        let staging = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("endlogo nuts edge count readback"),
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
        Some((count, g.slots))
    }

    /// The per-size resources for `size`.
    fn geometry_for(&self, gpu: &Gpu, size: (u32, u32)) -> Geometry {
        let device = &gpu.device;
        let texture = |label: &str, format: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.0,
                        height: size.1,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let view = texture(
            "endlogo nuts geometry",
            GBUF_FORMAT,
            wgpu::TextureUsages::RENDER_ATTACHMENT,
        );
        // Per pixel, so a texture: it fits wherever the target does.
        let index = texture(
            "endlogo nuts edge index",
            EDGE_INDEX_FORMAT,
            wgpu::TextureUsages::STORAGE_BINDING,
        );
        let pixels = u64::from(size.0) * u64::from(size.1);
        let slots = edge_slots(pixels, max_binding(gpu));
        let storage = |label: &str, bytes: u64, extra: wgpu::BufferUsages| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: bytes,
                usage: wgpu::BufferUsages::STORAGE | extra,
                mapped_at_creation: false,
            })
        };
        let count = storage(
            "endlogo nuts edge count",
            4,
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        );
        let subs = storage(
            "endlogo nuts edge samples",
            SLOT_BYTES * slots,
            wgpu::BufferUsages::empty(),
        );
        let list = storage(
            "endlogo nuts edge list",
            16 * slots,
            wgpu::BufferUsages::empty(),
        );
        let colours = storage(
            "endlogo nuts edge colours",
            16 * slots,
            wgpu::BufferUsages::empty(),
        );
        let gbuf_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("endlogo nuts geometry"),
            layout: &self.gbuf_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            }],
        });
        let edge_rw_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("endlogo nuts edges (write)"),
            layout: &self.edge_rw_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: count.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&index),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: subs.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: list.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: colours.as_entire_binding(),
                },
            ],
        });
        let edge_ro_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("endlogo nuts edges (read)"),
            layout: &self.edge_ro_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&index),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: colours.as_entire_binding(),
                },
            ],
        });
        Geometry {
            size,
            slots,
            gbuf_group,
            edge_rw_group,
            edge_ro_group,
            view,
            count,
        }
    }

    /// Makes the per-size buffers for `frame` now, if its size is new.
    pub fn prepare(&mut self, gpu: &Gpu, frame: &Framing) {
        let size = (frame.width, frame.height);
        if self.geometry.as_ref().is_none_or(|g| g.size != size) {
            self.geometry = Some(self.geometry_for(gpu, size));
        }
    }

    /// Marches this frame's geometry and edge buffers (the uniforms must hold its camera).
    fn march(&self, enc: &mut wgpu::CommandEncoder, g: &Geometry) {
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("endlogo nuts geometry"),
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
        let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("endlogo nuts edges"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.edge_pipeline);
        pass.set_bind_group(0, &self.scene_group, &[]);
        pass.set_bind_group(1, &g.gbuf_group, &[]);
        pass.set_bind_group(2, &g.edge_rw_group, &[]);
        pass.dispatch_workgroups(g.size.0.div_ceil(8), g.size.1.div_ceil(8), 1);
        // One invocation a sample, then one an edge pixel, for every slot there is room for;
        // those past the count stop at once. (Sized on the GPU by the count instead, an
        // indirect dispatch, the frame took 1.4 ms more through Dozen.)
        pass.set_pipeline(&self.edge_rays_pipeline);
        dispatch_linear(&mut pass, 4 * g.slots);
        pass.set_pipeline(&self.edge_shade_pipeline);
        dispatch_linear(&mut pass, g.slots);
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
        let u = uniforms(frame, f, t, &self.lamps);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&u));
        self.prepare(gpu, frame);
        let g = self.geometry.as_ref().expect("made above");
        self.march(enc, g);
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("endlogo nuts shade"),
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
