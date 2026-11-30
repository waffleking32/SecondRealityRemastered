//! LNS&ZOOM's GPU side (spec §4.8): one full-screen pass, drawn single-sample
//! into the target's resolved `view`, branching on a phase uniform.
//!
//! Its resources, all built in [`LnszoomPass::new`] except classic's grid:
//! the uniform block and the 256-entry palette (written per draw); smooth's
//! `Rgba16Float` picture and `rotpic` with full mip chains and their
//! samplers; classic's `R8Uint` index grid, recreated only when the grid's
//! size changes. With the face's replacement art (`assets/art/lens.png`) the
//! picture is the art and `rotpic` is built from it at the art's scale
//! ([`crate::textures::rotpic_from_art`]); classic never reads either.

use bytemuck::{Pod, Zeroable};
use srr_core::Framing;
use srr_gpu::{COLOR_FORMAT, Gpu, Target, f16::f32_to_f16, srgb};
use srr_picture::{
    Input, MaskRule, Palette, PictureDecoder, PictureTexture, art, mips, validate_art,
};

use crate::classic::Grid;
use crate::data::{HEIGHT, WIDTH, data};
use crate::lens::smooth_centre;
use crate::palette::{flash_add, lens_fade, whiten};
use crate::rotozoom::smooth_params;
use crate::textures::{ROT_SIDE, face_indices, rotpic_from_art, rotpic_linear};
use crate::tilt::tilt_at;
use crate::timeline::{LENS_START, ROT_START};

/// The reference frame, 320 × 240 square units (a row is 1.2 units).
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;
const ROW: f64 = 1.2;
/// The lens's frames, and the ticks its effect fades in over (ruling LZ4).
const LENS_FRAMES: f64 = 715.0;
const LENS_FADE_IN: f64 = 16.0;
/// `MAIN.C:211`: the rotozoomer's last frame; white from it.
const ROT_LAST: f64 = 1999.0;

/// The smooth phase codes.
pub const BLACK: f32 = 0.0;
pub const PICTURE: f32 = 1.0;
pub const ROT: f32 = 2.0;
pub const WHITE: f32 = 3.0;

/// Reference units to NDC, `ndc = u · scale + offset` (y up), and the size
/// of one output pixel in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewTransform {
    pub scale: [f32; 2],
    pub offset: [f32; 2],
    pub units_per_px: f32,
}

/// `fit_inside(320, 240)` centred on (160, 120), with no rotation in any
/// shape.
pub fn view_transform(frame: &Framing) -> ViewTransform {
    let (ew, eh) = frame.fit_inside(REF_W, REF_H);
    let (sx, sy) = (2.0 / ew, -2.0 / eh);
    ViewTransform {
        scale: [sx as f32, sy as f32],
        offset: [(-REF_W / 2.0 * sx) as f32, (-REF_H / 2.0 * sy) as f32],
        units_per_px: (ew / f64::from(frame.width.max(1))) as f32,
    }
}

/// Smooth's per-frame values (see `lnszoom.wgsl`'s `Smooth`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SmoothUniforms {
    /// [`BLACK`], [`PICTURE`], [`ROT`] or [`WHITE`].
    pub phase: f32,
    /// The wipe's frame n (continuous).
    pub wipe_n: f32,
    /// Unused (`a.z`), so `a` keeps its four lanes.
    pub _pad_a: f32,
    /// The lens fade φ (0–1).
    pub phi: f32,
    /// The ball's centre in reference units.
    pub centre: [f32; 2],
    /// The ball's fade-in, `clamp(f/16, 0, 1)`; 0 when it is not drawn.
    pub fade_in: f32,
    /// The picture's level of detail.
    pub lod_picture: f32,
    /// The rotozoomer's `(Xp, Yp, XA, YA)`.
    pub rot: [f32; 4],
    /// The flash's 6-bit add.
    pub flash: f32,
    /// The whitening's a (0–63).
    pub whiten: f32,
    /// `rotpic`'s level of detail.
    pub lod_rot: f32,
    /// The tilted floor's fog density (`c.w`); 0 when the plane is flat.
    pub fog: f32,
    /// The tilted floor's plane: tan and 1/cos of its angle, the hinge row and the viewer's
    /// distance, in units ([`crate::tilt::Tilt`]). All 0 draws the flat rotozoomer.
    pub tilt: [f32; 4],
}

