//! The WGSL every shader gets prepended (sRGB functions and `vs_fullscreen`), and the helpers for
//! the most common pass, one triangle over the viewport into one colour target: the effects build
//! their bufferless passes with [`fullscreen_pipeline_in`] and [`clear_pass`], and probes and tools
//! draw whole pictures with [`fullscreen_pipeline`] and [`draw_fullscreen`].

use crate::{Gpu, srgb};

/// `shader` with the shared WGSL prepended: `srgb.wgsl` (`srgb_encode`, `srgb_decode`,
/// `srgb_decode6`) and the vertex entry point `vs_fullscreen`, one triangle covering the viewport.
pub fn with_wgsl(shader: &str) -> String {
    format!(
        "{}
{}
{shader}",
        srgb::WGSL,
        include_str!("fullscreen.wgsl")
    )
}

/// A pipeline that runs the fragment entry point `fs` of `wgsl` (with [`with_wgsl`]'s shared
/// WGSL prepended) over the viewport into one unblended `format` attachment. Its bind group
/// layouts come from the shader (`get_bind_group_layout`).
pub fn fullscreen_pipeline(
    gpu: &Gpu,
    label: &str,
    wgsl: &str,
    fs: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let module = gpu
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(label),
            source: wgpu::ShaderSource::Wgsl(with_wgsl(wgsl).into()),
        });
    fullscreen_pipeline_in(&gpu.device, label, None, &module, fs, format.into())
}

/// A pipeline that runs `module`'s `vs_fullscreen` and fragment entry point `fs` into one
/// `target` attachment, single-sampled, with no vertex buffers and no depth.
pub fn fullscreen_pipeline_in(
    device: &wgpu::Device,
    label: &str,
    layout: Option<&wgpu::PipelineLayout>,
    module: &wgpu::ShaderModule,
    fs: &str,
    target: wgpu::ColorTargetState,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout,
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_fullscreen"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs),
            compilation_options: Default::default(),
            targets: &[Some(target)],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Begins a render pass with `view` as its one colour attachment, cleared to black and stored;
/// no depth.
pub fn clear_pass<'e>(
    enc: &'e mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
) -> wgpu::RenderPass<'e> {
    clear_pass_to(enc, label, view, wgpu::Color::BLACK)
}

/// [`clear_pass`], cleared to `colour` instead of black.
pub fn clear_pass_to<'e>(
    enc: &'e mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    colour: wgpu::Color,
) -> wgpu::RenderPass<'e> {
    enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(colour),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

/// Records a pass that clears `view` to black and draws `pipeline` (from
/// [`fullscreen_pipeline`]) over it, with `group` at index 0 when given.
pub fn draw_fullscreen(
    enc: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    group: Option<&wgpu::BindGroup>,
) {
    let mut pass = clear_pass(enc, "srr fullscreen", view);
    pass.set_pipeline(pipeline);
    if let Some(group) = group {
        pass.set_bind_group(0, group, &[]);
    }
    pass.draw(0..3, 0..1);
}
