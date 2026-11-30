//! The linear float render target every effect draws into.

use crate::Gpu;

/// Colour format of [`Target::view`].
pub const COLOR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// MSAA sample count of the [`Target`] every effect renders into (player, export and goldens).
pub const SAMPLES: u32 = 4;
/// Format of [`Target::depth_view`].
pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// A linear `Rgba16Float` colour target with matching depth, optionally multisampled.
///
/// With `samples == 1`, draw into `view` and `msaa_view` is `None`. With more samples, draw into
/// `msaa_view` and resolve into `view`. `depth_view` always has `samples` samples.
pub struct Target {
    pub texture: wgpu::Texture,
    pub view: wgpu::TextureView,
    pub msaa_view: Option<wgpu::TextureView>,
    pub depth_view: wgpu::TextureView,
    width: u32,
    height: u32,
    samples: u32,
}

impl Target {
    pub fn new(gpu: &Gpu, width: u32, height: u32, samples: u32) -> Target {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let make = |label, format, sample_count, usage| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size,
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let texture = make(
            "srr target",
            COLOR_FORMAT,
            1,
            attach | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        let msaa_view = (samples > 1).then(|| {
            make("srr target msaa", COLOR_FORMAT, samples, attach).create_view(&Default::default())
        });
        let depth_view = make("srr target depth", DEPTH_FORMAT, samples, attach)
            .create_view(&Default::default());
        Target {
            view: texture.create_view(&Default::default()),
            texture,
            msaa_view,
            depth_view,
            width,
            height,
            samples,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn samples(&self) -> u32 {
        self.samples
    }

    /// Begins a render pass over the whole target, cleared to black: into `msaa_view` resolved
    /// into `view` when it has samples, else into `view`; with `depth_view` cleared to 1 when
    /// `depth` is set. Nothing reads the multisampled colour or the depth after the pass, so they
    /// are discarded rather than written back (at 4K that is about 265 MB a frame saved).
    pub fn clear_pass<'e>(
        &self,
        enc: &'e mut wgpu::CommandEncoder,
        label: &str,
        depth: bool,
    ) -> wgpu::RenderPass<'e> {
        let (view, resolve_target, store) = match &self.msaa_view {
            Some(msaa) => (msaa, Some(&self.view), wgpu::StoreOp::Discard),
            None => (&self.view, None, wgpu::StoreOp::Store),
        };
        enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store,
                },
            })],
            depth_stencil_attachment: depth.then_some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }
}
