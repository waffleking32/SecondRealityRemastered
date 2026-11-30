//! GLENZ's GPU side (spec §4.6): the coverage pass, which rasterizes the
//! solids' triangles into counts per sample, and the composite pass, which
//! evaluates the original's palette-index model (§4.5) per sample over the
//! wipe or the plate and decodes it to linear.
//!
//! The model follows the port's `bins/secondreality/src/parts/glenz/span.rs`
//! (the XOR compositor) and `poly.rs` (`EPOLYS`, `EPOLYSB`,
//! `ColourState::face`); the plate rows follow `intro.rs` (`Bounce::tick`).

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, FULLSCREEN_VS, Gpu, Target, srgb};
use wgpu::util::DeviceExt;

use crate::model::TRIANGLES;
use crate::plate;
use crate::timeline::{self, GlenzState, Phase};
use crate::{REF_H, REF_W, ROW};
/// The coverage texture's format: small integer counts, exact in `f16`.
const COVERAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Smooth's coverage samples (the standard 4× pattern the composite assumes).
const SMOOTH_SAMPLES: u32 = 4;
/// 48 triangles of 3 corners.
const VERTICES: usize = 2 * 24 * 3;
/// Stand-in for an infinite erase row (WGSL does not promise infinities).
const ERASE_ALL: f32 = 1.0e9;
/// The uniform block, in `vec4`s: to_ref, misc, wipe, plate, pal[16],
/// backpal[16], base[24].
const PARAMS_VEC4S: usize = 4 + 16 + 16 + 24;

/// Scale and offset `[sx, sy, ox, oy]` from reference units (x, 1.2·row) to
/// NDC (y up), through `fit_inside(320, 240)`, centred.
pub fn view_transform(frame: &Framing) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(REF_W, REF_H);
    [
        (2.0 / ew) as f32,
        (-2.0 / eh) as f32,
        (-REF_W / ew) as f32,
        (REF_H / eh) as f32,
    ]
}

/// `[kx, ky, cx, cy]`: an output pixel position (in pixels, y down) to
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

/// The uniform block for `state`.
fn params(state: &GlenzState, frame: &Framing, style: Style) -> Vec<[f32; 4]> {
    let phase = match state.phase {
        Phase::Black => 0.0,
        Phase::Wipe => 1.0,
        Phase::Plate | Phase::Main => 2.0,
    };
    let classic = if style == Style::Classic { 1.0 } else { 0.0 };
    let (zy, zy2, grey) = state.wipe;
    let (top, bottom) = timeline::wipe_edges(zy, zy2, frame);
    let erase = if state.erase_row.is_finite() {
        state.erase_row as f32
    } else {
        ERASE_ALL
    };
    let rgb = |c: &[f32; 3]| [c[0], c[1], c[2], 0.0];
    let mut out = Vec::with_capacity(PARAMS_VEC4S);
    out.push(to_reference(frame));
    out.push([phase, classic, 0.0, 0.0]);
    out.push([top as f32, bottom as f32, grey as f32, 0.0]);
    out.push([
        state.band.0 as f32,
        state.band.1 as f32,
        erase,
        state.group_fade,
    ]);
    out.extend(state.pal.iter().map(rgb));
    out.extend(state.backpal.iter().map(rgb));
    out.extend(state.base.iter().map(rgb));
    debug_assert_eq!(out.len(), PARAMS_VEC4S);
    out
}

/// The coverage vertices: for each solid that is on, its 24 triangles'
/// corners in NDC with `(solid, face)`, as `[x, y, solid, face]` words; a
/// solid that is off gives degenerate triangles.
fn vertices(state: &GlenzState, frame: &Framing) -> Vec<[u32; 4]> {
    let t = view_transform(frame);
    let mut out = Vec::with_capacity(VERTICES);
    for (solid, points) in state.solids.iter().enumerate() {
        for (face, tri) in TRIANGLES.iter().enumerate() {
            for &corner in tri {
                let (x, y) = match points {
                    Some(p) => {
                        let [sx, row, _] = p[corner];
                        (sx as f32 * t[0] + t[2], (ROW * row) as f32 * t[1] + t[3])
                    }
                    None => (0.0, 0.0),
                };
                out.push([x.to_bits(), y.to_bits(), solid as u32, face as u32]);
            }
        }
    }
    out
}

