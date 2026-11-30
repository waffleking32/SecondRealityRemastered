//! Texture sizes, and sampled textures uploaded once.

use wgpu::util::DeviceExt;

use crate::Gpu;

/// The size of a single-layer `width` × `height` texture.
pub fn extent(width: u32, height: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width,
        height,
        depth_or_array_layers: 1,
    }
}

/// A `w` × `h` texture of `format` with `layers` array layers holding `bytes`
/// (layer after layer, rows tightly packed): one mip, single-sample, for
/// binding.
pub fn texture_with_data(
    gpu: &Gpu,
    label: &str,
    format: wgpu::TextureFormat,
    (w, h, layers): (u32, u32, u32),
    bytes: &[u8],
) -> wgpu::Texture {
    gpu.device.create_texture_with_data(
        &gpu.queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: layers,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytes,
    )
}
