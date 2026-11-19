//! PAM's GPU side (spec §4.4, §4.5, §4.8): one full-screen pass into the
//! target's resolved `view`, single-sample, in either style.
//!
//! [`PamPass::new`] uploads, once: two [`LandscapeGpu`]s, HOI's (the hold,
//! exactly U2A's) and the PAM grade's ([`grade_panorama`], smooth's base from
//! the gate); the 40 drawn frames as an `Rg8Uint` 320 × 200 × 40 array
//! ([`frame_texels`]: r the index, classic's; g the mask F_k ≠ B, smooth's);
//! and the background page B through `srr-picture` (spec §4.7 as amended,
//! ruling A3). Smooth's delta D_k is frame k minus B, masked, both decoded
//! at their own size and drawn filtered (`picture_sample`, review round 3)
//! at every tick: two [`Slot`]s hold the two
//! frames a draw blends, each decoded when a draw first wants it. Per draw it writes the
//! uniforms ([`Params`]) and the classic copy with the queue, and binds
//! exactly one landscape at [`LANDSCAPE_GROUP`]: HOI's before the gate, the
//! grade's from it (the two layouts are the same, so one pipeline layout
//! serves both).
//!
//! Classic reads whole ticks (⌊t⌋): the frame [`classic_frame`] and the copy
//! [`classic_copy`]. Smooth reads the continuous tick: φ, the pinned
//! in-between scales ([`SCALES`]) and the wash a_s/63 ([`smooth_wash`]).

use bytemuck::{Pod, Zeroable};
use landscape::gpu::LANDSCAPE_GROUP;
use landscape::{LandscapeGpu, Panorama};
use srr_core::Style;
use srr_gpu::{COLOR_FORMAT, Gpu, Target};
use srr_picture::{Enhanced, Enhancer, Input, MaskRule, Palette};

use crate::anim::{self, HEIGHT, WIDTH};
use crate::grade::{LUT, background, grade_panorama};
use crate::timeline::{FRAMES, GATE, classic_frame, phi};
use crate::warp::SCALES;
use crate::wash::{WHITE, classic_copy, copy, smooth_wash};

/// The phase codes in [`Params::state`].
const HOLD: i32 = 0;
const EXPLOSION: i32 = 1;

/// The uniform block (`pam.wgsl`'s `U`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Params {
    /// Reference units to NDC: sx, sy, ox, oy.
    pub xform: [f32; 4],
    /// Width, height, the canvas's level of detail, unused.
    pub misc: [f32; 4],
    /// Phase (0 the hold, 1 from the gate), classic's frame layer (−1 the
    /// cleared page), smooth's layers k and k + 1.
    pub state: [i32; 4],
    /// Smooth: the weight α of layer k + 1, the wash w = a_s/63, unused ×2.
    pub weights: [f32; 4],
    /// Smooth: layer k is sampled at c + (p − c)/(x, y), layer k + 1 at
    /// c + (p − c)/(z, w).
    pub scales: [f32; 4],
    /// Smooth: the [`Slot`]s holding layers k (x) and k + 1 (y), unused ×2;
    /// [`PamPass::draw`] fills them.
    pub slots: [i32; 4],
    /// The frames' and the background page's level of detail, in their own
    /// levels ([`landscape::lod_for`] at scale 1: they are decoded at their own
    /// size).
    pub lod: f32,
    pub pad: [f32; 3],
}

impl Params {
    /// The uniforms at tick `t` in `style` through `xform` on a `size` target,
    /// and the copy classic shows (copy 63 for smooth, which reads none).
    pub fn at(t: f64, style: Style, xform: [f32; 4], size: (u32, u32)) -> (Params, u8) {
        let mut p = Params {
            xform,
            misc: [
                size.0 as f32,
                size.1 as f32,
                landscape::canvas_lod(xform, size.0),
                0.0,
            ],
            lod: landscape::lod_for(xform, size.0, 1),
            ..Default::default()
        };
        let t = t.max(0.0);
        match style {
            Style::Classic => {
                let tick = t.floor() as i64;
                let layer = classic_frame(tick).map_or(-1, |k| k as i32);
                let phase = if tick < GATE { HOLD } else { EXPLOSION };
                p.state = [phase, layer, 0, 0];
                (p, classic_copy(tick))
            }
            Style::Smooth => {
                let phase = if t < GATE as f64 { HOLD } else { EXPLOSION };
                let f = phi(t);
                let last = FRAMES - 1;
                let k = (f.floor() as usize).min(last);
                let alpha = (f - k as f64).min(1.0) as f32;
                let pow = |s: (f32, f32), e: f32| [s.0.powf(e), s.1.powf(e)];
                let (weight, next, a, b) = if k < last {
                    (
                        alpha,
                        k + 1,
                        pow(SCALES[k], alpha),
                        pow(SCALES[k], alpha - 1.0),
                    )
                } else {
                    // Ruling PM7: frame 39 keeps growing at S_38's rate.
                    (0.0, last, pow(SCALES[last - 1], alpha), [1.0, 1.0])
                };
                p.state = [phase, -1, k as i32, next as i32];
                p.weights = [weight, (smooth_wash(t) / f64::from(WHITE)) as f32, 0.0, 0.0];
                p.scales = [a[0], a[1], b[0], b[1]];
                (p, WHITE)
            }
        }
    }
}

