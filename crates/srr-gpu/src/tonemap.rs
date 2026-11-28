//! Float target to display format: clamp, linear to sRGB, optional noise dither.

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

/// Whether the tonemap adds noise before the destination quantises.
///
/// An 8-bit destination shows a slow gradient as bands (the grey plasma spans codes 0..125 over
/// a whole 4K screen). `On` adds triangular noise of ±1 destination step in sRGB-encoded space,
/// the same on r, g and b, from two interleaved-gradient-noise samples: the mean over any small
/// area is then the true value and the bands are gone. Within 0.75 of a step of black or white
/// the noise shrinks (to a quarter step at the end itself), so pure black stays code 0 and pure
/// white the top code in every pixel; the mean there is off by up to about a tenth of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dither {
    /// No noise: the plain pipeline, bit for bit what goldens and exports have always got.
    #[default]
    Off,
    /// Noise whose pattern is moved by `phase % 64`: pass the frame number for a pattern that
    /// changes every frame (the eye averages it), or 0 for one that stays put.
    On { phase: u32 },
}

/// The noise pattern repeats after this many phases.
pub const DITHER_PHASES: u32 = 64;

/// How far (in pixels, on both axes) one phase moves the noise pattern.
const PHASE_STEP: f32 = 5.588_238;

impl Dither {
    /// The offset added to the pixel position in the shader.
    fn offset(self) -> f32 {
        match self {
            Dither::Off => 0.0,
            Dither::On { phase } => PHASE_STEP * (phase % DITHER_PHASES) as f32,
        }
    }
}

/// One quantisation step of a destination of `format`, in 0–1: 1/1023 for the 10-bit format,
/// 1/255 for everything else (the 8-bit formats the player and the exporter use).
pub fn output_step(format: wgpu::TextureFormat) -> f32 {
    match format {
        wgpu::TextureFormat::Rgb10a2Unorm => 1.0 / 1023.0,
        _ => 1.0 / 255.0,
    }
}

/// Draws a [`Target`] onto a same-sized 8-bit (or any colour) destination.
pub struct Tonemap {
    layout: wgpu::BindGroupLayout,
    dither_layout: wgpu::BindGroupLayout,
    plain: wgpu::RenderPipeline,
    dithered: wgpu::RenderPipeline,
    /// What [`Tonemap::run_at`] rebuilds the two pipelines from for another origin.
    module: wgpu::ShaderModule,
    plain_layout: wgpu::PipelineLayout,
    dithered_layout: wgpu::PipelineLayout,
    out_format: wgpu::TextureFormat,
    /// The pipelines [`Tonemap::run_at`] last built, for this origin (never `(0, 0)`, which
    /// `plain` and `dithered` serve).
    placed: Option<((u32, u32), wgpu::RenderPipeline, wgpu::RenderPipeline)>,
    /// The dither's size, in 0–1.
    step: f32,
    /// The dither's amplitude at exact black and white, in units of `step`.
    end: f32,
}

/// The noise amplitude at exact black and white, in steps of the destination. It is a quarter
/// and not just under a half because an sRGB destination re-encodes in hardware, which may be
/// off by more than half a step's worth of rounding (Direct3D allows 0.6): 0.25 stays at the end
/// code even then.
const END_AMPLITUDE: f32 = 0.25;

/// [`END_AMPLITUDE`] in units of the noise step `step`, for a destination whose own step is
/// `dst_step`: the same quarter where the two are equal, less where the noise is coarser than
/// the destination (a quarter of an 8-bit step would be a whole 10-bit one).
fn end_amplitude(dst_step: f32, step: f32) -> f32 {
    (END_AMPLITUDE * (dst_step / step)).min(END_AMPLITUDE)
}

impl Tonemap {
    /// A tonemap whose dither is one step of `out_format` ([`output_step`]).
    pub fn new(gpu: &Gpu, out_format: wgpu::TextureFormat) -> Tonemap {
        Tonemap::with_dither_step(gpu, out_format, output_step(out_format))
    }