/// The coverage texture for one target size and sample count.
struct Coverage {
    size: (u32, u32),
    samples: u32,
    view: wgpu::TextureView,
    composite: wgpu::BindGroup,
}

/// The coverage and composite pipelines, the uniforms, `FC.UH`'s indices and
/// the coverage texture.
pub struct GlenzPass {
    params: wgpu::Buffer,
    vertices: wgpu::Buffer,
    fc: wgpu::TextureView,
    /// Indexed by `samples == 4`: the 1-sample and 4-sample pipelines.
    coverage_pipelines: [wgpu::RenderPipeline; 2],
    composite_pipelines: [wgpu::RenderPipeline; 2],
    composite_layouts: [wgpu::BindGroupLayout; 2],
    coverage: Option<Coverage>,
    builds: u32,
}

impl GlenzPass {
    /// Builds the pipelines and uploads `FC.UH`'s indices as an `R8Uint`
    /// 320×200 texture.
    pub fn new(gpu: &Gpu) -> GlenzPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glenz"),
            source: wgpu::ShaderSource::Wgsl(
                srgb::with_wgsl(&format!("{FULLSCREEN_VS}\n{}", include_str!("glenz.wgsl"))).into(),
            ),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glenz params"),
            size: (PARAMS_VEC4S * 16) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glenz vertices"),
            size: (VERTICES * 16) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fc = upload_fc(gpu);

