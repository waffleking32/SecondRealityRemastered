//! 3DSINFLD's GPU side (spec §4.8), one shader module (`sinfld.wgsl`) for
//! both styles:
//!
//! - classic: the CPU index grid ([`raster::classic`] in
//!   [`Grid::for_framing`]) as an `R8Uint` texture, drawn full-screen,
//!   single-sample, into the target's resolved `view` through the palette.
//!   It is uploaded when the picture or the grid changes and recreated only
//!   when the grid's size changes;
//! - smooth: the instanced terrain patches ([`world::patches_into`]), depth
//!   tested against the target's `depth_view`, into its `msaa_view` resolved
//!   into `view` (or `view` with one sample). The averaged height tables and
//!   the light's slopes live in two read-only storage buffers, a (height,
//!   slope) pair a word, uploaded once. The palette is the real-valued
//!   [`smooth_palette`]; classic's is the port's integers. Before the terrain,
//!   in the same pass, a full-screen night sky, so the terrain's horizon
//!   does not end against flat black: near-black at the top rising to a
//!   faint deep-blue glow at the horizon row, scaled by [`sky_fade`] so it is
//!   black whenever the risen terrain is.
//!
//! Before tick 2 (`picture` is `None`) both styles clear to black; classic's
//! sky stays black.

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, DEPTH_FORMAT, Gpu, Target};

use crate::palette::{DRAWN, palette, smooth_palette};
use crate::raster::{self, Grid};
use crate::timeline::{SinfldState, Timeline};
use crate::world::{
    self, CELL_BYTES, COLOUR_OFFSET, Camera, FOCAL, GROUND_OFFSET, HORIZON_ROW, J_FADE, J_MAX,
    MAX_INDEX, MAX_PATCHES, PATCH_QUADS, PHI, PRINCIPAL_X, REF_H, REF_W, ROW_UNITS, STEP_BYTES,
    Z_PER_H,
};

/// The tables' (P, Q) period in bytes.
const PQ_PERIOD: f64 = 65_536.0;
/// A patch's vertices a side.
const PATCH_SIDE: u32 = PATCH_QUADS + 1;
/// Two triangles a quad.
const PATCH_INDICES: u32 = PATCH_QUADS * PATCH_QUADS * 6;
/// The light, in (right, forward, up) before normalising (spec §4.6).
const LIGHT: [f64; 3] = [-0.4, -0.45, 0.8];
/// The `startrise` at and above which smooth's sky is black: the screen is
/// black from `sr` 112 in the original (spec §3).
const SKY_BLACK_SR: f64 = 112.0;

/// The uniform block's `vec4<f32>` slots (see `sinfld.wgsl`'s `U`).
const VIEW: usize = 0;
const TO_REF: usize = 1;
const GRID: usize = 2;
const EYE: usize = 3;
const MISC: usize = 4;
const LIGHT_SLOT: usize = 5;
const PAL: usize = 6;
const SLOTS: usize = PAL + DRAWN;

type Uniforms = [[f32; 4]; SLOTS];

/// One patch instance: its eye-relative world origin in bytes.
type PatchInstance = [f32; 2];

/// The light in world (X, Y, up) for `cam`'s heading, unit length, and
/// `1 / up` (flat ground keeps the palette's value).
fn light(cam: &Camera) -> [f32; 4] {
    let (right, forward) = (cam.right(), cam.forward());
    let v = [
        LIGHT[0] * right[0] + LIGHT[1] * forward[0],
        LIGHT[0] * right[1] + LIGHT[1] * forward[1],
        LIGHT[2],
    ];
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let l = v.map(|c| c / n);
    [l[0] as f32, l[1] as f32, l[2] as f32, (1.0 / l[2]) as f32]
}

/// Smooth's sky brightness for `startrise` `sr`: 1 when fully risen,
/// falling linearly to 0 at `sr` 112 (the terrain's black-out) and above, so
/// the sky rises and sinks with the terrain.
fn sky_fade(sr: f64) -> f64 {
    (1.0 - sr / SKY_BLACK_SR).clamp(0.0, 1.0)
}

/// Classic's grid texture for one grid size.
struct GridTexture {
    size: (u32, u32),
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    /// The picture and grid whose cells it holds.
    holds: Option<(usize, Grid)>,
}

