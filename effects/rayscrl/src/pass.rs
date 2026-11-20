//! RAYSCRL's GPU side (spec §4.8): one full-screen pass per style, drawn
//! single-sample into the target's resolved `view`.
//!
//! - **Classic** reads the reference grid ([`crate::grid`]): `grid_texel`
//!   (`R16Uint`, `m·8192 + band·158 + col` or `0xFFFF`) and `grid_bg`
//!   (`R8Uint`), rebuilt only when the grid's extent changes, and computes
//!   `N_m`, the window's texel and the colour key as §4.2 in integer maths.
//!   The tick's faded palette (§4.3) is written per frame, linear.
//! - **Smooth** ray-traces the scene model of §4.4 per sample, with the strip
//!   as a textured plane on every segment (§4.7).
//!
//! Static resources: the strip `font` (`R8Uint` 400×34), the strip palette
//! (linear, alpha 1 for a non-zero index), smooth's decoded strip (an
//! `Enhanced` 400×34 with mips: linear colour premultiplied by the mask
//! `index ≠ 0`, alpha the mask; read as sharp pixels by `picture_pixels`,
//! review round 3), or in its place the `sword` replacement art (review
//! round 4: premultiplied, filtered by `picture_sample` at the level in the
//! art's own texels), with a linear clamping sampler, and the scene's constants
//! in a uniform block, all from [`crate::scene`] and [`crate::strip`].
//!
//! Not adapted from the port: the port draws the original's blitter. The
//! reference-to-output transform is TECHNO's (`effects/techno/src/pass.rs`).

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};
use srr_picture::{Enhanced, Enhancer, Input, MaskRule, Palette, art};

use crate::data::{Data, FONT_LEN, STRIP_ROWS, STRIP_WIDTH};
use crate::grid::{self, Grid, GridExtent};
use crate::scene::{self, Material, V3};
use crate::smooth::{STRIP_SHIFT, WATER_REFLECTS_STRIP};
use crate::strip::{COL, ROW};
use crate::timeline::{RayscrlState, Timeline};

/// Smooth's samples a pixel: 4 rotated-grid samples (spec §4.7), the
/// shader's `SAMPLES`.
pub const SMOOTH_SAMPLES: u32 = 4;

/// `rayscrl.wgsl`'s `Frame`, as `vec4` slots.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct FrameUniforms {
    pub view: [f32; 4],
    pub size: [f32; 4],
    pub time: [f32; 4],
    pub fade_limit: [f32; 4],
    pub fade_sub: [f32; 4],
    pub classic: [i32; 4],
    pub grid: [i32; 4],
}

/// `rayscrl.wgsl`'s `Scene`, as `vec4` slots.
type SceneUniforms = [[f32; 4]; 27];

/// `[kx, ky, cx, cy]`: an output pixel position (pixels, y down) to
/// reference units `(x, 1.2·row)`, `ref = p · k + c`, onto
/// [`grid::view_rect`]: `fit_inside(320, 240)` centred on column 160, and
/// on row 100 unless a tall shape's top would pass the top visible row
/// (ruling RS-M3). Both styles use it.
pub fn view_transform(frame: &Framing) -> [f32; 4] {
    let (l, t, r, b) = grid::view_rect(frame);
    let row = grid::ROW_UNITS;
    [
        ((r - l) / f64::from(frame.width)) as f32,
        ((b - t) * row / f64::from(frame.height)) as f32,
        l as f32,
        (t * row) as f32,
    ]
}

