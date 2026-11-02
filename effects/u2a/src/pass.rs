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
//!
//! Smooth (§4.6, §4.9): `fs_landscape_smooth` samples ALKU's canvas
//! (`landscape::canvas`, uploaded by [`LandscapeGpu`]) through
//! `landscape_view(u, v, 320, lod)` = `landscape_smooth(u + 320, v/1.2, lod,
//! 480)`, with `lod` = [`landscape::canvas_lod`]: panorama position
//! (u + 320, v/1.2), so page row Y (v = 1.2·(Y − 25)) is band row Y − 25
//! (`landscape_smooth` adds the canvas's `EXTEND` rows of sky itself), and
//! the ground is magnified about column 480, the view's centre (ruling
//! AK-M2). These are ALKU's own calls, so ALKU's smooth end and U2A's smooth
//! start are the same lookup. Per frame:
//!
//! 1. the landscape into `msaa_view` (or `view` with 1 sample), clearing the
//!    depth to 0 and writing depth 0 (reversed Z: infinitely far), both
//!    stored for the object pass; outside Flight it resolves into `view`
//!    itself;
//! 2. in Flight, [`ObjectPass::draw`] in smooth style (U2E's depth, 4× MSAA,
//!    lighting and ramps), which loads them and resolves into `view`. The
//!    Sippi's panels keep their place but take its hull's depth
//!    ([`crate::decals`]), so depth shows every panel, as the original's
//!    painter's order does;
//! 3. while the end overlay f > 0 in Flight (ruling UA6), the landscape again
//!    into the resolved 1-sample `view` (the object pass discards its
//!    multisampled colour and depth), blended `src·f + dst·(1 − f)` with a
//!    constant factor and no depth: object pixels mix toward the landscape
//!    behind them, landscape pixels stay.