/// The pipelines, the uniform block, the height and instance buffers and
/// the size-dependent grid texture.
pub struct SinfldPass {
    params: wgpu::Buffer,
    params_group: wgpu::BindGroup,
    heights_group: wgpu::BindGroup,
    grid_layout: wgpu::BindGroupLayout,
    classic: wgpu::RenderPipeline,
    terrain_layout: wgpu::PipelineLayout,
    shader: wgpu::ShaderModule,
    /// Smooth's (sky, terrain) pipelines, by sample count.
    terrain: Vec<(u32, wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    indices: wgpu::Buffer,
    instances: wgpu::Buffer,
    grid: Option<GridTexture>,
    grid_builds: u32,
    uniforms: Box<Uniforms>,
    /// The uniform block's palette slots for classic (the port's integers)
    /// and for smooth (the same construction in real arithmetic).
    classic_palette: Box<[[f32; 4]; DRAWN]>,
    smooth_palette: Box<[[f32; 4]; DRAWN]>,
    patches: Vec<PatchInstance>,
}

impl SinfldPass {
    /// Builds the pipelines and uploads `timeline`'s averaged tables and
    /// their slopes once.
    pub fn new(gpu: &Gpu, timeline: &Timeline) -> SinfldPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sinfld"),
            source: wgpu::ShaderSource::Wgsl(srr_gpu::with_wgsl(&shader_source()).into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sinfld params"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let init = |label, contents: &[u8], usage: wgpu::BufferUsages| {
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: contents.len() as u64,
                usage: usage | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            gpu.queue.write_buffer(&buffer, 0, contents);
            buffer
        };
        // A word is (height, the light's slope per word): `vec2<f32>`.
        let (heights, slopes) = (timeline.heights(), timeline.slopes());
        let words = |t: usize| -> Vec<[f32; 2]> {
            heights[t]
                .iter()
                .zip(&slopes[t])
                .map(|(&h, &d)| [h, d])
                .collect()
        };
        let w1 = init(
            "sinfld w1",
            bytemuck::cast_slice(&words(0)),
            wgpu::BufferUsages::STORAGE,
        );
        let w2 = init(
            "sinfld w2",
            bytemuck::cast_slice(&words(1)),
            wgpu::BufferUsages::STORAGE,
        );
        let quads: Vec<u16> = (0..PATCH_QUADS)
            .flat_map(|j| (0..PATCH_QUADS).map(move |i| (i, j)))
            .flat_map(|(i, j)| {
                let at = |i: u32, j: u32| (j * PATCH_SIDE + i) as u16;
                let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
                [a, b, c, a, c, d]
            })
            .collect();
        assert_eq!(quads.len(), PATCH_INDICES as usize);
        let indices = init(
            "sinfld patch indices",
            bytemuck::cast_slice(&quads),
            wgpu::BufferUsages::INDEX,
        );
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sinfld patches"),
            size: (MAX_PATCHES * std::mem::size_of::<PatchInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let params_layout = srr_gpu::bind_group_layout(
            device,
            "sinfld params",
            both,
            &[srr_gpu::buffer_binding(wgpu::BufferBindingType::Uniform)],
        );
        let params_group = srr_gpu::bind_group(
            device,
            "sinfld params",
            &params_layout,
            &[params.as_entire_binding()],
        );
        let storage = srr_gpu::buffer_binding(wgpu::BufferBindingType::Storage { read_only: true });
        let heights_layout =
            srr_gpu::bind_group_layout(device, "sinfld heights", both, &[storage, storage]);
        let heights_group = srr_gpu::bind_group(
            device,
            "sinfld heights",
            &heights_layout,
            &[w1.as_entire_binding(), w2.as_entire_binding()],
        );
        let grid_layout = srr_gpu::bind_group_layout(
            device,
            "sinfld grid",
            wgpu::ShaderStages::FRAGMENT,
            &[srr_gpu::texture_2d(wgpu::TextureSampleType::Uint)],
        );
        let layout = |label, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let classic_layout = layout(
            "sinfld classic",
            &[Some(&params_layout), Some(&grid_layout)],
        );
        let terrain_layout = layout(
            "sinfld terrain",
            &[Some(&params_layout), Some(&heights_layout)],
        );
        let classic = srr_gpu::fullscreen_pipeline_in(
            device,
            "sinfld classic",
            Some(&classic_layout),
            &shader,
            "fs_classic",
            COLOR_FORMAT.into(),
        );
        let mut pass = SinfldPass {
            params,
            params_group,
            heights_group,
            grid_layout,
            classic,
            terrain_layout,
            shader,
            terrain: Vec::new(),
            indices,
            instances,
            grid: None,
            grid_builds: 0,
            uniforms: Box::new([[0.0; 4]; SLOTS]),
            classic_palette: Box::new([[0.0; 4]; DRAWN]),
            smooth_palette: Box::new([[0.0; 4]; DRAWN]),
            patches: Vec::with_capacity(MAX_PATCHES),
        };
        // The player's and export's sample count, built up front.
        pass.terrain_pipeline(gpu, srr_gpu::SAMPLES);
        for (slot, entry) in pass.classic_palette.iter_mut().zip(palette()) {
            *slot = [
                f32::from(entry[0]),
                f32::from(entry[1]),
                f32::from(entry[2]),
                0.0,
            ];
        }
        for (slot, [r, g, b]) in pass.smooth_palette.iter_mut().zip(smooth_palette()) {
            *slot = [r, g, b, 0.0];
        }
        pass
    }