/// Smooth's uniforms at continuous tick `s` (spec §4.2–§4.6): what the effect draws, the
/// rotozoomer's plane tilted as [`crate::tilt`] says (review round 5: the default). `face_scale`
/// is [`LnszoomPass::face_scale`]: 1, or the art's multiple, which `rotpic` built from the art
/// shares, so both levels of detail are in the textures' own levels.
pub fn smooth_uniforms(s: f64, frame: &Framing, face_scale: u32) -> SmoothUniforms {
    smooth_uniforms_with(s, frame, face_scale, true)
}

/// Smooth's uniforms at continuous tick `s`; with `tilt` false, the flat rotozoomer throughout
/// (round 4's default look, kept as the yardstick the tilt's tests measure against). Wherever
/// the plane is flat the two are equal.
pub fn smooth_uniforms_with(
    s: f64,
    frame: &Framing,
    face_scale: u32,
    tilt: bool,
) -> SmoothUniforms {
    let upp = f64::from(view_transform(frame).units_per_px);
    let mut u = SmoothUniforms {
        lod_picture: (f64::from(face_scale) * upp).log2().max(0.0) as f32,
        ..Default::default()
    };
    let (rot_from, black_from) = (ROT_START as f64, (ROT_START - 1) as f64);
    if s <= 0.0 || (black_from..rot_from).contains(&s) {
        u.phase = BLACK;
    } else if s < black_from {
        u.phase = PICTURE;
        u.wipe_n = s as f32;
        let f = s - LENS_START as f64;
        if (0.0..LENS_FRAMES).contains(&f) {
            let [x, y] = smooth_centre(f);
            u.phi = lens_fade(f) as f32;
            u.centre = [x as f32, (ROW * y) as f32];
            u.fade_in = (f / LENS_FADE_IN).clamp(0.0, 1.0) as f32;
        }
    } else {
        let k = s - rot_from;
        if k >= ROT_LAST {
            u.phase = WHITE;
        } else {
            u.phase = ROT;
            let p = smooth_params(k);
            u.rot = p.map(|v| v as f32);
            u.flash = flash_add(k) as f32;
            u.whiten = whiten(k) as f32;
            u.lod_rot = (p[2].hypot(p[3]) / 2048.0 * upp * f64::from(face_scale))
                .log2()
                .max(0.0) as f32;
            if let Some(t) = tilt.then(|| tilt_at(k, frame, upp)).flatten() {
                u.tilt = [t.tan, t.sec, t.hinge, t.depth].map(|v| v as f32);
                u.fog = t.fog as f32;
            }
        }
    }
    u
}

/// What to draw.
pub enum Draw<'a> {
    /// Classic's index cells over `grid` (row-major) and its 6-bit palette.
    Classic {
        grid: &'a Grid,
        cells: &'a [u8],
        palette: &'a [[u8; 3]; 256],
    },
    Smooth(SmoothUniforms),
}

/// The uniform block (see `lnszoom.wgsl`'s `U`).
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    /// scale.xy, offset.xy.
    view: [f32; 4],
    /// width, height, units a pixel, 1 = smooth.
    misc: [f32; 4],
    /// x0, y0, w, h of classic's grid.
    grid: [i32; 4],
    smooth: SmoothUniforms,
}

/// Classic's grid texture for one grid size, and the bind group using it.
struct GridTexture {
    size: (u32, u32),
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
}