    /// A tonemap whose dither is `step` (in 0–1), for a destination that something later
    /// reduces further: a 10-bit swapchain on a desktop or a link that shows 8 bits wants
    /// `1.0 / 255.0`, since noise of one 10-bit step does not survive that rounding and the
    /// bands come back. Pure black and white stay exact in `out_format` whatever the step.
    pub fn with_dither_step(gpu: &Gpu, out_format: wgpu::TextureFormat, step: f32) -> Tonemap {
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
        // The noise parameters are a group of their own, bound by the dithered pipeline only:
        // the plain pipeline's layout and shader path know nothing of them.
        let dither_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tonemap dither"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(PARAMS_SIZE),
                },
                count: None,
            }],
        });
        let plain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tonemap"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let dithered_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tonemap dithered"),
            bind_group_layouts: &[Some(&layout), Some(&dither_layout)],
            immediate_size: 0,
        });
        Tonemap {
            plain: pipeline(gpu, &module, &plain_layout, out_format, "fs", (0, 0)),
            dithered: pipeline(
                gpu,
                &module,
                &dithered_layout,
                out_format,
                "fs_dither",
                (0, 0),
            ),
            step,
            end: end_amplitude(output_step(out_format), step),
            layout,
            dither_layout,
            module,
            plain_layout,
            dithered_layout,
            out_format,
            placed: None,
        }
    }

    /// [`Tonemap::run`] into the `src`-sized rectangle of `dst` whose top-left pixel is
    /// `origin`: the live player's letterbox (`--fullscreen --aspect`). The whole of `dst` is
    /// cleared to black first, so everything outside the rectangle is exactly black, and the
    /// rectangle gets `src`'s pixels one to one (no scaling), dithered as `run` dithers them.
    /// `dst_size` is `dst`'s size; the rectangle must lie inside it.
    ///
    /// The pipelines for a new origin are built on the first call with it (a resize, a monitor
    /// change), and kept while the origin stays.
    #[allow(clippy::too_many_arguments)]
    pub fn run_at(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        src: &Target,
        dst: &wgpu::TextureView,
        dst_size: (u32, u32),
        origin: (u32, u32),
        dither: Dither,
    ) {
        let (w, h) = (src.width(), src.height());
        assert!(
            u64::from(origin.0) + u64::from(w) <= u64::from(dst_size.0)
                && u64::from(origin.1) + u64::from(h) <= u64::from(dst_size.1),
            "tonemap: a {w}x{h} picture at {origin:?} does not fit a {dst_size:?} destination"
        );
        if origin != (0, 0) && self.placed.as_ref().is_none_or(|(o, ..)| *o != origin) {
            self.placed = Some((
                origin,
                pipeline(
                    gpu,
                    &self.module,
                    &self.plain_layout,
                    self.out_format,
                    "fs",
                    origin,
                ),
                pipeline(
                    gpu,
                    &self.module,
                    &self.dithered_layout,
                    self.out_format,
                    "fs_dither",
                    origin,
                ),
            ));
        }
        let (plain, dithered) = match &self.placed {
            Some((o, plain, dithered)) if *o == origin => (plain, dithered),
            _ => (&self.plain, &self.dithered),
        };
        self.record(
            gpu,
            enc,
            src,
            dst,
            dither,
            (plain, dithered),
            Some((origin, (w, h))),
        );
    }

    /// Records the tonemap of `src` onto `dst`, which should have `src`'s size. With
    /// [`Dither::Off`] the output is the plain encode; see [`Dither`] for `On`.
    pub fn run(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        src: &Target,
        dst: &wgpu::TextureView,
        dither: Dither,
    ) {
        self.record(
            gpu,
            enc,
            src,
            dst,
            dither,
            (&self.plain, &self.dithered),
            None,
        );
    }

    /// The tonemap pass with these pipelines, drawn into `rect` (origin, size) when given, else
    /// over the whole destination.
    #[allow(clippy::too_many_arguments)]
    fn record(
        &self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        src: &Target,
        dst: &wgpu::TextureView,
        dither: Dither,
        (plain, dithered): (&wgpu::RenderPipeline, &wgpu::RenderPipeline),
        rect: Option<((u32, u32), (u32, u32))>,
    ) {
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tonemap"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&src.view),
            }],
        });
        let noise = (dither != Dither::Off).then(|| {
            let params = gpu.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("tonemap dither"),
                size: PARAMS_SIZE,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            // A buffer per call, so two calls before one submit each keep their own phase.
            gpu.queue.write_buffer(
                &params,
                0,
                &params_bytes(dither.offset(), self.step, self.end),
            );
            gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("tonemap dither"),
                layout: &self.dither_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                }],
            })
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
        if let Some(((x, y), (w, h))) = rect {
            pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0.0, 1.0);
            pass.set_scissor_rect(x, y, w, h);
        }
        pass.set_bind_group(0, &bind, &[]);
        match &noise {
            Some(noise) => {
                pass.set_pipeline(dithered);
                pass.set_bind_group(1, noise, &[]);
            }
            None => pass.set_pipeline(plain),
        }
        pass.draw(0..3, 0..1);
    }
}