    /// How many times classic's grid texture has been (re)built: once per
    /// change of the grid's size.
    pub fn grid_builds(&self) -> u32 {
        self.grid_builds
    }

    /// Smooth's sky and terrain pipelines for `samples` samples, built on
    /// first use.
    fn terrain_pipeline(&mut self, gpu: &Gpu, samples: u32) -> usize {
        if let Some(i) = self.terrain.iter().position(|(s, _, _)| *s == samples) {
            return i;
        }
        let sky = gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sinfld sky"),
                layout: Some(&self.terrain_layout),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vs_fullscreen"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some("fs_sky"),
                    compilation_options: Default::default(),
                    targets: &[Some(COLOR_FORMAT.into())],
                }),
                primitive: Default::default(),
                // Under everything: no depth test, no depth write.
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::Always),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            });
        let pipeline = gpu
            .device
            .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sinfld terrain"),
                layout: Some(&self.terrain_layout),
                vertex: wgpu::VertexState {
                    module: &self.shader,
                    entry_point: Some("vs_terrain"),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<PatchInstance>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &wgpu::vertex_attr_array![0 => Float32x2],
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &self.shader,
                    entry_point: Some("fs_terrain"),
                    compilation_options: Default::default(),
                    targets: &[Some(COLOR_FORMAT.into())],
                }),
                primitive: wgpu::PrimitiveState {
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: samples,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            });
        self.terrain.push((samples, sky, pipeline));
        self.terrain.len() - 1
    }

    /// Draws `state`, in its own style, into `target`'s resolved `view` (any
    /// sample count).
    ///
    /// The uniforms, instances and grid are written with the queue, so draw
    /// at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        timeline: &Timeline,
        state: &SinfldState,
        frame: &Framing,
    ) {
        let picture = match state.picture {
            Some(p) if frame.width > 0 && frame.height > 0 => p,
            // The cleared page (or nothing to draw into).
            _ => {
                srr_gpu::clear_pass(enc, "sinfld clear", &target.view);
                return;
            }
        };
        self.uniforms[VIEW] = frame.reference_to_ndc(REF_W, REF_H);
        self.uniforms[TO_REF] = frame.pixel_to_reference(REF_W, REF_H);
        match state.style {
            Style::Classic => self.draw_classic(gpu, enc, target, timeline, picture, frame),
            Style::Smooth => self.draw_smooth(gpu, enc, target, timeline, state, frame),
        }
    }

    fn draw_classic(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        timeline: &Timeline,
        picture: f64,
        frame: &Framing,
    ) {
        let grid = Grid::for_framing(frame).within(gpu.max_texture_side());
        self.uniforms[PAL..].copy_from_slice(&self.classic_palette[..]);
        self.uniforms[GRID] = [
            grid.a0 as f32,
            grid.row0 as f32,
            grid.cols as f32,
            grid.rows as f32,
        ];
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&self.uniforms[..]));
        let k = picture as usize;
        self.ensure_grid(gpu, grid.cols, grid.rows);
        let tex = self.grid.as_mut().expect("ensured above");
        if tex.holds != Some((k, grid)) {
            let cells = raster::classic(timeline.waves(), &timeline.shots()[k], &grid);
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
                    bytes_per_row: Some(grid.cols),
                    rows_per_image: Some(grid.rows),
                },
                tex.texture.size(),
            );
            tex.holds = Some((k, grid));
        }
        let tex = self.grid.as_ref().expect("ensured above");
        let mut pass = srr_gpu::clear_pass(enc, "sinfld classic", &target.view);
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
        state: &SinfldState,
        frame: &Framing,
    ) {
        let cam = timeline.camera(state, frame);
        let pq = world::to_pq(cam.eye).map(|v| v.rem_euclid(PQ_PERIOD));
        self.uniforms[EYE] = [
            pq[0] as f32,
            pq[1] as f32,
            cam.psi.cos() as f32,
            cam.psi.sin() as f32,
        ];
        let fade = sky_fade(state.sr);
        self.uniforms[MISC] = [cam.shift as f32, fade as f32, 0.0, 0.0];
        self.uniforms[LIGHT_SLOT] = light(&cam);
        self.uniforms[PAL..].copy_from_slice(&self.smooth_palette[..]);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&self.uniforms[..]));
        world::patches_into(&cam, frame, &mut self.patches);
        if !self.patches.is_empty() {
            gpu.queue
                .write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.patches));
        }
        let pipeline = self.terrain_pipeline(gpu, target.samples());
        let mut pass = target.clear_pass(enc, "sinfld terrain", true);
        pass.set_bind_group(0, &self.params_group, &[]);
        pass.set_bind_group(1, &self.heights_group, &[]);
        if fade > 0.0 {
            pass.set_pipeline(&self.terrain[pipeline].1);
            pass.draw(0..3, 0..1);
        }
        if self.patches.is_empty() {
            return;
        }
        pass.set_pipeline(&self.terrain[pipeline].2);
        pass.set_vertex_buffer(0, self.instances.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint16);
        pass.draw_indexed(0..PATCH_INDICES, 0, 0..self.patches.len() as u32);
    }

    /// Classic's `w`×`h` grid texture, rebuilt only when the size changes.
    fn ensure_grid(&mut self, gpu: &Gpu, w: u32, h: u32) {
        if self.grid.as_ref().is_some_and(|g| g.size == (w, h)) {
            return;
        }
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sinfld grid"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        let bind_group = srr_gpu::bind_group(
            &gpu.device,
            "sinfld grid",
            &self.grid_layout,
            &[wgpu::BindingResource::TextureView(&view)],
        );
        self.grid = Some(GridTexture {
            size: (w, h),
            texture,
            bind_group,
            holds: None,
        });
        self.grid_builds += 1;
    }
}