/// The pass: its pipeline, buffers, textures and samplers.
pub struct LnszoomPass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    params: wgpu::Buffer,
    palette: wgpu::Buffer,
    face: PictureTexture,
    rotpic: wgpu::TextureView,
    clamp: wgpu::Sampler,
    repeat: wgpu::Sampler,
    grid: GridTexture,
    grid_builds: u32,
    palette_staging: Box<[[f32; 4]; 256]>,
}

impl LnszoomPass {
    /// Builds the pipeline, the buffers, smooth's two textures with their
    /// samplers and a 1×1 grid. Smooth's face is the bundled replacement art
    /// (`assets/art/lens.png`) when there is one.
    pub fn new(gpu: &Gpu) -> LnszoomPass {
        LnszoomPass::with_art(gpu, art::lookup("lens"))
    }

    /// The same with smooth's face from the replacement-art PNG `art` (and
    /// `rotpic` built from it), or decoded from the picture's indices when
    /// `None`.
    ///
    /// # Panics
    ///
    /// If `art` is not a valid `lens` replacement (`srr_picture::validate_art`).
    pub fn with_art(gpu: &Gpu, art: Option<&[u8]>) -> LnszoomPass {
        let device = &gpu.device;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("lnszoom"),
            source: wgpu::ShaderSource::Wgsl(
                srgb::with_wgsl(&srr_picture::with_wgsl(include_str!("lnszoom.wgsl"))).into(),
            ),
        });
        let uniform = |label, size: usize| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: size as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let params = uniform("lnszoom params", std::mem::size_of::<Params>());
        let palette = uniform("lnszoom palette", 256 * 16);
        let (face, rotpic) = match art {
            Some(png) => {
                let img = validate_art(
                    png,
                    (WIDTH as u32, HEIGHT as u32),
                    false,
                    art::allowed_scales("lens"),
                )
                .unwrap_or_else(|e| panic!("the face's replacement art is unusable: {e:#}"));
                let side = (ROT_SIDE * img.scale) as usize;
                let tile = rotpic_from_art(&img.texels, img.scale);
                (
                    PictureTexture::from_levels(gpu, &img.levels()),
                    upload_mips(gpu, "lnszoom rotpic", &tile, side, side),
                )
            }
            None => {
                let side = ROT_SIDE as usize;
                (
                    decode_face(gpu),
                    upload_mips(gpu, "lnszoom rotpic", &rotpic_linear(), side, side),
                )
            }
        };
        let sampler = |label, mode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: mode,
                address_mode_v: mode,
                address_mode_w: mode,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            })
        };
        let clamp = sampler("lnszoom picture", wgpu::AddressMode::ClampToEdge);
        let repeat = sampler("lnszoom rotpic", wgpu::AddressMode::Repeat);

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
        let texture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let filtering = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let float = wgpu::TextureSampleType::Float { filterable: true };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("lnszoom"),
            entries: &[
                entry(0, buffer),
                entry(1, buffer),
                entry(2, texture(wgpu::TextureSampleType::Uint)),
                entry(3, texture(float)),
                entry(4, filtering),
                entry(5, texture(float)),
                entry(6, filtering),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("lnszoom"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("lnszoom"),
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
        let mut pass = LnszoomPass {
            pipeline,
            layout,
            params,
            palette,
            face,
            rotpic,
            clamp,
            repeat,
            grid: GridTexture {
                size: (0, 0),
                texture: grid_texture(gpu, 1, 1),
                bind_group: dummy_group(device),
            },
            grid_builds: 0,
            palette_staging: Box::new([[0.0; 4]; 256]),
        };
        pass.ensure_grid(gpu, 1, 1);
        pass.grid_builds = 0;
        pass
    }

    /// The face texture's scale: 1 without art, else the art's; `rotpic`'s
    /// is the same.
    pub fn face_scale(&self) -> u32 {
        self.face.scale()
    }

    /// How many times classic's grid texture has been (re)built since
    /// `new`: once per change of the grid's size.
    pub fn grid_builds(&self) -> u32 {
        self.grid_builds
    }

    fn ensure_grid(&mut self, gpu: &Gpu, w: u32, h: u32) {
        if self.grid.size == (w, h) {
            return;
        }
        let texture = grid_texture(gpu, w, h);
        let view = texture.create_view(&Default::default());
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("lnszoom"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.palette.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(self.face.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.clamp),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&self.rotpic),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::Sampler(&self.repeat),
                },
            ],
        });
        self.grid = GridTexture {
            size: (w, h),
            texture,
            bind_group,
        };
        self.grid_builds += 1;
    }

    /// Draws `draw` over the whole of `target.view` (single-sample). A frame
    /// with no pixels records nothing.
    ///
    /// The uniforms, palette and grid are written with the queue, so draw at
    /// most once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        frame: &Framing,
        draw: Draw,
    ) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        let v = view_transform(frame);
        let mut p = Params {
            view: [v.scale[0], v.scale[1], v.offset[0], v.offset[1]],
            misc: [frame.width as f32, frame.height as f32, v.units_per_px, 0.0],
            grid: [0; 4],
            smooth: SmoothUniforms::default(),
        };
        match draw {
            Draw::Classic {
                grid,
                cells,
                palette,
            } => {
                assert_eq!(cells.len(), (grid.w * grid.h) as usize, "classic cells");
                p.grid = [grid.x0, grid.y0, grid.w as i32, grid.h as i32];
                let (w, h) = (grid.w.max(1), grid.h.max(1));
                self.ensure_grid(gpu, w, h);
                if !cells.is_empty() {
                    write_grid(gpu, &self.grid.texture, w, h, cells);
                }
                for (slot, c) in self.palette_staging.iter_mut().zip(palette) {
                    *slot = [f32::from(c[0]), f32::from(c[1]), f32::from(c[2]), 0.0];
                }
                gpu.queue.write_buffer(
                    &self.palette,
                    0,
                    bytemuck::cast_slice(&self.palette_staging[..]),
                );
            }
            Draw::Smooth(s) => {
                p.misc[3] = 1.0;
                p.smooth = s;
            }
        }
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("lnszoom"),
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
        pass.set_bind_group(0, &self.grid.bind_group, &[]);
        pass.draw(0..3, 0..1);
    }
}