/// One tonemap pipeline (`fs` or `fs_dither`) onto `out_format`, for a picture whose top-left
/// pixel sits at `origin` of the destination (the shader's `ORIGIN_X`/`ORIGIN_Y`; `(0, 0)` is
/// the shader's default, so that pipeline is the one there has always been).
fn pipeline(
    gpu: &Gpu,
    module: &wgpu::ShaderModule,
    pipeline_layout: &wgpu::PipelineLayout,
    out_format: wgpu::TextureFormat,
    fragment: &str,
    origin: (u32, u32),
) -> wgpu::RenderPipeline {
    let out_srgb = if out_format.is_srgb() { 1.0 } else { 0.0 };
    let mut constants = vec![("OUT_SRGB", out_srgb)];
    if origin != (0, 0) {
        constants.push(("ORIGIN_X", f64::from(origin.0)));
        constants.push(("ORIGIN_Y", f64::from(origin.1)));
    }
    let options = wgpu::PipelineCompilationOptions {
        constants: &constants,
        ..Default::default()
    };
    gpu.device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tonemap"),
            layout: Some(pipeline_layout),
            vertex: wgpu::VertexState {
                module,
                entry_point: Some("vs"),
                compilation_options: options.clone(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module,
                entry_point: Some(fragment),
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
}

/// The size of the shader's `DitherParams`: three `f32`.
const PARAMS_SIZE: u64 = 12;

/// `DitherParams { offset, lsb, end }` as the shader reads it.
fn params_bytes(offset: f32, lsb: f32, end: f32) -> [u8; PARAMS_SIZE as usize] {
    let mut bytes = [0; PARAMS_SIZE as usize];
    bytes[..4].copy_from_slice(&offset.to_le_bytes());
    bytes[4..8].copy_from_slice(&lsb.to_le_bytes());
    bytes[8..].copy_from_slice(&end.to_le_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phase_wraps_and_zero_is_the_static_pattern() {
        assert_eq!(Dither::default(), Dither::Off);
        assert_eq!(Dither::On { phase: 0 }.offset(), 0.0);
        assert_eq!(Dither::On { phase: 1 }.offset(), PHASE_STEP);
        assert_eq!(
            Dither::On { phase: 64 + 3 }.offset(),
            Dither::On { phase: 3 }.offset()
        );
        assert_eq!(
            Dither::On { phase: u32::MAX }.offset(),
            Dither::On { phase: 63 }.offset()
        );
    }

    #[test]
    fn the_output_step_follows_the_destination_depth() {
        use wgpu::TextureFormat as F;
        for f in [
            F::Bgra8Unorm,
            F::Rgba8Unorm,
            F::Bgra8UnormSrgb,
            F::Rgba8UnormSrgb,
        ] {
            assert_eq!(output_step(f), 1.0 / 255.0);
        }
        assert_eq!(output_step(F::Rgb10a2Unorm), 1.0 / 1023.0);
    }

    #[test]
    fn the_params_are_three_little_endian_floats() {
        let b = params_bytes(5.5, 1.0 / 255.0, 0.25);
        assert_eq!(b[..4], 5.5f32.to_le_bytes());
        assert_eq!(b[4..8], (1.0f32 / 255.0).to_le_bytes());
        assert_eq!(b[8..], 0.25f32.to_le_bytes());
    }

    #[test]
    fn the_end_amplitude_is_a_quarter_of_a_destination_step() {
        // Noise of the destination's own step: the quarter the shader always had, exactly.
        for s in [1.0 / 255.0, 1.0 / 1023.0] {
            assert_eq!(end_amplitude(s, s), 0.25);
        }
        // 8-bit noise in a 10-bit buffer: a quarter of a 10-bit step, in 8-bit steps.
        let e = end_amplitude(1.0 / 1023.0, 1.0 / 255.0);
        assert!((e - 0.25 * 255.0 / 1023.0).abs() < 1e-6, "{e}");
        // Noise finer than the destination cannot leave the end code; no more than a quarter.
        assert_eq!(end_amplitude(1.0 / 255.0, 1.0 / 1023.0), 0.25);
    }
}