/// `sinfld.wgsl` behind the constants it shares with [`world`].
fn shader_source() -> String {
    format!(
        "const ROW_UNITS: f32 = {:?};\n\
         const SIN_PHI: f32 = {:?};\nconst COS_PHI: f32 = {:?};\n\
         const STEP_BYTES: f32 = {:?};\nconst Z_PER_H: f32 = {:?};\n\
         const FOCAL: f32 = {:?};\nconst PRINCIPAL_X: f32 = {:?};\n\
         const HORIZON_ROW: f32 = {:?};\nconst GROUND_OFFSET: f32 = {:?};\n\
         const COLOUR_OFFSET: f32 = {:?};\nconst MAX_INDEX: f32 = {:?};\n\
         const J_FADE: f32 = {:?};\nconst J_MAX: f32 = {:?};\n\
         const CELL_BYTES: f32 = {:?};\nconst PATCH_SIDE: u32 = {}u;\n{}",
        ROW_UNITS as f32,
        PHI.sin() as f32,
        PHI.cos() as f32,
        STEP_BYTES as f32,
        Z_PER_H as f32,
        FOCAL as f32,
        PRINCIPAL_X as f32,
        HORIZON_ROW as f32,
        GROUND_OFFSET as f32,
        COLOUR_OFFSET as f32,
        MAX_INDEX as f32,
        J_FADE as f32,
        J_MAX as f32,
        CELL_BYTES as f32,
        PATCH_SIDE,
        include_str!("sinfld.wgsl")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    #[test]
    fn the_sky_fades_with_the_rise() {
        assert_eq!(sky_fade(0.0), 1.0);
        assert_eq!(sky_fade(56.0), 0.5);
        for sr in [112.0, 115.0, 141.0, 154.0, 160.0] {
            assert_eq!(sky_fade(sr), 0.0, "sr {sr}");
        }
    }

    #[test]
    fn the_light_leaves_flat_ground_unchanged() {
        for psi in [0.0, 0.3, TAU * 165.0 / 1024.0] {
            let cam = Camera {
                eye: [0.0; 2],
                psi,
                shift: 0.0,
            };
            let l = light(&cam);
            let norm = l[..3].iter().map(|c| c * c).sum::<f32>().sqrt();
            assert!((norm - 1.0).abs() < 1e-6);
            // Flat ground: n = up, n·L / L_up = 1.
            assert!((l[2] * l[3] - 1.0).abs() < 1e-6);
            // Behind and to the left: against forward and right.
            let dot = |a: [f64; 2]| f64::from(l[0]) * a[0] + f64::from(l[1]) * a[1];
            assert!(
                dot(cam.right()) < 0.0 && dot(cam.forward()) < 0.0,
                "psi {psi}"
            );
        }
    }
}