/// A placeholder bind group of an empty layout, replaced in `new`.
fn dummy_group(device: &wgpu::Device) -> wgpu::BindGroup {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("lnszoom placeholder"),
        entries: &[],
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("lnszoom placeholder"),
        layout: &layout,
        entries: &[],
    })
}

fn extent(w: u32, h: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    }
}

fn grid_texture(gpu: &Gpu, w: u32, h: u32) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lnszoom grid"),
        size: extent(w, h),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

fn write_grid(gpu: &Gpu, texture: &wgpu::Texture, w: u32, h: u32, cells: &[u8]) {
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        cells,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(w),
            rows_per_image: Some(h),
        },
        extent(w, h),
    );
}

/// A `w`×`h` linear image as an `Rgba16Float` texture with its full mip
/// chain.
fn upload_mips(
    gpu: &Gpu,
    label: &str,
    image: &[[f32; 4]],
    w: usize,
    h: usize,
) -> wgpu::TextureView {
    let chain = mips::mip_chain(image, w as u32, h as u32);
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: extent(w as u32, h as u32),
        mip_level_count: chain.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let (mut lw, mut lh) = (w as u32, h as u32);
    for (level, texels) in chain.iter().enumerate() {
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &half_bytes(texels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(lw * 8),
                rows_per_image: Some(lh),
            },
            extent(lw, lh),
        );
        (lw, lh) = ((lw / 2).max(1), (lh / 2).max(1));
    }
    texture.create_view(&Default::default())
}

/// A level's texels as `Rgba16Float` bytes.
fn half_bytes(level: &[[f32; 4]]) -> Vec<u8> {
    level
        .iter()
        .flat_map(|t| t.iter().flat_map(|&v| f32_to_f16(v).to_le_bytes()))
        .collect()
}

