//! U2E's GPU side (spec §4.8): the intro pass, the void clear and smooth's
//! world pass, around visu's object pass ([`ObjectPass`]).
//!
//! The intro (ticks < 282) is a full-screen pass: the column u ∈ [68, 253) at
//! full height and the sides elsewhere (§4.2), into the target's resolved
//! `view`; classic tests pixel centres, smooth takes exact coverage. Smooth
//! lays the column out in the frame's [`StripLayout`]: in a portrait frame
//! it is a band across the frame.
//!
//! From tick 282 classic clears `view` to classic's DAC entry 255 (§4.5,
//! §4.7) and the object pass draws the frame's mesh
//! ([`crate::mesh::build`]) over it in painter's order, through the faded
//! DAC ([`fade_dac_of`]).
//!
//! Smooth's world pass (the road plane and the sky, §4.6) clears and stores
//! `msaa_view` (or `view` with one sample) and the target's reversed-Z depth
//! (cleared to 0); the object pass loads both, draws the same mesh with
//! depth compare `Greater` (§4.6, §4.8) and resolves.

use srr_core::{Framing, StripLayout, Style};
use srr_gpu::{COLOR_FORMAT, DEPTH_FORMAT, Gpu, SAMPLES, Target, srgb};
pub use visu::objects::{ORIGINAL_GRID, view_transform};
use visu::objects::{ObjectPass, ObjectUniforms};
use visu::poses::CameraPose;

use crate::fixed;
use crate::mesh::Vertex;
use crate::timeline::{Phase, U2eState, fade_dac_of};

/// The uniform block: xform, proj, misc, size, the camera's three rows and
/// the intro's strip layout.
const PARAMS_BYTES: u64 = 8 * 16;

/// The intro's strip layout for a `width`×`height` target drawn through
/// `xform` (`u2e.wgsl`'s `strip`): the layout's reference u to NDC x as
/// `[scale, offset]`, and whether the layout is turned.
///
/// An upright layout is the target itself, through `xform`. A turned one
/// (smooth, portrait) is the target on its side through that frame's own
/// [`view_transform`].
fn strip_uniform(xform: [f32; 4], width: u32, height: u32, style: Style) -> [f32; 4] {
    let layout = StripLayout::of(&Framing { width, height }, style);
    if layout.turned {
        let turned = view_transform(&layout.frame);
        [turned[0], turned[2], 1.0, 0.0]
    } else {
        [xform[0], xform[2], 0.0, 0.0]
    }
}

/// The intro and world pipelines and their uniforms, and the object pass
/// with the palette it fades.
pub struct U2ePass {
    params: wgpu::Buffer,
    bind: wgpu::BindGroup,
    intro: wgpu::RenderPipeline,
    intro_smooth: wgpu::RenderPipeline,
    /// Indexed by `samples > 1`: for a 1-sample target and a [`SAMPLES`] one.
    world: [wgpu::RenderPipeline; 2],
    objects: ObjectPass,
    /// The palette [`U2ePass::upload_palette`] last set; classic draws it
    /// through the fade's DAC, smooth's ramps read it.
    palette: [[u8; 3]; 256],
}

impl U2ePass {
    /// Builds the pipelines and takes the main palette.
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
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("u2e"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("u2e"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("u2e"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = |label, fs, depth: Option<wgpu::CompareFunction>, samples: u32| {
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
                    targets: &[Some(COLOR_FORMAT.into())],
                }),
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
        let intro = pipeline("u2e intro", "fs_intro_classic", None, 1);
        let intro_smooth = pipeline("u2e intro smooth", "fs_intro_smooth", None, 1);
        let world = [1, SAMPLES].map(|samples| {
            pipeline(
                "u2e world",
                "fs_world",
                Some(wgpu::CompareFunction::Always),
                samples,
            )
        });
        U2ePass {
            params,
            bind,
            intro,
            intro_smooth,
            world,
            objects: ObjectPass::new(gpu),
            palette: crate::scene::palette(),
        }
    }

    /// Replaces the palette the objects read (6-bit entries); [`U2ePass::new`]
    /// takes the main palette. Classic shows it through the fade's DAC.
    pub fn upload_palette(&mut self, _gpu: &Gpu, palette: &[[u8; 3]; 256]) {
        self.palette = *palette;
    }

    /// Draws `state` into `target` through `xform` ([`view_transform`] or
    /// [`ORIGINAL_GRID`]): the intro into `view`; then in classic the void
    /// and `mesh` in painter's order into `view`, in smooth the world and
    /// `mesh` with depth into `msaa_view` (resolved) or `view`. The target
    /// may have 1 or [`SAMPLES`] samples.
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
        let objects = ObjectUniforms::new(xform, &projection, 4.0 * state.fade);
        let [cam0, cam1, cam2] = camera_rows(&state.camera);
        let params: [[f32; 4]; 8] = [
            xform,
            [
                objects.mul[0],
                objects.mul[1],
                objects.add[0],
                objects.add[1],
            ],
            [0.0, state.fade, state.intro.0, state.intro.1],
            [target.width() as f32, target.height() as f32, 0.0, 0.0],
            cam0,
            cam1,
            cam2,
            strip_uniform(xform, target.width(), target.height(), state.style),
        ];
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::cast_slice(&params));

