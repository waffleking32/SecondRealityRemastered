//! U2A's GPU side (spec §4.2, §4.5, §4.9): the landscape pass, then visu's
//! object pass ([`ObjectPass`]) over it.
//!
//! The landscape pass is full screen. It takes each output pixel's centre to
//! reference units (u, v) through the inverse of `xform`
//! ([`landscape::band_transform`], equal to visu's `view_transform`, or a
//! grid), and (u, v) to panorama position (u + 320, v/1.2): page row Y
//! (v = 1.2·(Y − 25)) is band row Y − 25. It samples through `landscape::WGSL`
//! with [`LandscapeGpu`]'s bind group at [`LANDSCAPE_GROUP`], with ALKU's
//! pixel rules, so ALKU's last frame and U2A's first match.
//!
//! Classic (§4.5): `landscape_classic_at(u, v, 320)` into the target's
//! 1-sample `view`, black off the band; then, in Flight, the mesh of whole
//! state ⌊s⌋'s draw list at the poses of s, in painter's order, through the
//! merged palette, with no depth and no window clip (ruling UA3).

use landscape::gpu::LANDSCAPE_GROUP;
use landscape::{LandscapeGpu, Panorama};
use srr_core::Style;
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};
use visu::coplanar::Layers;
use visu::fixed::{DrawConfig, OrderHacks};
use visu::objects::{DELTA, ObjectPass, ObjectUniforms};
use visu::poses::PoseSource;

use crate::timeline::{Phase, Timeline, U2aState};

pub use visu::objects::{ORIGINAL_GRID, view_transform};

/// Maps the original's whole screen, u ∈ [0, 320) and v ∈ [−30, 210)
/// (rows 0–199, v = 1.2·(row − 25)), onto a 320 × 200 target: one target
/// pixel per original pixel.
pub const FULL_GRID: [f32; 4] = [2.0 / 320.0, -2.0 / 240.0, -1.0, 0.75];

/// The uniform block (`u2a.wgsl`'s `U`): xform, then width, height, the
/// canvas's level of detail and one unused float.
const PARAMS_BYTES: u64 = 2 * 16;

/// The landscape pipelines and their uniforms, the landscape's textures, and
/// the object pass with the merged palette.
pub struct U2aPass {
    params: wgpu::Buffer,
    bind: wgpu::BindGroup,
    landscape: LandscapeGpu,
    classic: wgpu::RenderPipeline,
    objects: ObjectPass,
    layers: Layers,
}