/// The face without art, made once: the picture's indices decoded through
/// the palette at their own size, with mips.
fn decode_face(gpu: &Gpu) -> PictureTexture {
    let size = (WIDTH as u32, HEIGHT as u32);
    let index = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("lnszoom face indices"),
        size: extent(size.0, size.1),
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R8Uint,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    write_grid(gpu, &index, size.0, size.1, &face_indices());
    let view = index.create_view(&Default::default());
    let enhancer = PictureDecoder::new(gpu);
    let face = PictureTexture::new(gpu, size);
    let mut enc = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("lnszoom decode"),
        });
    enhancer.run(
        gpu,
        &mut enc,
        &Input {
            index: &view,
            size,
            mask: MaskRule::None,
            cutout: false,
        },
        &Palette::from_6bit(&data().palette),
        &face,
    );
    gpu.queue.submit([enc.finish()]);
    face
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    fn ndc(v: &ViewTransform, x: f32, y: f32) -> (f32, f32) {
        (x * v.scale[0] + v.offset[0], y * v.scale[1] + v.offset[1])
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn view_transform_centres() {
        let wide = view_transform(&frame(320, 180));
        let tall = view_transform(&frame(180, 320));
        for v in [&wide, &tall] {
            let (x, y) = ndc(v, 160.0, 120.0);
            assert!(near(x, 0.0) && near(y, 0.0), "{v:?}");
        }
        let (l, _) = ndc(&wide, 0.0, 120.0);
        let (r, _) = ndc(&wide, 320.0, 120.0);
        assert!(near(l, -0.75) && near(r, 0.75), "{l} {r}");
        let (_, top) = ndc(&tall, 160.0, 0.0);
        let (_, bottom) = ndc(&tall, 160.0, 240.0);
        let want = 240.0 / (320.0 * 16.0 / 9.0);
        assert!(near(top, want) && near(bottom, -want), "{top} {bottom}");
        assert!((want - 0.4219).abs() < 1e-4);
        assert!(near(wide.units_per_px, 240.0 / 180.0));
        assert!(near(tall.units_per_px, 320.0 / 180.0));
    }

    #[test]
    fn the_smooth_uniforms_follow_the_timeline() {
        let f = frame(320, 180);
        assert_eq!(smooth_uniforms(0.0, &f, 1).phase, BLACK);
        assert_eq!(smooth_uniforms(1195.0, &f, 1).phase, BLACK);
        assert_eq!(smooth_uniforms(1195.9, &f, 1).phase, BLACK);
        assert_eq!(smooth_uniforms(3195.0, &f, 1).phase, WHITE);
        assert_eq!(smooth_uniforms(4000.0, &f, 1).phase, WHITE);
        let wipe = smooth_uniforms(20.0, &f, 1);
        assert_eq!(
            (wipe.phase, wipe.wipe_n, wipe.fade_in),
            (PICTURE, 20.0, 0.0)
        );
        let lens = smooth_uniforms(530.0, &f, 1);
        assert!((lens.phi - 24.0 / 62.0).abs() < 1e-6 && lens.fade_in == 1.0);
        let [x, y] = smooth_centre(56.0);
        assert_eq!(lens.centre, [x as f32, (1.2 * y) as f32]);
        assert!((smooth_uniforms(482.0, &f, 1).fade_in - 0.5).abs() < 1e-6);
        assert_eq!(smooth_uniforms(1189.0, &f, 1).fade_in, 0.0);
        let rot = smooth_uniforms(1196.0, &f, 1);
        assert_eq!((rot.phase, rot.flash), (ROT, 70.0));
        let late = smooth_uniforms(3100.0, &f, 1);
        assert_eq!((late.whiten, late.flash), (16.5, 0.0));
        assert!(late.lod_rot > 0.0);
        assert!((wipe.lod_picture - (240.0f32 / 180.0).log2()).abs() < 1e-6);
        assert_eq!(
            smooth_uniforms(300.0, &frame(1600, 1200), 1).lod_picture,
            0.0
        );
    }
}
