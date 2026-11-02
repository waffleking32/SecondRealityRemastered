//! Float target to display format: clamp, linear to sRGB, optional ordered dither.

use crate::{Gpu, Target};

/// The view format to tonemap into for a destination texture or swapchain of `format`.
///
/// It is `format`'s non-sRGB twin, so the sRGB encode always happens in the tonemap shader rather
/// than in a driver's fixed-function encoder: readback ([`crate::render_to_rgba`]), export and the
/// live swapchain then produce the same bytes. Create the destination with this format in its
/// `view_formats` (when it differs), view it with this format, and build the [`Tonemap`] for it.
pub fn shader_encode_format(format: wgpu::TextureFormat) -> wgpu::TextureFormat {
    format.remove_srgb_suffix()
}

/// Draws a [`Target`] onto a same-sized 8-bit (or any colour) destination.
pub struct Tonemap {
    layout: wgpu::BindGroupLayout,
    plain: wgpu::RenderPipeline,
    dithered: wgpu::RenderPipeline,
}

impl Tonemap {
    pub fn new(gpu: &Gpu, out_format: wgpu::TextureFormat) -> Tonemap {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tonemap.wgsl"),
            source: wgpu::ShaderSource::Wgsl(
                concat!(
                    include_str!("srgb.wgsl"),
                    "\n",
                    include_str!("tonemap.wgsl")
                )
                .into(),
            ),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tonemap"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tonemap"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let out_srgb = if out_format.is_srgb() { 1.0 } else { 0.0 };
        let pipeline = |dither: f64| {
            let constants = [("DITHER", dither), ("OUT_SRGB", out_srgb)];
            let options = wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("tonemap"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs"),
                    compilation_options: options.clone(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: options,
                    targets: &[Some(wgpu::ColorTargetState {
                        format: out_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Tonemap {
            plain: pipeline(0.0),
            dithered: pipeline(1.0),
            layout,
        }
    }

    /// Records the tonemap of `src` onto `dst`, which should have `src`'s size.
    pub fn run(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        src: &Target,
        dst: &wgpu::TextureView,
        dither: bool,
    ) {
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tonemap"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&src.view),
            }],
        });
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("tonemap"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst,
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
        pass.set_pipeline(if dither { &self.dithered } else { &self.plain });
        pass.set_bind_group(0, &bind, &[]);
        pass.draw(0..3, 0..1);
    }
}
