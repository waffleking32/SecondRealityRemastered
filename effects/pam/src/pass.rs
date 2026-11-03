//! PAM's GPU side (spec §4.4, §4.5, §4.8): one full-screen pass into the
//! target's resolved `view`, single-sample, in either style.
//!
//! [`PamPass::new`] uploads, once: two [`LandscapeGpu`]s, HOI's (the hold,
//! exactly U2A's) and the PAM grade's ([`grade_panorama`], smooth's base from
//! the gate); the 40 drawn frames as an `R8Uint` 320 × 200 × 40 array
//! (classic); and the deltas D_k as an `Rgba16Float` 320 × 200 × 40 array
//! (smooth). Per draw it writes the uniforms ([`Params`]) and the classic
//! copy with the queue, and binds exactly one landscape at
//! [`LANDSCAPE_GROUP`]: HOI's before the gate, the grade's from it (the two
//! layouts are the same, so one pipeline layout serves both).
//!
//! Classic reads whole ticks (⌊t⌋): the frame [`classic_frame`] and the copy
//! [`classic_copy`]. Smooth reads the continuous tick: φ, the pinned
//! in-between scales ([`SCALES`]) and the wash a_s/63 ([`smooth_wash`]).

use bytemuck::{Pod, Zeroable};
use landscape::gpu::LANDSCAPE_GROUP;
use landscape::{LandscapeGpu, Panorama};
use srr_core::Style;
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};

use crate::anim::{self, HEIGHT, WIDTH};
use crate::grade::grade_panorama;
use crate::timeline::{FRAMES, GATE, classic_frame, phi};
use crate::warp::SCALES;
use crate::wash::{WHITE, classic_copy, copy, smooth_wash};

/// The phase codes in [`Params::state`].
const HOLD: i32 = 0;
const EXPLOSION: i32 = 1;

/// The uniform block (`pam.wgsl`'s `U`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Params {
    /// Reference units to NDC: sx, sy, ox, oy.
    pub xform: [f32; 4],
    /// Width, height, the canvas's level of detail, unused.
    pub misc: [f32; 4],
    /// Phase (0 the hold, 1 from the gate), classic's frame layer (−1 the
    /// cleared page), smooth's layers k and k + 1.
    pub state: [i32; 4],
    /// Smooth: the weight α of layer k + 1, the wash w = a_s/63, unused ×2.
    pub weights: [f32; 4],
    /// Smooth: layer k is sampled at c + (p − c)/(x, y), layer k + 1 at
    /// c + (p − c)/(z, w).
    pub scales: [f32; 4],
}

impl Params {
    /// The uniforms at tick `t` in `style` through `xform` on a `size` target,
    /// and the copy classic shows (copy 63 for smooth, which reads none).
    pub fn at(t: f64, style: Style, xform: [f32; 4], size: (u32, u32)) -> (Params, u8) {
        let mut p = Params {
            xform,
            misc: [
                size.0 as f32,
                size.1 as f32,
                landscape::canvas_lod(xform, size.0),
                0.0,
            ],
            ..Default::default()
        };
        let t = t.max(0.0);
        match style {
            Style::Classic => {
                let tick = t.floor() as i64;
                let layer = classic_frame(tick).map_or(-1, |k| k as i32);
                let phase = if tick < GATE { HOLD } else { EXPLOSION };
                p.state = [phase, layer, 0, 0];
                (p, classic_copy(tick))
            }
            Style::Smooth => {
                let phase = if t < GATE as f64 { HOLD } else { EXPLOSION };
                let f = phi(t);
                let last = FRAMES - 1;
                let k = (f.floor() as usize).min(last);
                let alpha = (f - k as f64).min(1.0) as f32;
                let pow = |s: (f32, f32), e: f32| [s.0.powf(e), s.1.powf(e)];
                let (weight, next, a, b) = if k < last {
                    (
                        alpha,
                        k + 1,
                        pow(SCALES[k], alpha),
                        pow(SCALES[k], alpha - 1.0),
                    )
                } else {
                    // Ruling PM7: frame 39 keeps growing at S_38's rate.
                    (0.0, last, pow(SCALES[last - 1], alpha), [1.0, 1.0])
                };
                p.state = [phase, -1, k as i32, next as i32];
                p.weights = [weight, (smooth_wash(t) / f64::from(WHITE)) as f32, 0.0, 0.0];
                p.scales = [a[0], a[1], b[0], b[1]];
                (p, WHITE)
            }
        }
    }
}

