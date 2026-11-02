//! ALKU's GPU side (spec §4.6, §4.10): one full-screen pass into the target's
//! resolved `view`, single-sample.
//!
//! Classic is the CPU reference's rules ([`crate::reference`]) in `u32`/`i32`
//! WGSL: the seven level masks are an `R8Uint` 320 × 400 array texture, the
//! panorama and its palette come from [`landscape::LandscapeGpu`], and o, k,
//! a and j are whole numbers from ⌊t⌋.
//!
//! Smooth (Task 6 adds its text) samples the landscape's canvas with
//! smooth's continuous pan and fade.

use bytemuck::{Pod, Zeroable};
use landscape::LandscapeGpu;
use landscape::gpu::LANDSCAPE_GROUP;
use srr_core::Style;
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};

use crate::Data;
use crate::text::{HEIGHT, WIDTH};
use crate::timeline::AlkuState;

/// Maps the original screen, u ∈ [0, 320) and v ∈ [−30, 210) (lines 0–399),
/// onto a whole 320 × 400 target: one target pixel per original pixel.
pub const ORIGINAL_GRID: [f32; 4] = [2.0 / 320.0, -2.0 / 240.0, -1.0, 0.75];
/// The same screen onto a 320 × 200 target: one target pixel per row of
/// U2A's page, which holds band row 0 in its row 25.
pub const HOLD_GRID: [f32; 4] = ORIGINAL_GRID;

/// The phase codes in [`Params::state`].
const BLACK: i32 = 0;
const CARD: i32 = 1;
const LANDSCAPE: i32 = 2;

/// The uniform block (see `alku.wgsl`'s `U`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
struct Params {
    /// Reference units to NDC: sx, sy, ox, oy.
    xform: [f32; 4],
    /// Width, height, the canvas's level of detail, 1 = smooth.
    misc: [f32; 4],
    /// Phase, mask layer (−1 none), the card's multiplier a (a6, or 64 − a6
    /// fading out), unused.
    state: [i32; 4],
    /// Classic's o, k (0–128), j (0–64), unused.
    land: [i32; 4],
    /// Smooth's o, picture fade, text fade, card fade.
    smooth: [f32; 4],
}

impl Params {
    fn new(state: &AlkuState, xform: [f32; 4], size: (u32, u32), style: Style) -> Params {
        let (w, h) = size;
        // Canvas texels are 1 × 1.2 units; one output pixel is this many units.
        let units_per_px = 2.0 / (xform[0].abs() * w.max(1) as f32);
        let mut p = Params {
            xform,
            misc: [
                w as f32,
                h as f32,
                units_per_px.log2().max(0.0),
                f32::from(u8::from(style == Style::Smooth)),
            ],
            state: [BLACK, -1, 0, 0],
            ..Default::default()
        };
        match *state {
            AlkuState::Black => {}
            AlkuState::Card {
                card,
                a6,
                f,
                fading_out,
            } => {
                let a = if fading_out { 64 - a6 } else { a6 } as i32;
                p.state = [CARD, card as i32, a, 0];
                p.smooth[3] = f;
            }
            AlkuState::Landscape { o, k, fade, text } => {
                let (layer, j, f_t) =
                    text.map_or((-1, 0, 0.0), |(n, j, f_t)| (3 + n as i32, j as i32, f_t));
                p.state = [LANDSCAPE, layer, 0, 0];
                p.land = [o.floor() as i32, k as i32, j, 0];
                p.smooth = [o, fade, f_t, 0.0];
            }
        }
        p
    }
}

/// The pass: its pipeline, uniforms, masks and the landscape.
pub struct AlkuPass {
    pipeline: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    bind: wgpu::BindGroup,
    landscape: LandscapeGpu,
}