        if state.phase == Phase::Intro {
            let mut pass = self.colour_pass(enc, &target.view, wgpu::Color::BLACK);
            pass.set_bind_group(0, &self.bind, &[]);
            pass.set_pipeline(match state.style {
                Style::Classic => &self.intro,
                Style::Smooth => &self.intro_smooth,
            });
            pass.draw(0..3, 0..1);
            return;
        }
        match state.style {
            Style::Classic => {
                self.objects
                    .set_palette(gpu, &fade_dac_of(&self.palette, state.fade as u32));
                drop(self.colour_pass(enc, &target.view, void_colour(&self.palette, state.fade)));
            }
            Style::Smooth => {
                self.objects.set_palette(gpu, &self.palette);
                self.draw_world(enc, target);
            }
        }
        self.objects
            .draw(gpu, enc, target, mesh, &objects, state.style);
    }
}

impl U2ePass {
    /// A pass over the 1-sample `view`, cleared to `clear`.
    fn colour_pass<'e>(
        &self,
        enc: &'e mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        clear: wgpu::Color,
    ) -> wgpu::RenderPass<'e> {
        enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("u2e"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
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
        })
    }

    /// Smooth's world: clears and stores the colour (`msaa_view`, or `view`
    /// with one sample) and the depth, for the object pass to load.
    fn draw_world(&self, enc: &mut wgpu::CommandEncoder, target: &Target) {
        let view = target.msaa_view.as_ref().unwrap_or(&target.view);
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("u2e world"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_pipeline(&self.world[usize::from(target.samples() > 1)]);
        pass.draw(0..3, 0..1);
    }
}

/// The camera's world-to-camera rotation rows, with its world position's
/// component `i` in row i's w (`u2e.wgsl`'s `cam0`–`cam2`).
fn camera_rows(camera: &CameraPose) -> [[f32; 4]; 3] {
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

/// The page clear, index 255, through classic's DAC over `palette` at fade
/// step `fade`, in linear light.
fn void_colour(palette: &[[u8; 3]; 256], fade: f32) -> wgpu::Color {
    let entry = fade_dac_of(palette, fade as u32)[usize::from(crate::reference::CLEAR)];
    let c = |v: u8| f64::from(srgb::decode(f32::from(v) / 63.0));
    wgpu::Color {
        r: c(entry[0]),
        g: c(entry[1]),
        b: c(entry[2]),
        a: 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_projects_with_the_originals_multipliers() {
        let p = fixed::projection();
        assert_eq!((p.mul_x, p.mul_y, p.add_x, p.add_y), (446, 391, 159, 99));
    }

    /// Smooth's intro stands in the frame's strip layout: the target's own
    /// transform in landscape, 4:3 and square frames and in classic; the
    /// transform of the frame on its side, flagged, in a portrait frame.
    #[test]
    fn the_intro_takes_the_strip_layout() {
        let frame = |width, height| Framing { width, height };
        for (w, h, style) in [
            (3840, 2160, Style::Smooth),
            (1600, 1200, Style::Smooth),
            (1000, 1000, Style::Smooth),
            (2160, 3840, Style::Classic),
        ] {
            let x = view_transform(&frame(w, h));
            assert_eq!(strip_uniform(x, w, h, style), [x[0], x[2], 0.0, 0.0]);
        }
        let x = view_transform(&frame(2160, 3840));
        let side = view_transform(&frame(3840, 2160));
        assert_eq!(
            strip_uniform(x, 2160, 3840, Style::Smooth),
            [side[0], side[2], 1.0, 0.0]
        );
        // 9:16 on its side is 16:9: the 320 units span the layout's width.
        assert_eq!((side[0], side[2]), (2.0 / 320.0, -1.0));
    }

    #[test]
    fn the_void_is_black_and_fades_from_main_0() {
        let main = crate::scene::palette();
        assert_eq!(
            void_colour(&main, 0.0),
            wgpu::Color {
                a: 1.0,
                ..wgpu::Color::BLACK
            }
        );
        let half = void_colour(&main, 8.0);
        let grey = f64::from(srgb::decode(32.0 / 63.0));
        assert!((half.r - grey).abs() < 1e-6 && half.r == half.g && half.g == half.b);
    }

    /// The void fades the palette the objects fade, not the embedded one.
    #[test]
    fn the_void_fades_the_palette_it_is_given() {
        let mut other = crate::scene::palette();
        other[0] = [20, 0, 0];
        let red = void_colour(&other, 1.0);
        assert!((red.r - f64::from(srgb::decode(24.0 / 63.0))).abs() < 1e-6);
        assert_eq!(
            (red.g, red.b),
            (
                f64::from(srgb::decode(4.0 / 63.0)),
                f64::from(srgb::decode(4.0 / 63.0))
            )
        );
    }
}