/// The per-frame uniforms for `state`.
pub fn frame_uniforms(
    state: &RayscrlState,
    frame: &Framing,
    extent: Option<GridExtent>,
) -> FrameUniforms {
    let lim = |v: [f64; 3]| [v[0] as f32, v[1] as f32, v[2] as f32, 0.0];
    let e = extent.unwrap_or(GridExtent {
        x0: 0,
        y0: 0,
        w: 1,
        h: 1,
    });
    FrameUniforms {
        view: view_transform(frame),
        size: [frame.width as f32, frame.height as f32, 0.0, 0.0],
        time: [
            state.tick as f32,
            state.n_s.unwrap_or(0.0) as f32,
            if state.n_s.is_some() { 1.0 } else { 0.0 },
            state.phase as f32,
        ],
        fade_limit: lim(state.fade_limit),
        fade_sub: lim(state.fade_sub),
        classic: [state.tick as i32, e.x0, e.y0, 0],
        grid: [e.w as i32, e.h as i32, 0, 0],
    }
}

fn v4(v: V3, w: f64) -> [f32; 4] {
    [v[0] as f32, v[1] as f32, v[2] as f32, w as f32]
}

fn material(m: &Material) -> [[f32; 4]; 2] {
    [
        v4(m.pigment, m.ambient),
        [m.diffuse as f32, m.phong as f32, m.reflection as f32, 0.0],
    ]
}

fn coefficients(c: &[f64; 9]) -> [[f32; 4]; 3] {
    let mut out = [[0.0f32; 4]; 3];
    for (i, &v) in c.iter().enumerate() {
        out[i / 4][i % 4] = v as f32;
    }
    out
}

/// The scene's constants (spec §4.8): camera, box, fit, spheres, light,
/// materials.
pub fn scene_uniforms() -> SceneUniforms {
    let (ea, eb) = (*scene::BOX_EA, *scene::BOX_EB);
    let (aa, bb, ab) = (scene::dot(ea, ea), scene::dot(eb, eb), scene::dot(ea, eb));
    let det = aa * bb - ab * ab;
    // a = dot(p, da), b = dot(p, db): the Gram matrix's inverse applied.
    let da = scene::scale(
        scene::sub(scene::scale(ea, bb), scene::scale(eb, ab)),
        1.0 / det,
    );
    let db = scene::scale(
        scene::sub(scene::scale(eb, aa), scene::scale(ea, ab)),
        1.0 / det,
    );
    let mut u: Vec<[f32; 4]> = vec![
        v4(scene::CAM_L, 0.0),
        v4(*scene::CAM_D, 0.0),
        v4(*scene::CAM_R, 0.0),
        v4(*scene::CAM_U, 0.0),
        v4(*scene::BOX_O, 0.0),
        v4(*scene::BOX_N, 0.0),
        v4(da, 0.0),
        v4(db, 0.0),
    ];
    u.extend(coefficients(&COL));
    u.extend(coefficients(&ROW));
    for (c, r) in scene::SPHERES {
        u.push(v4(c, r));
    }
    u.push(v4(scene::LIGHT, 0.0));
    for m in [
        scene::SPHERE_MATERIAL,
        scene::WATER_MATERIAL,
        scene::SKY_MATERIAL,
    ] {
        u.extend(material(&m));
    }
    u.push([
        scene::WATER_Y as f32,
        scene::WATER_X_MAX as f32,
        scene::WATER_Z_MAX as f32,
        scene::SKY_Y as f32,
    ]);
    u.push([
        scene::RIPPLE_AMOUNT as f32,
        scene::RIPPLE_FREQUENCY as f32,
        scene::FOG_DISTANCE as f32,
        scene::PHONG_SIZE as f32,
    ]);
    u.push([
        STRIP_SHIFT as f32,
        grid::STRIP_A_MAX as f32,
        scene::BOX_A_MAX as f32,
        scene::BOX_B_MAX as f32,
    ]);
    u.push([f32::from(u8::from(WATER_REFLECTS_STRIP)), 0.0, 0.0, 0.0]);
    u.try_into().expect("the Scene block's slot count")
}