        let vertex_layout = wgpu::VertexBufferLayout {
            array_stride: 16,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Uint32x2],
        };
        let coverage_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glenz coverage"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let additive = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let coverage_pipeline = |samples: u32| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("glenz coverage"),
                layout: Some(&coverage_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_coverage"),
                    compilation_options: Default::default(),
                    buffers: &[Some(vertex_layout.clone())],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_coverage"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COVERAGE_FORMAT,
                        blend: Some(wgpu::BlendState {
                            color: additive,
                            alpha: additive,
                        }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                // A front face (`cross ≥ 0` in the original's y-down rows) is
                // clockwise in NDC. No culling: back faces count too.
                primitive: wgpu::PrimitiveState {
                    front_face: wgpu::FrontFace::Cw,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: None,
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let fc_binding = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Uint,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let coverage_binding = |multisampled| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled,
        };
        let composite_layout = |samples: u32| {
            let (binding, multisampled) = if samples > 1 { (2, true) } else { (3, false) };
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("glenz composite"),
                entries: &[
                    entry(0, uniform),
                    entry(1, fc_binding),
                    entry(binding, coverage_binding(multisampled)),
                ],
            })
        };
        let composite_layouts = [composite_layout(1), composite_layout(SMOOTH_SAMPLES)];
        let composite_pipeline = |layout: &wgpu::BindGroupLayout, entry_point: &str| {
            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("glenz composite"),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("glenz composite"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry_point),
                    compilation_options: Default::default(),
                    targets: &[Some(COLOR_FORMAT.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let composite_pipelines = [
            composite_pipeline(&composite_layouts[0], "fs_composite_1"),
            composite_pipeline(&composite_layouts[1], "fs_composite_ms"),
        ];
        GlenzPass {
            params,
            vertices,
            fc,
            coverage_pipelines: [coverage_pipeline(1), coverage_pipeline(SMOOTH_SAMPLES)],
            composite_pipelines,
            composite_layouts,
            coverage: None,
            builds: 0,
        }
    }

    /// How many times the coverage texture has been (re)built: once per
    /// change of the target's size or the style's sample count.
    pub fn coverage_builds(&self) -> u32 {
        self.builds
    }

    /// The coverage texture for a `w`×`h` target with `samples` samples,
    /// rebuilt only when either changes.
    fn ensure_coverage(&mut self, gpu: &Gpu, w: u32, h: u32, samples: u32) {
        let stale = self
            .coverage
            .as_ref()
            .is_none_or(|c| c.size != (w, h) || c.samples != samples);
        if stale {
            let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("glenz coverage"),
                size: wgpu::Extent3d {
                    width: w,
                    height: h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: COVERAGE_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            let ms = usize::from(samples > 1);
            let composite = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("glenz composite"),
                layout: &self.composite_layouts[ms],
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: self.params.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&self.fc),
                    },
                    wgpu::BindGroupEntry {
                        binding: if samples > 1 { 2 } else { 3 },
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                ],
            });
            self.coverage = Some(Coverage {
                size: (w, h),
                samples,
                view,
                composite,
            });
            self.builds += 1;
        }
    }

    /// Draws `state` into `target`'s resolved `view` (any sample count):
    /// the coverage pass (cleared, and skipped when no solid is on), then the
    /// composite over the whole target.
    ///
    /// The uniforms and vertices are written with `queue.write_buffer`, so
    /// draw at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &GlenzState,
        frame: &Framing,
        style: Style,
    ) {
        let samples = match style {
            Style::Smooth => SMOOTH_SAMPLES,
            Style::Classic => 1,
        };
        let ms = usize::from(samples > 1);
        gpu.queue.write_buffer(
            &self.params,
            0,
            bytemuck::cast_slice(&params(state, frame, style)),
        );
        // Smooth's fall-in puts the first solid into the plate's rest in a
        // frame narrower than 4:3; it is drawn there too.
        let any_solid = matches!(state.phase, Phase::Plate | Phase::Main)
            && state.solids.iter().any(Option::is_some);
        if any_solid {
            gpu.queue.write_buffer(
                &self.vertices,
                0,
                bytemuck::cast_slice(&vertices(state, frame)),
            );
        }
        self.ensure_coverage(gpu, target.width(), target.height(), samples);
        let coverage = self.coverage.as_ref().expect("ensured above");
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("glenz coverage"),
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
            if any_solid {
                pass.set_pipeline(&self.coverage_pipelines[ms]);
                pass.set_vertex_buffer(0, self.vertices.slice(..));
                pass.draw(0..VERTICES as u32, 0..1);
            }
        }
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("glenz composite"),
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
        pass.set_pipeline(&self.composite_pipelines[ms]);
        pass.set_bind_group(0, &coverage.composite, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// `FC.UH`'s 320×200 indices as an `R8Uint` texture.
fn upload_fc(gpu: &Gpu) -> wgpu::TextureView {
    let picture = plate::decode(plate::FC_UH).expect("FC.UH is a Uh1 picture");
    let texture = gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some("glenz FC.UH"),
            size: wgpu::Extent3d {
                width: plate::WIDTH as u32,
                height: plate::HEIGHT as u32,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        &picture.pixels,
    );
    texture.create_view(&Default::default())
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
    fn the_view_transform_centres_the_4_3_frame() {
        let framing = |width, height| Framing { width, height };
        // 4:3: x 0..320 and rows 0..200 span NDC −1..1, y up.
        let t = view_transform(&framing(320, 240));
        let ndc = |x: f32, y: f32| (x * t[0] + t[2], y * t[1] + t[3]);
        assert_eq!(ndc(0.0, 0.0), (-1.0, 1.0));
        assert_eq!(ndc(320.0, 240.0), (1.0, -1.0));
        // 16:9 widens: the frame's sides sit at ±0.75.
        let t = view_transform(&framing(320, 180));
        assert!((t[2] + 0.75).abs() < 1e-6);
        assert!((240.0 * t[1] + t[3] + 1.0).abs() < 1e-6);
        // 9:16 heightens: the frame's top and bottom at ±(240/568.9).
        let t = view_transform(&framing(180, 320));
        assert!((t[2] + 1.0).abs() < 1e-6);
        assert!(
            (t[3] - 240.0 / (320.0 * 16.0 / 9.0)).abs() < 1e-6,
            "{}",
            t[3]
        );
    }

    #[test]
    fn the_uniforms_fill_the_block() {
        let t = crate::timeline::Timeline::new();
        let frame = Framing {
            width: 320,
            height: 180,
        };
        let state = t.at(1960.0, Style::Classic);
        let p = params(&state, &frame, Style::Classic);
        assert_eq!(p.len(), PARAMS_VEC4S);
        assert_eq!(p[3][2], ERASE_ALL, "an infinite erase");
        assert_eq!(vertices(&state, &frame).len(), VERTICES);
    }
}