/// One decoded frame: `srr-picture`'s output and the frame it holds.
pub struct Slot {
    enhanced: Enhanced,
    frame: Option<usize>,
}

/// The pass: its pipelines, uniforms, frames, the decoded background and
/// frame slots, and both landscapes.
pub struct PamPass {
    classic: wgpu::RenderPipeline,
    smooth: wgpu::RenderPipeline,
    params: wgpu::Buffer,
    copy: wgpu::Buffer,
    bind: wgpu::BindGroup,
    hoi: LandscapeGpu,
    grade: LandscapeGpu,
    enhancer: Enhancer,
    /// The 40 frames, `Rg8Uint` ([`frame_texels`]).
    frames_index: wgpu::Texture,
    /// B decoded, unmasked; kept alive for the bind group.
    #[allow(dead_code)]
    background: Enhanced,
    slots: [Slot; 2],
    runs: u32,
}

/// The 40 frames as `Rg8Uint` texels, row-major, frame after frame: r is
/// F_k's index, g is 1 where F_k differs from the background page B (the
/// enhancer's [`MaskRule::Green`]), else 0.
pub fn frame_texels() -> Vec<u8> {
    let frames = anim::drawn();
    let b = background_page();
    frames
        .iter()
        .flat_map(|f| {
            f.iter()
                .zip(b.iter())
                .flat_map(|(&p, &q)| [p, u8::from(p != q)])
                .collect::<Vec<u8>>()
        })
        .collect()
}

/// [`background`] on the heap: the page arrays stay out of the callers'
/// frames (a debug build's 2 MB test-thread stack).
fn background_page() -> Vec<u8> {
    background().to_vec()
}

/// The landscape clock smooth's stars twinkle on at PAM's tick `t`
/// (`landscape::stars::PAM_CLOCK` + t, t within the part): the hold goes on
/// from U2A's last frame.
pub fn landscape_clock(t: f64) -> f64 {
    landscape::stars::PAM_CLOCK + t.clamp(0.0, crate::DURATION_TICKS)
}

/// Smooth's background page: B with the stars the landscape draws on its own
/// (`landscape::stars`) set to the sky beside them, as the canvas has them, so
/// the delta does not carry them. The frames' masks stay against B itself.
pub fn starless_page(hoi: &landscape::Canvas) -> Vec<u8> {
    use landscape::canvas::EXTEND;
    use landscape::panorama::{PAGE_BAND_TOP, PAGE_WIDTH, WIDTH as PANORAMA_WIDTH};
    let mut page = background_page();
    for star in &hoi.smooth.stars {
        for &(x, y) in &star.texels {
            let (x, y) = (usize::from(x), usize::from(y));
            if y < EXTEND || x < PAGE_WIDTH {
                continue;
            }
            let row = y - EXTEND;
            let i = (row + PAGE_BAND_TOP) * PAGE_WIDTH + x - PAGE_WIDTH;
            page[i] = LUT[usize::from(hoi.smooth.band()[row * PANORAMA_WIDTH + x])];
        }
    }
    page
}

/// Which slot each wanted frame `want` = [k, k + 1] is in, and the slots to
/// run (slot, frame) first: a frame no slot holds goes into the slot that does
/// not hold the other wanted frame (slot 0 for k, 1 for k + 1 when neither
/// holds it). Deterministic in `held` and `want`.
pub fn assign(held: [Option<usize>; 2], want: [usize; 2]) -> ([usize; 2], Vec<(usize, usize)>) {
    let mut held = held;
    let mut slots = [0; 2];
    let mut runs = Vec::new();
    for (j, &frame) in want.iter().enumerate() {
        slots[j] = match held.iter().position(|&h| h == Some(frame)) {
            Some(s) => s,
            None => {
                let other = Some(want[1 - j]);
                let s = if held[j] != other { j } else { 1 - j };
                held[s] = Some(frame);
                runs.push((s, frame));
                s
            }
        };
    }
    (slots, runs)
}