/// The pass: its pipelines, uniforms, frames, deltas and both landscapes.
pub struct PamPass {
    classic: wgpu::RenderPipeline,
    smooth: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    copy: wgpu::Buffer,
    bind: wgpu::BindGroup,
    hoi: LandscapeGpu,
    grade: LandscapeGpu,
}

fn array_extent() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: WIDTH as u32,
        height: HEIGHT as u32,
        depth_or_array_layers: FRAMES as u32,
    }
}

/// An array texture of the 40 layers, `texel` bytes a texel, from `bytes`.
fn upload_array(
    gpu: &Gpu,
    label: &str,
    format: wgpu::TextureFormat,
    texel: u32,
    bytes: &[u8],
) -> wgpu::TextureView {
    let size = array_extent();
    assert_eq!(
        bytes.len(),
        (texel * size.width * size.height * size.depth_or_array_layers) as usize,
        "{label}'s size"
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
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(texel * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    })
}

impl PamPass {
    /// Decodes the landscape and the animation, builds both canvases and the
    /// deltas, and uploads them. The CPU data is dropped afterwards.
    pub fn new(gpu: &Gpu) -> anyhow::Result<PamPass> {
        let device = &gpu.device;
        let hoi_panorama = Panorama::decode()?;
        let grade_panorama = grade_panorama(&hoi_panorama)?;
        let hoi = LandscapeGpu::new(gpu, &hoi_panorama, &landscape::canvas::build(&hoi_panorama));
        let grade = LandscapeGpu::new(
            gpu,
            &grade_panorama,
            &landscape::canvas::build(&grade_panorama),
        );

        let frames: Vec<u8> = anim::drawn().iter().flatten().copied().collect();
        let frames = upload_array(gpu, "pam frames", wgpu::TextureFormat::R8Uint, 1, &frames);
        let deltas: Vec<u8> = crate::delta::deltas()
            .iter()
            .flatten()
            .flat_map(|t| {
                t.iter()
                    .flat_map(|&v| srr_text::f32_to_f16(v).to_le_bytes())
            })
            .collect();
        let deltas = upload_array(
            gpu,
            "pam deltas",
            wgpu::TextureFormat::Rgba16Float,
            8,
            &deltas,
        );

        let uniform = |label, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = uniform("pam params", std::mem::size_of::<Params>());
        let copy = uniform("pam copy", 256 * 16);

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let buffer = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let array = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pam"),
            entries: &[
                entry(0, buffer),
                entry(1, buffer),
                entry(2, array(wgpu::TextureSampleType::Uint)),
                entry(
                    3,
                    array(wgpu::TextureSampleType::Float { filterable: true }),
                ),
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pam"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: copy.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&frames),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&deltas),
                },
            ],
        });

        let source = srgb::with_wgsl(&format!(
            "{}\n{}",
            landscape::WGSL,
            include_str!("pam.wgsl")
        ));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pam"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        assert_eq!(LANDSCAPE_GROUP, 1, "pam's group 0, the landscape's 1");
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pam"),
            bind_group_layouts: &[Some(&layout), Some(hoi.layout())],
            immediate_size: 0,
        });
        let pipeline = |fs: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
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
        Ok(PamPass {
            classic: pipeline("fs_classic"),
            smooth: pipeline("fs_smooth"),
            params,
            copy,
            bind,
            hoi,
            grade,
        })
    }

    /// Draws tick `t` in `style` over the whole of `target.view`
    /// (single-sample), through `xform` from reference units to NDC
    /// ([`landscape::band_transform`]). A target with no pixels records
    /// nothing.
    ///
    /// The uniforms are written with the queue, so draw at most once per
    /// submitted encoder.
    pub fn draw(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        t: f64,
        style: Style,
        xform: [f32; 4],
    ) {
        let size = (target.width(), target.height());
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let (p, a) = Params::at(t, style, xform, size);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        let entries: Vec<[u32; 4]> = copy(a)
            .iter()
            .map(|c| [u32::from(c[0]), u32::from(c[1]), u32::from(c[2]), 0])
            .collect();
        gpu.queue
            .write_buffer(&self.copy, 0, bytemuck::cast_slice(&entries));
        let landscape = if p.state[0] == HOLD {
            &self.hoi
        } else {
            &self.grade
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("pam"),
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
        pass.set_pipeline(match style {
            Style::Classic => &self.classic,
            Style::Smooth => &self.smooth,
        });
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_bind_group(LANDSCAPE_GROUP, landscape.bind_group(), &[]);
        pass.draw(0..3, 0..1);
    }
}
