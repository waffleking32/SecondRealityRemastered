//! [`Enhancer`]: the GPU passes that turn an index picture and a palette into an [`Enhanced`].

use srr_gpu::Gpu;

use crate::enhanced::{Enhanced, Input, MaskRule};
use crate::{Palette, Tuning};

/// The pipelines and layouts of the enhancer; shared by every [`Enhanced`] it fills.
pub struct Enhancer {
    device: wgpu::Device,
    /// Scale 1: the palette decode (sharp-pixels spec §3.1).
    decode: wgpu::RenderPipeline,
    classify: wgpu::RenderPipeline,
    upscale: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    group0: wgpu::BindGroupLayout,
    group1: wgpu::BindGroupLayout,
    down_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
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

impl Enhancer {
    /// Builds the pipelines with the production [`Tuning`].
    pub fn new(gpu: &Gpu) -> Enhancer {
        Enhancer::with_tuning(gpu, &Tuning::default())
    }

    /// Builds the pipelines with `t` as the pipeline constants.
    pub fn with_tuning(gpu: &Gpu, t: &Tuning) -> Enhancer {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("srr-picture enhance"),
            source: wgpu::ShaderSource::Wgsl(
                srr_gpu::srgb::with_wgsl(include_str!("enhance.wgsl")).into(),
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
        let group1 = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("srr-picture group 1"),
            entries: &[
                texture_entry(0, non_filterable),
                texture_entry(1, wgpu::TextureSampleType::Float { filterable: true }),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let down_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("srr-picture down"),
            entries: &[texture_entry(0, non_filterable)],
        });
        let layout = |label, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let layout_1 = layout("srr-picture pass 1", &[Some(&group0)]);
        let layout_2 = layout("srr-picture pass 2", &[Some(&group0), Some(&group1)]);
        let layout_down = layout("srr-picture down", &[Some(&down_layout)]);
        let constants = [
            ("T_LO", f64::from(t.t_lo)),
            ("T_HI", f64::from(t.t_hi)),
            ("SIGMA_C", f64::from(t.sigma_c)),
            ("SIGMA_S", f64::from(t.sigma_s)),
            ("LV2_COEFFICIENT", f64::from(t.lv2_coefficient)),
            ("N_BAND", f64::from(t.n_band)),
            ("N_TEXTURE", f64::from(t.n_texture)),
            ("N_RADIUS", f64::from(t.n_radius)),
        ];
        let pipeline = |label: &str,
                        layout: &wgpu::PipelineLayout,
                        fs: &str,
                        targets: &[Option<wgpu::ColorTargetState>]| {
            let options = wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_full"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: options,
                    targets,
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let rgba = Some(wgpu::TextureFormat::Rgba16Float.into());
        let r = Some(wgpu::TextureFormat::R16Float.into());
        Enhancer {
            device: device.clone(),
            decode: pipeline(
                "srr-picture decode",
                &layout_1,
                "fs_decode",
                std::slice::from_ref(&rgba),
            ),
            classify: pipeline(
                "srr-picture classify",
                &layout_1,
                "fs_classify",
                &[rgba.clone(), r],
            ),
            upscale: pipeline(
                "srr-picture upscale",
                &layout_2,
                "fs_upscale",
                std::slice::from_ref(&rgba),
            ),
            down: pipeline("srr-picture down", &layout_down, "fs_down", &[rgba]),
            group0,
            group1,
            down_layout,
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("srr-picture linear clamp"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    /// Fills `out`'s level 0, then [`Enhancer::mips`]. An `out` of scale 1 is decoded: each texel
    /// is its palette colour in linear light (times the mask when `input.cutout`), alpha the mask
    /// (sharp-pixels spec §3.1). A larger one is enhanced: pass 1 into `out`'s scratch, pass 2 into
    /// its level 0. `out` must come from [`Enhanced::new`] with `input.size` as its picture. Writes
    /// `out`'s params and palette buffers with `queue.write_buffer`, so one `run` per `Enhanced`
    /// per submit.
    pub fn run(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        input: &Input,
        palette: &Palette,
        out: &Enhanced,
    ) {
        assert_eq!(
            out.picture(),
            input.size,
            "the Enhanced is for another picture size"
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
            out.scale(),
            kind,
            arg,
            u32::from(input.cutout),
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

        let g0 = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("srr-picture group 0"),
            layout: &self.group0,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: out.params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: out.palette.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(input.index),
                },
            ],
        });
        if out.scale() == 1 {
            full_screen(
                enc,
                "srr-picture decode",
                &[out.level_view(0)],
                &self.decode,
                &[&g0],
            );
            self.mips(enc, out);
            return;
        }
        let scratch = out
            .scratch
            .as_ref()
            .expect("Enhancer::run needs an Enhanced with scratch");
        let s_view = scratch.s.create_view(&Default::default());
        let e_view = scratch.e.create_view(&Default::default());
        let g1 = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("srr-picture group 1"),
            layout: &self.group1,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&s_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&e_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        full_screen(
            enc,
            "srr-picture pass 1",
            &[&s_view, &e_view],
            &self.classify,
            &[&g0],
        );
        full_screen(
            enc,
            "srr-picture pass 2",
            &[out.level_view(0)],
            &self.upscale,
            &[&g0, &g1],
        );
        self.mips(enc, out);
    }

    /// Levels 1.. of `out` from level 0 by a 2x2 box (odd sizes fold the edge in, as
    /// `mips::mip_chain`).
    pub fn mips(&self, enc: &mut wgpu::CommandEncoder, out: &Enhanced) {
        for level in 1..out.mip_levels() {
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("srr-picture down"),
                layout: &self.down_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(out.level_view(level - 1)),
                }],
            });
            full_screen(
                enc,
                "srr-picture mip",
                &[out.level_view(level)],
                &self.down,
                &[&bind],
            );
        }
    }
}

/// One full-screen triangle of `pipeline` into `targets`.
fn full_screen(
    enc: &mut wgpu::CommandEncoder,
    label: &str,
    targets: &[&wgpu::TextureView],
    pipeline: &wgpu::RenderPipeline,
    groups: &[&wgpu::BindGroup],
) {
    let attachments: Vec<Option<wgpu::RenderPassColorAttachment>> = targets
        .iter()
        .map(|view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })
        })
        .collect();
    let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &attachments,
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    for (i, g) in groups.iter().enumerate() {
        pass.set_bind_group(i as u32, *g, &[]);
    }
    pass.draw(0..3, 0..1);
}