use landscape::gpu::LANDSCAPE_GROUP;
use landscape::{LandscapeGpu, Panorama};
use srr_core::Style;
use srr_gpu::{COLOR_FORMAT, DEPTH_FORMAT, Gpu, SAMPLES, Target, srgb};
use visu::coplanar::Layers;
use visu::fixed::{DrawConfig, OrderHacks};
use visu::objects::{DELTA, ObjectPass, ObjectUniforms};
use visu::poses::PoseSource;
use visu::scene::Scene;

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
    /// Smooth's landscape with depth, for 1 and [`SAMPLES`] samples.
    smooth: [wgpu::RenderPipeline; 2],
    /// Smooth's end overlay: 1 sample, constant blend, no depth.
    overlay: wgpu::RenderPipeline,
    objects: ObjectPass,
    layers: Layers,
    /// The scene with its decals flattened ([`crate::decals::flattened`]),
    /// and its layers: smooth's decal depths.
    smooth_scene: Scene,
    smooth_layers: Layers,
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
        let pipeline =
            |label: &str, fs: &str, blend: Option<wgpu::BlendState>, depth: bool, samples: u32| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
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
                        targets: &[Some(wgpu::ColorTargetState {
                            format: COLOR_FORMAT,
                            blend,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    primitive: Default::default(),
                    // `vs_full` puts the triangle at z = 0: depth 0, reversed Z's far.
                    depth_stencil: depth.then_some(wgpu::DepthStencilState {
                        format: DEPTH_FORMAT,
                        depth_write_enabled: Some(true),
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
                })
            };
        let classic = pipeline(
            "u2a landscape classic",
            "fs_landscape_classic",
            None,
            false,
            1,
        );
        let smooth = [1, SAMPLES].map(|samples| {
            pipeline(
                "u2a landscape smooth",
                "fs_landscape_smooth",
                None,
                true,
                samples,
            )
        });
        let constant = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::Constant,
            dst_factor: wgpu::BlendFactor::OneMinusConstant,
            operation: wgpu::BlendOperation::Add,
        };
        let overlay = pipeline(
            "u2a end overlay",
            "fs_landscape_smooth",
            Some(wgpu::BlendState {
                color: constant,
                alpha: constant,
            }),
            false,
            1,
        );
        let smooth_scene =
            crate::decals::flattened(crate::scene::load().expect("the embedded U2A scene loads"));
        let smooth_layers = Layers::new(&smooth_scene);
        let objects = ObjectPass::new(gpu);
        objects.set_palette(gpu, &crate::scene::palette());
        U2aPass {
            params,
            bind,
            landscape,
            classic,
            smooth,
            overlay,
            objects,
            layers: Layers::new(tl.scene()),
            smooth_scene,
            smooth_layers,
        }
    }

    /// Draws `state` into `target` through `xform` (reference units to NDC:
    /// [`landscape::band_transform`], [`ORIGINAL_GRID`] or [`FULL_GRID`]),
    /// with `tl`'s poses (the stream and the lead-ins). The target may have 1
    /// or [`SAMPLES`] samples; classic draws into its 1-sample `view`, smooth
    /// into `msaa_view` (resolved into `view`) or `view`. A target with no
    /// pixels records nothing.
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
            Style::Smooth => self.draw_smooth(gpu, enc, target, tl, poses, state, xform),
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
        if state.phase == Phase::Flight {
            self.draw_objects(gpu, enc, target, tl, poses, state, xform);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_smooth(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        tl: &Timeline,
        poses: &dyn PoseSource,
        state: &U2aState,
        xform: [f32; 4],
    ) {
        let flight = state.phase == Phase::Flight;
        {
            // In Flight the object pass loads the colour and depth and
            // resolves; otherwise this pass resolves and keeps nothing else.
            let (view, resolve, store) = match (&target.msaa_view, flight) {
                (Some(msaa), true) => (msaa, None, wgpu::StoreOp::Store),
                (Some(msaa), false) => (msaa, Some(&target.view), wgpu::StoreOp::Discard),
                (None, _) => (&target.view, None, wgpu::StoreOp::Store),
            };
            let depth_store = if flight {
                wgpu::StoreOp::Store
            } else {
                wgpu::StoreOp::Discard
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("u2a landscape smooth"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: resolve,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: depth_store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.smooth[usize::from(target.samples() > 1)]);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_bind_group(LANDSCAPE_GROUP, self.landscape.bind_group(), &[]);
            pass.draw(0..3, 0..1);
        }
        if !flight {
            return;
        }
        self.draw_objects(gpu, enc, target, tl, poses, state, xform);
        if state.overlay > 0.0 {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("u2a end overlay"),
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
            pass.set_pipeline(&self.overlay);
            let f = f64::from(state.overlay);
            pass.set_blend_constant(wgpu::Color {
                r: f,
                g: f,
                b: f,
                a: f,
            });
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_bind_group(LANDSCAPE_GROUP, self.landscape.bind_group(), &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// The instances at `state`: the mesh of whole state ⌊s⌋'s draw list at
    /// the poses of s, through visu's object pass in `state.style` (smooth
    /// with its decals at their base's depth).
    #[allow(clippy::too_many_arguments)]
    fn draw_objects(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        tl: &Timeline,
        poses: &dyn PoseSource,
        state: &U2aState,
        xform: [f32; 4],
    ) {
        let cfg = DrawConfig::at(tl.replay(), state.whole, OrderHacks::None);
        let mut mesh =
            visu::mesh::build(tl.scene(), poses, state.s, state.whole, &cfg, &self.layers);
        if state.style == Style::Smooth {
            let flat = visu::mesh::build(
                &self.smooth_scene,
                poses,
                state.s,
                state.whole,
                &cfg,
                &self.smooth_layers,
            );
            if !crate::decals::depth_onto(&mut mesh, &flat) {
                mesh = flat;
            }
        }
        let uniforms = ObjectUniforms::new(
            xform,
            &cfg.projection,
            DELTA,
            (target.width(), target.height()),
            &poses.camera(state.s),
            0.0,
        );
        self.objects
            .draw(gpu, enc, target, &mesh, &uniforms, state.style);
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