/// A 6-bit palette, linear (`srr_gpu::srgb`), alpha `alpha(e)`.
fn linear_palette(pal: &[[u8; 3]; 256], alpha: impl Fn(usize) -> f32) -> [[f32; 4]; 256] {
    std::array::from_fn(|e| {
        let c = pal[e].map(|v| srgb::decode(f32::from(v) / 63.0));
        [c[0], c[1], c[2], alpha(e)]
    })
}

/// The classic grid's textures and the bind group that reads them.
struct GridResources {
    extent: GridExtent,
    bind_group: wgpu::BindGroup,
}

/// What every bind group shares.
struct Shared {
    layout: wgpu::BindGroupLayout,
    frame_buf: wgpu::Buffer,
    scene_buf: wgpu::Buffer,
    palettes: wgpu::Buffer,
    font: wgpu::TextureView,
    /// Smooth's decoded strip, and its sampler.
    strip: Enhanced,
    strip_sampler: wgpu::Sampler,
}

/// The pass: its pipelines, uniform buffers, textures and classic's grid.
pub struct RayscrlPass {
    data: Data,
    shared: Shared,
    classic: wgpu::RenderPipeline,
    smooth: wgpu::RenderPipeline,
    /// Smooth binds a 1×1 placeholder grid.
    smooth_group: wgpu::BindGroup,
    grid: Option<GridResources>,
    grid_builds: usize,
}

const PALETTE_BYTES: u64 = 256 * 16;

impl Shared {
    fn bind_group(
        &self,
        device: &wgpu::Device,
        texel: &wgpu::TextureView,
        bg: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("rayscrl"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.frame_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.scene_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.palettes.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&self.font),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(texel),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(bg),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(self.strip.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(&self.strip_sampler),
                },
            ],
        })
    }
}

impl RayscrlPass {
    /// Builds the pipelines and uploads the strip, its palette and the
    /// scene's constants. Smooth's strip is the bundled `sword` art when
    /// `assets/art/` holds one (review round 4).
    pub fn new(gpu: &Gpu, timeline: &Timeline) -> RayscrlPass {
        RayscrlPass::with_art(gpu, timeline, art::lookup("sword"))
    }