impl U2aPass {
    /// Uploads the landscape (the index panorama, its palette and smooth's
    /// canvas), builds the pipelines and gives the object pass the merged
    /// palette.
    pub fn new(gpu: &Gpu, tl: &Timeline) -> U2aPass {
        let device = &gpu.device;
        let p = Panorama::decode().expect("HOI.U decodes");
        let landscape = LandscapeGpu::new(gpu, &p, &landscape::canvas::build(&p));
        let source = srgb::with_wgsl(&format!(
            "{}\n{}",
            landscape::WGSL,
            include_str!("u2a.wgsl")
        ));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("u2a"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("u2a params"),
            size: PARAMS_BYTES,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("u2a"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("u2a"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            }],
        });
        assert_eq!(LANDSCAPE_GROUP, 1, "u2a's group 0, the landscape's 1");
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("u2a"),
            bind_group_layouts: &[Some(&layout), Some(landscape.layout())],
            immediate_size: 0,
        });
        let classic = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("u2a landscape classic"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_full"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_landscape_classic"),
                compilation_options: Default::default(),
                targets: &[Some(COLOR_FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let objects = ObjectPass::new(gpu);
        objects.set_palette(gpu, &crate::scene::palette());
        U2aPass {
            params,
            bind,
            landscape,
            classic,
            objects,
            layers: Layers::new(tl.scene()),
        }
    }

    /// Draws `state` into `target` through `xform` (reference units to NDC:
    /// [`landscape::band_transform`], [`ORIGINAL_GRID`] or [`FULL_GRID`]),
    /// with `tl`'s poses (the stream and the lead-ins). The target may have 1
    /// or `SAMPLES` samples; classic draws into its 1-sample `view`. A target
    /// with no pixels records nothing.
    ///
    /// The uniforms and vertices are written with the queue, so draw at most
    /// once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        tl: &Timeline,
        state: &U2aState,
        xform: [f32; 4],
    ) {
        self.draw_with(gpu, enc, target, tl, tl.poses(), state, xform);
    }

    /// Replaces the palette the objects read (6-bit entries); [`U2aPass::new`]
    /// sets the merged palette. For tests (an index palette names each
    /// pixel's entry).
    #[doc(hidden)]
    pub fn set_object_palette(&self, gpu: &Gpu, palette: &[[u8; 3]; 256]) {
        self.objects.set_palette(gpu, palette);
    }

    /// [`U2aPass::draw`] with the instances' poses from `poses` instead of
    /// `tl`'s. For tests: they compare the stream's own set with the
    /// lead-ins.
    #[doc(hidden)]
    #[allow(clippy::too_many_arguments)]
    pub fn draw_with(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        tl: &Timeline,
        poses: &dyn PoseSource,
        state: &U2aState,
        xform: [f32; 4],
    ) {
        let (w, h) = (target.width(), target.height());
        if w == 0 || h == 0 {
            return;
        }
        let params: [[f32; 4]; 2] = [
            xform,
            [w as f32, h as f32, landscape::canvas_lod(xform, w), 0.0],
        ];
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&params));
        match state.style {
            Style::Classic => self.draw_classic(gpu, enc, target, tl, poses, state, xform),
            Style::Smooth => unimplemented!("U2A's smooth style is Task 6's"),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_classic(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        tl: &Timeline,
        poses: &dyn PoseSource,
        state: &U2aState,
        xform: [f32; 4],
    ) {
        {
            // The pass covers every pixel, so the clear is only a default.
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("u2a landscape classic"),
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
            pass.set_pipeline(&self.classic);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_bind_group(LANDSCAPE_GROUP, self.landscape.bind_group(), &[]);
            pass.draw(0..3, 0..1);
        }
        if state.phase != Phase::Flight {
            return;
        }
        let cfg = DrawConfig::at(tl.replay(), state.whole, OrderHacks::None);
        let mesh = visu::mesh::build(tl.scene(), poses, state.s, state.whole, &cfg, &self.layers);
        let uniforms = ObjectUniforms::new(
            xform,
            &cfg.projection,
            DELTA,
            (target.width(), target.height()),
            &poses.camera(state.s),
            0.0,
        );
        self.objects
            .draw(gpu, enc, target, &mesh, &uniforms, Style::Classic);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The projection at every state is fov 0x22's: x′ = 360·X/Z + 159,
    /// y′ = 316·Y/Z + 99 (spec §4.1).
    #[test]
    fn the_projection_is_fov_0x22s() {
        let tl = Timeline::new();
        for n in [0, 1, 17, 260, 503, 521] {
            let p = DrawConfig::at(tl.replay(), n, OrderHacks::None).projection;
            assert_eq!((p.mul_x, p.mul_y, p.add_x, p.add_y), (360, 316, 159, 99));
        }
    }

    /// On the full grid every pixel centre is its page pixel's centre:
    /// u = x + ½, and v/1.2 = (row − 25) + ½, so band row = page row − 25.
    #[test]
    fn the_full_grid_is_the_page() {
        let [sx, sy, ox, oy] = FULL_GRID;
        for r in 0..200 {
            let ndc_y = 1.0 - (r as f32 + 0.5) / 200.0 * 2.0;
            let y = (ndc_y - oy) / sy / 1.2;
            assert!((y - (r as f32 - 24.5)).abs() < 0.01, "page row {r}: {y}");
        }
        for c in 0..320 {
            let ndc_x = (c as f32 + 0.5) / 320.0 * 2.0 - 1.0;
            let u = (ndc_x - ox) / sx;
            assert!((u - (c as f32 + 0.5)).abs() < 0.01, "column {c}: {u}");
        }
    }
}
