//! [`PictureDecoder`]: the GPU passes that decode an index picture through a palette into an
//! [`PictureTexture`] and build its mips.

use srr_gpu::Gpu;

use crate::Palette;
use crate::texture::{Input, MaskRule, PictureTexture};

/// The decode and mip pipelines and their layouts; shared by every [`PictureTexture`] it fills.
pub struct PictureDecoder {
    /// The palette decode (sharp-pixels spec §3.1).
    decode: wgpu::RenderPipeline,
    /// One mip level from the one above.
    down: wgpu::RenderPipeline,
    group0: wgpu::BindGroupLayout,
    down_layout: wgpu::BindGroupLayout,
}

fn texture_entry(binding: u32, sample_type: wgpu::TextureSampleType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

impl PictureDecoder {
    /// Builds the pipelines.
    pub fn new(gpu: &Gpu) -> PictureDecoder {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("srr-picture decode"),
            source: wgpu::ShaderSource::Wgsl(
                srr_gpu::with_wgsl(include_str!("decode.wgsl")).into(),
            ),
        });
        let non_filterable = wgpu::TextureSampleType::Float { filterable: false };
        let group0 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("srr-picture group 0"),
            entries: &[
                uniform_entry(0),
                uniform_entry(1),
                texture_entry(2, wgpu::TextureSampleType::Uint),
            ],
        });
        let down_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("srr-picture down"),
            entries: &[texture_entry(0, non_filterable)],
        });
        let pipeline = |label: &str, group: &wgpu::BindGroupLayout, fs: &str| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(group)],
                immediate_size: 0,
            });
            srr_gpu::fullscreen_pipeline_in(
                device,
                label,
                Some(&layout),
                &shader,
                fs,
                wgpu::TextureFormat::Rgba16Float.into(),
            )
        };
        PictureDecoder {
            decode: pipeline("srr-picture decode", &group0, "fs_decode"),
            down: pipeline("srr-picture down", &down_layout, "fs_down"),
            group0,
            down_layout,
        }
    }

    /// Decodes `input` through `palette` into `out`'s level 0, then [`PictureDecoder::mips`]: each
    /// texel is its palette colour in linear light (times the mask when `input.cutout`), alpha the
    /// mask (sharp-pixels spec §3.1). `out` must be [`PictureTexture::new`] of `input.size`. Writes
    /// `out`'s params and palette buffers with `queue.write_buffer`, so one `run` per
    /// `PictureTexture` per submit.
    pub fn run(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        input: &Input,
        palette: &Palette,
        out: &PictureTexture,
    ) {
        assert_eq!(
            out.size(),
            input.size,
            "the PictureTexture is not PictureTexture::new of this picture's size"
        );
        let (kind, arg) = match input.mask {
            MaskRule::None => (0u32, 0u32),
            MaskRule::Green => (1, 0),
            MaskRule::IndexAtLeast(n) => (2, u32::from(n)),
            MaskRule::IndexIsNot(n) => (3, u32::from(n)),
        };
        let params: [u32; 8] = [
            input.size.0,
            input.size.1,
            kind,
            arg,
            u32::from(input.cutout),
            0,
            0,
            0,
        ];
        gpu.queue.write_buffer(
            &out.params,
            0,
            &params
                .iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<u8>>(),
        );
        let pal_bytes: Vec<u8> = palette
            .0
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        gpu.queue.write_buffer(&out.palette, 0, &pal_bytes);

        let g0 = srr_gpu::bind_group(
            &gpu.device,
            "srr-picture group 0",
            &self.group0,
            &[
                out.params.as_entire_binding(),
                out.palette.as_entire_binding(),
                wgpu::BindingResource::TextureView(input.index),
            ],
        );
        srr_gpu::draw_fullscreen(enc, out.level_view(0), &self.decode, Some(&g0));
        self.mips(gpu, enc, out);
    }

    /// Levels 1.. of `out` from level 0 by a 2x2 box (odd sizes fold the edge in, as
    /// `mips::mip_chain`).
    pub fn mips(&self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, out: &PictureTexture) {
        for level in 1..out.mip_levels() {
            let bind = srr_gpu::bind_group(
                &gpu.device,
                "srr-picture down",
                &self.down_layout,
                &[wgpu::BindingResource::TextureView(
                    out.level_view(level - 1),
                )],
            );
            srr_gpu::draw_fullscreen(enc, out.level_view(level), &self.down, Some(&bind));
        }
    }
}