impl AlkuPass {
    /// Builds the pipeline and uploads the masks and the landscape.
    pub fn new(gpu: &Gpu, data: &Data) -> AlkuPass {
        let device = &gpu.device;
        let landscape = LandscapeGpu::new(gpu, &data.panorama, &data.canvas);
        let source = srgb::with_wgsl(&format!(
            "{}\n{}",
            landscape::WGSL,
            include_str!("alku.wgsl")
        ));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("alku"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("alku params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let layers = data.masks.len() as u32;
        let size = wgpu::Extent3d {
            width: WIDTH as u32,
            height: HEIGHT as u32,
            depth_or_array_layers: layers,
        };
        let masks = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("alku masks"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Uint,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let bytes: Vec<u8> = data.masks.iter().flatten().copied().collect();
        assert_eq!(bytes.len(), WIDTH * HEIGHT * layers as usize, "mask sizes");
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &masks,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WIDTH as u32),
                rows_per_image: Some(HEIGHT as u32),
            },
            size,
        );
        let masks_view = masks.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("alku"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Uint,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("alku"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&masks_view),
                },
            ],
        });
        assert_eq!(LANDSCAPE_GROUP, 1, "alku's group 0, the landscape's 1");
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("alku"),
            bind_group_layouts: &[Some(&layout), Some(landscape.layout())],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("alku"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(COLOR_FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        AlkuPass {
            pipeline,
            params,
            bind,
            landscape,
        }
    }

    /// Draws `state` over the whole of `target.view` (single-sample), with
    /// `xform` from reference units to NDC ([`landscape::band_transform`],
    /// [`ORIGINAL_GRID`] or [`HOLD_GRID`]). A target with no pixels records
    /// nothing.
    ///
    /// The uniforms are written with the queue, so draw at most once per
    /// submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &AlkuState,
        xform: [f32; 4],
        style: Style,
    ) {
        let size = (target.width(), target.height());
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let p = Params::new(state, xform, size, style);
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("alku"),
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_bind_group(LANDSCAPE_GROUP, self.landscape.bind_group(), &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::timeline;

    /// On the original grid every pixel centre lands inside its own line and
    /// column, with the margins the shader's floors need (review focus 4): l
    /// is the target row + ½, Y the band row + ¼ or ¾, u the column + ½.
    #[test]
    fn the_original_grid_lands_on_whole_lines() {
        let [sx, sy, ox, oy] = ORIGINAL_GRID;
        let (w, h) = (WIDTH as f32, HEIGHT as f32);
        for r in 0..HEIGHT {
            let ndc_y = 1.0 - (r as f32 + 0.5) / h * 2.0;
            let v = (ndc_y - oy) / sy;
            let l = v / 0.6 + 50.0;
            assert!((l - (r as f32 + 0.5)).abs() < 0.01, "line {r}: {l}");
            let y = v / 1.2;
            let want = (r as f32 - 50.0) / 2.0 + 0.25;
            assert!((y - want).abs() < 0.01, "line {r}: Y {y}");
        }
        for c in 0..WIDTH {
            let ndc_x = (c as f32 + 0.5) / w * 2.0 - 1.0;
            let u = (ndc_x - ox) / sx;
            assert!((u - (c as f32 + 0.5)).abs() < 0.01, "column {c}: {u}");
        }
        // The hold page: row r is band row r − 25, Y = r − 24.5.
        for r in 0..200 {
            let ndc_y = 1.0 - (r as f32 + 0.5) / 200.0 * 2.0;
            let y = (ndc_y - HOLD_GRID[3]) / HOLD_GRID[1] / 1.2;
            assert!((y - (r as f32 - 24.5)).abs() < 0.01, "page row {r}: {y}");
        }
    }

    #[test]
    fn the_params_carry_classics_whole_values() {
        let card = Params::new(
            &timeline::at(1500.0, Style::Classic),
            ORIGINAL_GRID,
            (320, 400),
            Style::Classic,
        );
        assert_eq!(card.state, [CARD, 0, 64, 0]);
        let held = Params::new(
            &timeline::at(1300.0, Style::Classic),
            ORIGINAL_GRID,
            (320, 400),
            Style::Classic,
        );
        assert_eq!(held.state, [CARD, 0, 63, 0]);
        let land = Params::new(
            &timeline::at(3426.0, Style::Classic),
            ORIGINAL_GRID,
            (320, 400),
            Style::Classic,
        );
        assert_eq!(land.state, [LANDSCAPE, 3, 0, 0]);
        assert_eq!(land.land, [(3426 - 2669) / 9, 128, 28, 0]);
        assert_eq!(land.misc, [320.0, 400.0, 0.0, 0.0]);
        let black = Params::new(&AlkuState::Black, ORIGINAL_GRID, (320, 400), Style::Smooth);
        assert_eq!((black.state[0], black.misc[3]), (BLACK, 1.0));
    }
}