    /// [`RayscrlPass::new`] with smooth's strip from the `sword` PNG `art`
    /// (RGBA, a whole multiple 2..=8 of 400×34, alpha the cut-out), or
    /// decoded from the strip's indices when `None`. Classic never reads it.
    ///
    /// # Panics
    ///
    /// When `art` is not a usable `sword` file.
    pub fn with_art(gpu: &Gpu, timeline: &Timeline, art: Option<&[u8]>) -> RayscrlPass {
        let device = &gpu.device;
        let data = timeline.data.clone();
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("rayscrl"),
            source: wgpu::ShaderSource::Wgsl(
                srgb::with_wgsl(&srr_picture::with_wgsl(include_str!("rayscrl.wgsl"))).into(),
            ),
        });
        let frame_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rayscrl frame"),
            size: std::mem::size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let su = scene_uniforms();
        let scene_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rayscrl scene"),
            size: std::mem::size_of::<SceneUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&scene_buf, 0, bytemuck::cast_slice(&su));
        let palettes = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("rayscrl palettes"),
            size: 2 * PALETTE_BYTES,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let strip = linear_palette(&data.pal, |e| if e == 0 { 0.0 } else { 1.0 });
        gpu.queue
            .write_buffer(&palettes, PALETTE_BYTES, bytemuck::cast_slice(&strip));
        assert_eq!(data.font.len(), FONT_LEN);
        let font = upload(
            gpu,
            "rayscrl MIEKKA.SCI strip",
            wgpu::TextureFormat::R8Uint,
            STRIP_WIDTH as u32,
            STRIP_ROWS as u32,
            &data.font,
        );
        // Smooth's strip: the `sword` replacement art when given (review
        // round 4), else decoded once. Either way the palette never changes
        // (the fade is applied to the final colour).
        let strip_size = (STRIP_WIDTH as u32, STRIP_ROWS as u32);
        let strip_enhanced = match art {
            Some(png) => Enhanced::from_art(gpu, png, strip_size, true).unwrap_or_else(|e| {
                panic!("assets/art/sword.png (bundled replacement art) is unusable: {e:#}")
            }),
            None => {
                let enhanced = Enhanced::new(gpu, strip_size);
                let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("rayscrl strip decode"),
                });
                Enhancer::new(gpu).run(
                    gpu,
                    &mut enc,
                    &Input {
                        index: &font,
                        size: strip_size,
                        mask: MaskRule::IndexIsNot(0),
                        cutout: true,
                    },
                    &Palette::from_6bit(&data.pal),
                    &enhanced,
                );
                gpu.queue.submit([enc.finish()]);
                enhanced
            }
        };
        // Clamping: past the strip's edges the shader's own coverage is 0.
        let strip_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("rayscrl strip"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let buffer = |ty| wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Uint,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("rayscrl"),
            entries: &[
                entry(0, buffer(wgpu::BufferBindingType::Uniform)),
                entry(1, buffer(wgpu::BufferBindingType::Uniform)),
                entry(
                    2,
                    buffer(wgpu::BufferBindingType::Storage { read_only: true }),
                ),
                entry(3, texture),
                entry(4, texture),
                entry(5, texture),
                entry(
                    6,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    7,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("rayscrl"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |entry_point: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry_point),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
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
        let classic = pipeline("fs_classic");
        let smooth = pipeline("fs_smooth");
        let shared = Shared {
            layout,
            frame_buf,
            scene_buf,
            palettes,
            font,
            strip: strip_enhanced,
            strip_sampler,
        };
        let one_texel = upload(
            gpu,
            "rayscrl placeholder grid",
            wgpu::TextureFormat::R16Uint,
            1,
            1,
            bytemuck::cast_slice(&[crate::data::NO_LIST]),
        );
        let one_bg = upload(
            gpu,
            "rayscrl placeholder bg",
            wgpu::TextureFormat::R8Uint,
            1,
            1,
            &[0],
        );
        let smooth_group = shared.bind_group(device, &one_texel, &one_bg);
        RayscrlPass {
            data,
            shared,
            classic,
            smooth,
            smooth_group,
            grid: None,
            grid_builds: 0,
        }
    }

    /// Builds classic's grid for `frame` ahead of the first classic draw
    /// (from `Effect::prepare`), so that frame does not wait for it.
    pub fn prepare_classic(&mut self, gpu: &Gpu, frame: &Framing) {
        self.ensure_grid(gpu, frame);
    }

    /// Classic's grid for `frame`, built and uploaded when its extent is new.
    /// A resize that changes the extent rebuilds it synchronously in `draw`
    /// (≤ 0.03 s in release at the clamp limits), so export stays
    /// deterministic; a live window drag rebuilds only when it crosses a
    /// 16-cell step.
    fn ensure_grid(&mut self, gpu: &Gpu, frame: &Framing) -> GridExtent {
        let extent = GridExtent::from(frame);
        if self.grid.as_ref().is_none_or(|g| g.extent != extent) {
            let Grid { texel, bg, .. } = grid::build(&self.data, extent);
            let texel = upload(
                gpu,
                "rayscrl grid texel",
                wgpu::TextureFormat::R16Uint,
                extent.w,
                extent.h,
                bytemuck::cast_slice(&texel),
            );
            let bg = upload(
                gpu,
                "rayscrl grid bg",
                wgpu::TextureFormat::R8Uint,
                extent.w,
                extent.h,
                &bg,
            );
            let bind_group = self.shared.bind_group(&gpu.device, &texel, &bg);
            self.grid = Some(GridResources { extent, bind_group });
            self.grid_builds += 1;
        }
        extent
    }

    /// How many classic grids were built so far.
    pub fn grid_builds(&self) -> usize {
        self.grid_builds
    }

    /// Draws `state` over the whole of `target.view` (single-sample).
    ///
    /// The uniforms are written with `queue.write_buffer`, so draw at most
    /// once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &RayscrlState,
        frame: &Framing,
        style: Style,
    ) {
        let extent = match style {
            Style::Classic => {
                let extent = self.ensure_grid(gpu, frame);
                let pal = linear_palette(&state.palette, |_| 1.0);
                gpu.queue
                    .write_buffer(&self.shared.palettes, 0, bytemuck::cast_slice(&pal));
                Some(extent)
            }
            Style::Smooth => None,
        };
        let u = frame_uniforms(state, frame, extent);
        gpu.queue
            .write_buffer(&self.shared.frame_buf, 0, bytemuck::bytes_of(&u));
        let (pipeline, group) = match style {
            Style::Classic => (
                &self.classic,
                &self.grid.as_ref().expect("built above").bind_group,
            ),
            Style::Smooth => (&self.smooth, &self.smooth_group),
        };
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("rayscrl"),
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// A `w`×`h` texture of `format` from tightly packed `bytes`.
fn upload(
    gpu: &Gpu,
    label: &str,
    format: wgpu::TextureFormat,
    w: u32,
    h: u32,
    bytes: &[u8],
) -> wgpu::TextureView {
    let texel_bytes = format
        .block_copy_size(None)
        .expect("an uncompressed format");
    assert_eq!(bytes.len(), (w * h * texel_bytes) as usize, "{label}");
    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };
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
            bytes_per_row: Some(w * texel_bytes),
            rows_per_image: Some(h),
        },
        size,
    );
    texture.create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    fn apply(k: [f32; 4], px: f32, py: f32) -> (f32, f32) {
        (px * k[0] + k[2], (py * k[1] + k[3]) / 1.2)
    }

    #[test]
    fn the_view_is_the_reference_frame_centred() {
        let k = view_transform(&frame(1600, 1200));
        assert_eq!(apply(k, 0.0, 0.0), (0.0, 0.0));
        let (x, y) = apply(k, 1600.0, 1200.0);
        assert!((x - 320.0).abs() < 1e-4 && (y - 200.0).abs() < 1e-4);
        let (l, _) = apply(view_transform(&frame(320, 180)), 0.0, 0.0);
        assert!((l + 53.333).abs() < 1e-3, "{l}");
        // 9:16 is anchored at the top visible row (RS-M3), and still holds
        // the whole original.
        let k = view_transform(&frame(180, 320));
        let (l, top) = apply(k, 0.0, 0.0);
        assert!(l.abs() < 1e-4 && (top + 66.0).abs() < 1e-4, "{l} {top}");
        let (r, bottom) = apply(k, 180.0, 320.0);
        assert!((r - 320.0).abs() < 1e-3 && (bottom - 408.074).abs() < 1e-3);
    }

    #[test]
    fn the_scene_block_carries_the_model() {
        let u = scene_uniforms();
        assert_eq!(u[0][..3], [10.0, 50.0, -50.0]);
        // The dual vectors invert the face's axes.
        let p = scene::sub(scene::box_at(37.0, -11.0), *scene::BOX_O);
        let (da, db) = (u[6], u[7]);
        let a = p[0] * f64::from(da[0]) + p[1] * f64::from(da[1]) + p[2] * f64::from(da[2]);
        let b = p[0] * f64::from(db[0]) + p[1] * f64::from(db[1]) + p[2] * f64::from(db[2]);
        assert!(
            (a - 37.0).abs() < 1e-4 && (b + 11.0).abs() < 1e-4,
            "{a} {b}"
        );
        assert_eq!(u[8][0], COL[0] as f32);
        assert_eq!(u[11][0], ROW[0] as f32);
        assert_eq!(u[14], [33.0, 10.0, -33.0, 20.0]);
        assert_eq!(u[26][0], 1.0);
    }
}
