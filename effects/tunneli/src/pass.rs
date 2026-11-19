//! TUNNELI's GPU side (spec §4.4, §4.5): the view transform from reference
//! units to NDC, landscape or rotated a quarter turn for portrait, and the
//! instanced dot pass, one quad per dot, single-sample into the target's
//! resolved `view`.

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};

use crate::dots::{Dot, MAX_DOTS};

/// The reference frame, 320 × 240 square units, and its centre.
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;
/// The uniform block: scale, offset, misc.
const VIEW_FLOATS: usize = 8;
/// Two triangles a quad.
const QUAD_VERTICES: u32 = 6;

/// Reference units `(x, y)` to NDC: `ndc = p · scale + offset`, where `p` is
/// `(x, y)`, or `(y, x)` when `rotate` is set.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewTransform {
    pub scale: [f32; 2],
    pub offset: [f32; 2],
    /// Portrait: the tunnel turned 90° clockwise about (160, 120).
    pub rotate: bool,
    /// Reference units per output pixel.
    pub units_per_px: f32,
}

impl ViewTransform {
    /// `(x, y)` in reference units to NDC.
    pub fn apply(&self, x: f32, y: f32) -> [f32; 2] {
        let p = if self.rotate { [y, x] } else { [x, y] };
        [
            p[0] * self.scale[0] + self.offset[0],
            p[1] * self.scale[1] + self.offset[1],
        ]
    }
}

/// Spec §4.4. Landscape fits 320 × 240 inside the frame, centred. Portrait
/// fits 240 × 320 in screen axes, centred, rotated 90° clockwise: reference
/// x runs down the screen and reference y from right to left,
/// `ndc_x = −(y − 120)·2/ew`, `ndc_y = −(x − 160)·2/eh`.
pub fn view_transform(frame: &Framing) -> ViewTransform {
    let (cx, cy) = (REF_W / 2.0, REF_H / 2.0);
    if frame.is_portrait() {
        let (ew, eh) = frame.fit_inside(REF_H, REF_W);
        ViewTransform {
            scale: [(-2.0 / ew) as f32, (-2.0 / eh) as f32],
            offset: [(2.0 * cy / ew) as f32, (2.0 * cx / eh) as f32],
            rotate: true,
            units_per_px: (ew / f64::from(frame.width)) as f32,
        }
    } else {
        let (ew, eh) = frame.fit_inside(REF_W, REF_H);
        ViewTransform {
            scale: [(2.0 / ew) as f32, (-2.0 / eh) as f32],
            offset: [(-2.0 * cx / ew) as f32, (2.0 * cy / eh) as f32],
            rotate: false,
            units_per_px: (ew / f64::from(frame.width)) as f32,
        }
    }
}

/// The uniform block for `frame` and `style`.
fn view_uniforms(frame: &Framing, style: Style) -> [f32; VIEW_FLOATS] {
    let t = view_transform(frame);
    let flag = |b: bool| if b { 1.0 } else { 0.0 };
    [
        t.scale[0],
        t.scale[1],
        t.offset[0],
        t.offset[1],
        t.units_per_px,
        flag(t.rotate),
        flag(style == Style::Classic),
        0.0,
    ]
}

/// The dot pipeline (both styles, a style uniform), the uniform buffer and a
/// fixed instance buffer of [`MAX_DOTS`] dots.
pub struct TunneliPass {
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    view: wgpu::Buffer,
    instances: wgpu::Buffer,
}

impl TunneliPass {
    pub fn new(gpu: &Gpu) -> TunneliPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tunneli"),
            source: wgpu::ShaderSource::Wgsl(srgb::with_wgsl(include_str!("tunneli.wgsl")).into()),
        });
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tunneli view"),
            size: (VIEW_FLOATS * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("tunneli dots"),
            size: (MAX_DOTS * std::mem::size_of::<Dot>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tunneli view"),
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
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tunneli view"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tunneli"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let over = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tunneli dots"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_dot"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Dot>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x2],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_dot"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: COLOR_FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: over,
                        alpha: over,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        TunneliPass {
            pipeline,
            bind_group,
            view,
            instances,
        }
    }

    /// Clears `target.view` to black and draws `dots` (at most [`MAX_DOTS`],
    /// far to near) into it, single-sample.
    ///
    /// The uniforms and instances are written with `queue.write_buffer`, so
    /// draw at most once per submitted encoder.
    pub fn draw(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        dots: &[Dot],
        frame: &Framing,
        style: Style,
    ) {
        debug_assert!(dots.len() <= MAX_DOTS, "{} dots", dots.len());
        let dots = &dots[..dots.len().min(MAX_DOTS)];
        gpu.queue.write_buffer(
            &self.view,
            0,
            bytemuck::cast_slice(&view_uniforms(frame, style)),
        );
        if !dots.is_empty() {
            gpu.queue
                .write_buffer(&self.instances, 0, bytemuck::cast_slice(dots));
        }
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tunneli dots"),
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
        if !dots.is_empty() {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..QUAD_VERTICES, 0..dots.len() as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5
    }

    #[test]
    fn view_transform_centres_and_rotates() {
        let wide = view_transform(&Framing {
            width: 320,
            height: 180,
        });
        let tall = view_transform(&Framing {
            width: 180,
            height: 320,
        });
        assert!(close(wide.apply(160.0, 120.0), [0.0, 0.0]));
        assert!(close(tall.apply(160.0, 120.0), [0.0, 0.0]));

        assert!(!wide.rotate);
        assert!(close(wide.apply(0.0, 120.0), [-0.75, 0.0]));
        assert!(close(wide.apply(320.0, 120.0), [0.75, 0.0]));
        assert!(close(wide.apply(160.0, 0.0), [0.0, 1.0]));

        assert!(tall.rotate);
        // Reference x runs down the screen: 0 at the top, 320 at the bottom.
        assert!(close(tall.apply(0.0, 120.0), [0.0, 0.75]));
        assert!(close(tall.apply(320.0, 120.0), [0.0, -0.75]));
        // Reference y runs from right to left.
        assert!(close(tall.apply(160.0, 0.0), [1.0, 0.0]));
        assert!(close(tall.apply(160.0, 240.0), [-1.0, 0.0]));
        // A quarter turn clockwise keeps the handedness: the reference's
        // right (+x) becomes down, its down (+y) becomes left.
        let (o, dx, dy) = (
            tall.apply(160.0, 120.0),
            tall.apply(161.0, 120.0),
            tall.apply(160.0, 121.0),
        );
        assert!(dx[1] < o[1] && (dx[0] - o[0]).abs() < 1e-6);
        assert!(dy[0] < o[0] && (dy[1] - o[1]).abs() < 1e-6);

        assert!((wide.units_per_px - 240.0 / 180.0).abs() < 1e-6);
        assert!((tall.units_per_px - 240.0 / 180.0).abs() < 1e-6);
    }
}