/// A 320 × 200 texture of `layers` layers, `texel` bytes a texel, from
/// `bytes`.
fn upload(
    gpu: &Gpu,
    label: &str,
    format: wgpu::TextureFormat,
    texel: u32,
    layers: u32,
    bytes: &[u8],
) -> wgpu::Texture {
    let size = wgpu::Extent3d {
        width: WIDTH as u32,
        height: HEIGHT as u32,
        depth_or_array_layers: layers,
    };
    assert_eq!(
        bytes.len(),
        (texel * size.width * size.height * size.depth_or_array_layers) as usize,
        "{label}'s size"
    );
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(texel * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    texture
}

/// `PAL.PAL` for the enhancer.
fn palette() -> Palette {
    Palette::from_6bit(&anim::palette())
}

/// The picture's size in the enhancer's terms.
const PICTURE: (u32, u32) = (WIDTH as u32, HEIGHT as u32);

impl PamPass {
    /// Decodes the landscape and the animation, builds both canvases, uploads
    /// them and the frames, and runs the background page through the
    /// enhancer. The CPU data is dropped afterwards.
    pub fn new(gpu: &Gpu) -> anyhow::Result<PamPass> {
        let device = &gpu.device;
        let hoi_panorama = Panorama::decode()?;
        let grade_panorama = grade_panorama(&hoi_panorama)?;
        let hoi_canvas = landscape::canvas::build(&hoi_panorama);
        let hoi = LandscapeGpu::new(gpu, &hoi_panorama, &hoi_canvas);
        // The grade's stars are HOI's: the same positions, sizes and twinkles.
        let grade = LandscapeGpu::new(
            gpu,
            &grade_panorama,
            &landscape::canvas::build_graded(&grade_panorama, &hoi_panorama),
        );

        let frames_index = upload(
            gpu,
            "pam frames",
            wgpu::TextureFormat::Rg8Uint,
            2,
            FRAMES as u32,
            &frame_texels(),
        );
        let frames = frames_index.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            ..Default::default()
        });

        let enhancer = Enhancer::new(gpu);
        let page = upload(
            gpu,
            "pam background",
            wgpu::TextureFormat::R8Uint,
            1,
            1,
            &starless_page(&hoi_canvas),
        );
        let background = Enhanced::new(gpu, PICTURE);
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("pam decode"),
        });
        enhancer.run(
            gpu,
            &mut enc,
            &Input {
                index: &page.create_view(&Default::default()),
                size: PICTURE,
                mask: MaskRule::None,
                cutout: false,
            },
            &palette(),
            &background,
        );
        gpu.queue.submit([enc.finish()]);
        let slots = [0, 1].map(|_| Slot {
            enhanced: Enhanced::new(gpu, PICTURE),
            frame: None,
        });

        let uniform = |label, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = uniform("pam params", std::mem::size_of::<Params>());
        let copy = uniform("pam copy", 256 * 16);

        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let buffer = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let array = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2Array,
            multisampled: false,
        };
        let picture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("pam"),
            entries: &[
                entry(0, buffer),
                entry(1, buffer),
                entry(2, array(wgpu::TextureSampleType::Uint)),
                entry(4, picture),
                entry(5, picture),
                entry(6, picture),
            ],
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("pam"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: copy.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&frames),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(slots[0].enhanced.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(slots[1].enhanced.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(background.view()),
                },
            ],
        });

        let source = landscape::shader(include_str!("pam.wgsl"));
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("pam"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        assert_eq!(LANDSCAPE_GROUP, 1, "pam's group 0, the landscape's 1");
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("pam"),
            bind_group_layouts: &[Some(&layout), Some(hoi.layout())],
            immediate_size: 0,
        });
        let pipeline = |fs: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(fs),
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
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        Ok(PamPass {
            classic: pipeline("fs_classic"),
            smooth: pipeline("fs_smooth"),
            params,
            copy,
            bind,
            hoi,
            grade,
            enhancer,
            frames_index,
            background,
            slots,
            runs: 1,
        })
    }

    /// The enhancer's runs so far, the background page's at construction
    /// included.
    pub fn runs(&self) -> u32 {
        self.runs
    }

    /// Runs the frames `want` = [k, k + 1] that no slot holds through the
    /// enhancer into `enc` ([`assign`]); returns the slots holding them.
    fn hold(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, want: [usize; 2]) -> [usize; 2] {
        let (slots, runs) = assign(self.slots.each_ref().map(|s| s.frame), want);
        for (s, frame) in runs {
            let layer = self.frames_index.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2),
                base_array_layer: frame as u32,
                array_layer_count: Some(1),
                ..Default::default()
            });
            self.enhancer.run(
                gpu,
                enc,
                &Input {
                    index: &layer,
                    size: PICTURE,
                    mask: MaskRule::Green,
                    cutout: false,
                },
                &palette(),
                &self.slots[s].enhanced,
            );
            self.slots[s].frame = Some(frame);
            self.runs += 1;
        }
        slots
    }

    /// Draws tick `t` in `style` over the whole of `target.view`
    /// (single-sample), through `xform` from reference units to NDC
    /// ([`landscape::band_transform`]). A target with no pixels records
    /// nothing.
    ///
    /// The uniforms (and a run's enhancer buffers) are written with the
    /// queue, so draw at most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        t: f64,
        style: Style,
        xform: [f32; 4],
    ) {
        let size = (target.width(), target.height());
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let (mut p, a) = Params::at(t, style, xform, size);
        if style == Style::Smooth && p.state[0] != HOLD {
            let want = [p.state[2], p.state[3]].map(|k| k as usize);
            let [z, w] = self.hold(gpu, enc, want);
            p.slots = [z as i32, w as i32, 0, 0];
        }
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        let entries: Vec<[u32; 4]> = copy(a)
            .iter()
            .map(|c| [u32::from(c[0]), u32::from(c[1]), u32::from(c[2]), 0])
            .collect();
        gpu.queue
            .write_buffer(&self.copy, 0, bytemuck::cast_slice(&entries));
        let landscape = if p.state[0] == HOLD {
            &self.hoi
        } else {
            &self.grade
        };
        landscape.set_clock(gpu, landscape_clock(t));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("pam"),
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
        pass.set_pipeline(match style {
            Style::Classic => &self.classic,
            Style::Smooth => &self.smooth,
        });
        pass.set_bind_group(0, &self.bind, &[]);
        pass.set_bind_group(LANDSCAPE_GROUP, landscape.bind_group(), &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::PIXELS;
    use crate::grade::{background, is_spark};

    /// The frames' `Rg8Uint` texels: r is F_k, g is 1 exactly where F_k
    /// differs from the background page B (`srr-picture`'s mask, so the
    /// frame minus B is D_k's picture); frame 0's mask
    /// is the spark's 20 pixels.
    #[test]
    fn frame_masks_are_the_difference_from_the_background() {
        let texels = frame_texels();
        let b = background();
        assert_eq!(texels.len(), 2 * PIXELS * FRAMES);
        for (k, f) in anim::drawn().iter().enumerate() {
            for i in 0..PIXELS {
                let t = &texels[2 * (k * PIXELS + i)..][..2];
                assert_eq!(t[0], f[i], "frame {k} pixel {i}");
                assert_eq!(t[1], u8::from(f[i] != b[i]), "frame {k} pixel {i}");
            }
        }
        let mut spark = 0;
        for i in 0..PIXELS {
            let masked = texels[2 * i + 1] == 1;
            assert_eq!(masked, is_spark(i % WIDTH, i / WIDTH), "pixel {i}");
            spark += usize::from(masked);
        }
        assert_eq!(spark, 20);
    }

    /// A wanted frame no slot holds goes into the slot not holding the other
    /// wanted frame; a held one stays put; k = k + 1 needs one slot.
    #[test]
    fn frames_go_to_the_free_slot() {
        assert_eq!(
            assign([None, None], [15, 16]),
            ([0, 1], vec![(0, 15), (1, 16)])
        );
        assert_eq!(assign([Some(15), Some(16)], [15, 16]), ([0, 1], vec![]));
        assert_eq!(
            assign([Some(15), Some(16)], [16, 17]),
            ([1, 0], vec![(0, 17)])
        );
        assert_eq!(
            assign([Some(17), Some(16)], [17, 18]),
            ([0, 1], vec![(1, 18)])
        );
        assert_eq!(assign([Some(3), Some(4)], [4, 3]), ([1, 0], vec![]));
        assert_eq!(assign([None, None], [39, 39]), ([0, 0], vec![(0, 39)]));
        assert_eq!(assign([Some(39), Some(2)], [39, 39]), ([0, 0], vec![]));
    }
}
