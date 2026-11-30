//! MNTSCRL's GPU side (spec §4.8): classic's picture and full-screen pass,
//! and smooth's picture, surface and composite passes, all drawn single-sample
//! into the target's resolved `view` (the composite) or into their own
//! textures.
//!
//! Static resources, built once in [`MntscrlPass::new`]:
//!
//! - `HILLBACK`'s indices, `R8Uint` 320×200;
//! - classic's list map, `R32Uint` 320×200 ([`crate::data::Data::pixel_map`]);
//! - classic's biased strip, `R8Uint` 641×31 ([`crate::classic::biased`],
//!   column 640 included);
//! - smooth's strip, `R16Float` 640×31 of raw values 0..7 with a CPU mip
//!   chain, and smooth's sky level b̃, `R16Float` 320×200 with a CPU mip
//!   chain;
//! - the mesh's vertex and index buffers;
//! - the picture, `Rgba16Float` 320×200 with a full mip chain, rewritten each
//!   frame (level 0 from the index texture and the tick's palette,
//!   the levels below by 2×2 boxes; classic draws it too, in its palette,
//!   for the outside of the frame, ruling MS-M3);
//! - smooth's replacement art when bundled (review round 4): the leaves
//!   (`Rgba16Float`, premultiplied, alpha the leaf coverage) and the sky, each
//!   a whole multiple of 320×200 with CPU mips ([`PictureTexture::from_art`]); the
//!   shader fades each as its palette group ([`smooth::group_fade`]), so the
//!   picture is never re-decoded;
//! - a linear mirror-repeat sampler, and the uniform block.
//!
//! Smooth's surface target, `Rgba32Float` (u, v, strip mip level, covered),
//! and its `Depth32Float` depth are made at the output's size and remade
//! only when that size changes.
//!
//! Not adapted from the port: the port draws the original's blitter. The
//! reference-to-output transform is TECHNO's (`effects/techno/src/pass.rs`).

use srr_core::{Framing, Style};
use srr_gpu::{COLOR_FORMAT, Gpu, Target, srgb};
use srr_picture::{Input, MaskRule, Palette, PictureDecoder, PictureTexture, art};

use crate::classic;
use crate::data::{HEIGHT, STRIP_ROWS, STRIP_WIDTH, WIDTH};
use crate::smooth::{self, LEAF_INDEX};
use crate::surface::{MESH_U_MAX, MESH_U_MIN, Vertex};
use crate::timeline::{MntscrlState, Timeline};

/// The reference frame, 320 × 240 units (a 320×200 row is 1.2 units).
const REF_W: f64 = 320.0;
const REF_H: f64 = 240.0;

/// The surface target's format: (u, v, strip mip level, covered).
pub const SURFACE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba32Float;
/// The picture's format: (B linear, L).
const PICTURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The uniform block (see `mntscrl.wgsl`'s `U`).
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    view: [f32; 4],
    misc: [f32; 4],
    size: [f32; 4],
    fade: [f32; 4],
    palette: [[f32; 4]; 256],
}

impl Params {
    /// `art`: smooth draws the replacement art's layers (review round 4).
    fn new(state: &MntscrlState, frame: &Framing, style: Style, art: bool) -> Params {
        let classic = style == Style::Classic;
        let offset = smooth::strip_coord(0.0, state.tick);
        let fade = if !classic && art {
            let [leaves, sky, sub] = smooth::group_fade(state.tick);
            [leaves, sky, sub, 1.0]
        } else {
            [0.0; 4]
        };
        let anchor = if classic {
            0.0
        } else {
            portrait_anchor(frame) as f32
        };
        Params {
            view: view_transform(frame, style),
            misc: [
                state.tick as f32,
                if classic { 1.0 } else { 0.0 },
                if state.text_on { 1.0 } else { 0.0 },
                offset as f32,
            ],
            size: [frame.width as f32, frame.height as f32, anchor, 0.0],
            fade,
            palette: state.palette.map(|c| [c[0], c[1], c[2], 0.0]),
        }
    }
}

/// The height-to-width ratio from which smooth's portrait layout is whole:
/// 3:4, so a tablet held upright and every phone get all of it, and only
/// shapes near square are a mix.
const PORTRAIT_FULL: f64 = 4.0 / 3.0;

/// Smooth's portrait anchor a ∈ [0, 1] (review round 4, ruling MS-P1): 0 up
/// to 1:1, 1 from 3:4 on, a smoothstep of the height-to-width ratio
/// between. It moves the 4:3 frame from the centre (0) to the bottom of the
/// screen (1), and above the frame it blends the mirrored extension (0)
/// into the continued night sky (1), so every shape between 1:1 and 9:16
/// is a continuous mix and nothing up to 1:1 changes.
pub fn portrait_anchor(frame: &Framing) -> f64 {
    if frame.width == 0 {
        return 0.0;
    }
    let ratio = f64::from(frame.height) / f64::from(frame.width);
    let t = ((ratio - 1.0) / (PORTRAIT_FULL - 1.0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// `[kx, ky, cx, cy]`: an output pixel position (pixels, y down) to
/// reference units `(x, 1.2·row)`, `ref = p · k + c`, through
/// `fit_inside(320, 240)` centred on (160, row 100) (as TECHNO).
pub fn view_transform_centred(frame: &Framing) -> [f32; 4] {
    view_with_anchor(frame, 0.0)
}

/// The view `style` draws `frame` with: classic's is always centred
/// ([`view_transform_centred`]); smooth's moves the frame down by the
/// [`portrait_anchor`] share of the extra height, so at 9:16 the frame's
/// bottom edge is the screen's (ruling MS-P1).
pub fn view_transform(frame: &Framing, style: Style) -> [f32; 4] {
    match style {
        Style::Classic => view_transform_centred(frame),
        Style::Smooth => view_with_anchor(frame, portrait_anchor(frame)),
    }
}

fn view_with_anchor(frame: &Framing, anchor: f64) -> [f32; 4] {
    let (ew, eh) = frame.fit_inside(REF_W, REF_H);
    [
        (ew / f64::from(frame.width)) as f32,
        (eh / f64::from(frame.height)) as f32,
        (REF_W / 2.0 - ew / 2.0) as f32,
        (REF_H / 2.0 - eh / 2.0 - anchor * (eh - REF_H) / 2.0) as f32,
    ]
}

/// The surface pass's depth at mesh column u: `(u + 30)/267`, the mesh's
/// u ∈ [−30, 237] to [0, 1]. Compared `Less` from a clear of 1, so where the
/// surface overlaps itself the smaller u wins.
pub fn depth(u: f64) -> f64 {
    (u - MESH_U_MIN) / (MESH_U_MAX - MESH_U_MIN)
}

/// A level-0 grid of `w`×`h` values and its 2×2 box mips down to 1×1, each
/// level `max(1, dim >> level)` (as the GPU's), clamping at odd edges.
pub fn mip_chain(level0: Vec<f32>, w: usize, h: usize) -> Vec<(usize, usize, Vec<f32>)> {
    assert_eq!(level0.len(), w * h);
    let mut chain = vec![(w, h, level0)];
    while let Some(&(pw, ph, ref prev)) = chain.last() {
        if pw == 1 && ph == 1 {
            break;
        }
        let (nw, nh) = ((pw / 2).max(1), (ph / 2).max(1));
        let mut next = Vec::with_capacity(nw * nh);
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = 0.0;
                for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                    let sx = (2 * x + dx).min(pw - 1);
                    let sy = (2 * y + dy).min(ph - 1);
                    sum += prev[sy * pw + sx];
                }
                next.push(sum / 4.0);
            }
        }
        chain.push((nw, nh, next));
    }
    chain
}

fn extent(w: u32, h: u32) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    }
}

/// A static `w`×`h` texture of `format` with `levels` mips, each level's
/// bytes in `data` (row-major, `bpp` bytes a texel).
fn upload(
    gpu: &Gpu,
    label: &str,
    format: wgpu::TextureFormat,
    (w, h): (u32, u32),
    bpp: u32,
    levels: &[Vec<u8>],
) -> wgpu::TextureView {
    let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: extent(w, h),
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (level, bytes) in levels.iter().enumerate() {
        let (lw, lh) = ((w >> level).max(1), (h >> level).max(1));
        assert_eq!(
            bytes.len(),
            (lw * lh * bpp) as usize,
            "{label} level {level}"
        );
        gpu.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(lw * bpp),
                rows_per_image: Some(lh),
            },
            extent(lw, lh),
        );
    }
    texture.create_view(&Default::default())
}

/// A static `R16Float` texture with its CPU mip chain.
fn upload_f16_mips(
    gpu: &Gpu,
    label: &str,
    level0: Vec<f32>,
    w: usize,
    h: usize,
) -> wgpu::TextureView {
    let chain = mip_chain(level0, w, h);
    let levels: Vec<Vec<u8>> = chain
        .iter()
        .map(|(_, _, v)| {
            v.iter()
                .flat_map(|&x| srr_gpu::f16::f32_to_f16(x).to_le_bytes())
                .collect()
        })
        .collect();
    upload(
        gpu,
        label,
        wgpu::TextureFormat::R16Float,
        (w as u32, h as u32),
        2,
        &levels,
    )
}

/// The surface target and its depth at one output size, and the
/// composite's bind group reading it.
struct SurfaceTarget {
    size: (u32, u32),
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    depth: wgpu::TextureView,
    bind: wgpu::BindGroup,
}

/// The passes: pipelines, static textures, the picture, the mesh and the
/// lazily made surface target.
pub struct MntscrlPass {
    params: wgpu::Buffer,
    statics: wgpu::BindGroup,
    classic: wgpu::RenderPipeline,
    picture: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    surface: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    /// The picture's per-level views, and per level from 1 the bind group
    /// of the level above (the downsample's source).
    picture_levels: Vec<wgpu::TextureView>,
    down_binds: Vec<wgpu::BindGroup>,
    /// Smooth's picture: HILLBACK's 320×200 decoded through the tick's
    /// picture palette at its own size, with mips (ruling MS-F1).
    enhancer: PictureDecoder,
    enhanced: PictureTexture,
    /// Smooth's picture indices ([`smooth::picture_index`]).
    index_view: wgpu::TextureView,
    /// The picture palette the enhancer last ran with.
    last_palette: Option<[[f32; 3]; 256]>,
    /// Smooth's replacement art (review round 4): the leaves and the sky
    /// layers. When present smooth draws them, faded in the shader, and the
    /// enhancer never runs.
    art: Option<(PictureTexture, PictureTexture)>,
    runs: u32,
    composite_layout: wgpu::BindGroupLayout,
    /// Classic's group 2: the picture alone, for the outside (ruling MS-M3).
    classic_bind: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    target: Option<SurfaceTarget>,
}

impl std::fmt::Debug for MntscrlPass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MntscrlPass")
            .field("index_count", &self.index_count)
            .field("surface", &self.target.as_ref().map(|t| t.size))
            .finish_non_exhaustive()
    }
}

impl MntscrlPass {
    /// Builds the pipelines and uploads the static textures and the mesh.
    /// Smooth draws the bundled `hillback-leaves` and `hillback-sky` art when
    /// `assets/art/` holds them (review round 4).
    ///
    /// # Panics
    ///
    /// When only one of the two is bundled, or either is unusable.
    pub fn new(gpu: &Gpu, timeline: &Timeline) -> MntscrlPass {
        let art = match (art::lookup("hillback-leaves"), art::lookup("hillback-sky")) {
            (Some(leaves), Some(sky)) => Some((leaves, sky)),
            (None, None) => None,
            _ => panic!(
                "assets/art/ must hold both hillback-leaves.png and hillback-sky.png, or neither"
            ),
        };
        MntscrlPass::with_art(gpu, timeline, art)
    }

    /// [`MntscrlPass::new`] with smooth's picture from the art PNGs
    /// `(leaves, sky)` (the leaves RGBA, alpha the leaf coverage; the sky RGB;
    /// each a whole multiple 2..=8 of 320×200), or decoded from HILLBACK's
    /// indices when `None`. Classic never reads them.
    ///
    /// # Panics
    ///
    /// When either PNG is unusable.
    pub fn with_art(gpu: &Gpu, timeline: &Timeline, art: Option<(&[u8], &[u8])>) -> MntscrlPass {
        let device = &gpu.device;
        let data = &timeline.data;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mntscrl"),
            source: wgpu::ShaderSource::Wgsl(
                srgb::with_wgsl(&srr_picture::with_wgsl(include_str!("mntscrl.wgsl"))).into(),
            ),
        });
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mntscrl params"),
            size: std::mem::size_of::<Params>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let pic = (WIDTH as u32, HEIGHT as u32);

        // Static textures.
        let index = upload(
            gpu,
            "mntscrl index",
            wgpu::TextureFormat::R8Uint,
            pic,
            1,
            std::slice::from_ref(&data.bg),
        );
        // Smooth's own indices, the fringe moved up (ruling MS-F1).
        let smooth_index = upload(
            gpu,
            "mntscrl smooth index",
            wgpu::TextureFormat::R8Uint,
            pic,
            1,
            &[smooth::picture_index(data)],
        );
        let pixel_map = upload(
            gpu,
            "mntscrl pixel map",
            wgpu::TextureFormat::R32Uint,
            pic,
            4,
            &[bytemuck::cast_slice(&data.pixel_map).to_vec()],
        );
        let cw = STRIP_WIDTH + 1;
        let biased: Vec<u8> = (0..STRIP_ROWS)
            .flat_map(|r| (0..cw).map(move |c| (r, c)))
            .map(|(r, c)| classic::biased(&data.strip, r, c))
            .collect();
        let classic_strip = upload(
            gpu,
            "mntscrl classic strip",
            wgpu::TextureFormat::R8Uint,
            (cw as u32, STRIP_ROWS as u32),
            1,
            &[biased],
        );
        let smooth_strip = upload_f16_mips(
            gpu,
            "mntscrl smooth strip",
            data.strip.iter().map(|&v| f32::from(v)).collect(),
            STRIP_WIDTH,
            STRIP_ROWS,
        );
        let sky = upload_f16_mips(
            gpu,
            "mntscrl sky level",
            timeline.sky_level.clone(),
            WIDTH,
            HEIGHT,
        );
        let mirror = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mntscrl mirror"),
            address_mode_u: wgpu::AddressMode::MirrorRepeat,
            address_mode_v: wgpu::AddressMode::MirrorRepeat,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        // The picture, with its full mip chain.
        let levels = (WIDTH.max(HEIGHT) as f64).log2().floor() as u32 + 1;
        let picture_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("mntscrl picture"),
            size: extent(pic.0, pic.1),
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: PICTURE_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let picture_levels: Vec<wgpu::TextureView> = (0..levels)
            .map(|l| {
                picture_texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("mntscrl picture level"),
                    base_mip_level: l,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        let picture_view = picture_texture.create_view(&Default::default());

        // Layouts.
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
            ty,
            count: None,
        };
        let tex = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let uint = wgpu::TextureSampleType::Uint;
        let filterable = wgpu::TextureSampleType::Float { filterable: true };
        let unfilterable = wgpu::TextureSampleType::Float { filterable: false };
        let statics_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mntscrl statics"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(1, tex(uint)),
                entry(2, tex(uint)),
                entry(3, tex(uint)),
                entry(4, tex(filterable)),
                entry(5, tex(filterable)),
                entry(
                    6,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let down_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mntscrl down"),
            entries: &[entry(0, tex(unfilterable))],
        });
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mntscrl composite"),
            entries: &[
                entry(0, tex(filterable)),
                entry(1, tex(unfilterable)),
                entry(2, tex(filterable)),
                entry(3, tex(filterable)),
            ],
        });
        // The art's two bindings are in the shader's `picture_at`, which classic
        // reaches too (never reading them, `fade.w` 0); they hold the picture.
        let classic_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mntscrl classic picture"),
            entries: &[
                entry(0, tex(filterable)),
                entry(2, tex(filterable)),
                entry(3, tex(filterable)),
            ],
        });
        let view = wgpu::BindingResource::TextureView;
        let classic_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mntscrl classic picture"),
            layout: &classic_layout,
            entries: &[0, 2, 3].map(|binding| wgpu::BindGroupEntry {
                binding,
                resource: view(&picture_view),
            }),
        });
        let statics = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mntscrl statics"),
            layout: &statics_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: view(&index),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: view(&pixel_map),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: view(&classic_strip),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: view(&smooth_strip),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: view(&sky),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::Sampler(&mirror),
                },
            ],
        });
        let down_binds = picture_levels[..picture_levels.len() - 1]
            .iter()
            .map(|v| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("mntscrl down"),
                    layout: &down_layout,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: view(v),
                    }],
                })
            })
            .collect();

        // Pipelines.
        let layout = |label, groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: groups,
                immediate_size: 0,
            })
        };
        let statics_only = layout("mntscrl statics", &[Some(&statics_layout)]);
        let down_pl = layout("mntscrl down", &[Some(&statics_layout), Some(&down_layout)]);
        let composite_pl = layout(
            "mntscrl composite",
            &[Some(&statics_layout), None, Some(&composite_layout)],
        );
        let classic_pl = layout(
            "mntscrl classic",
            &[Some(&statics_layout), None, Some(&classic_layout)],
        );
        let vertex_layout = Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2],
        });
        let pipeline = |label: &str,
                        pl: &wgpu::PipelineLayout,
                        vs: &str,
                        fs: &str,
                        format: wgpu::TextureFormat,
                        mesh: bool| {
            let buffers = if mesh {
                std::slice::from_ref(&vertex_layout)
            } else {
                &[]
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers,
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                primitive: wgpu::PrimitiveState {
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: mesh.then_some(wgpu::DepthStencilState {
                    format: DEPTH_FORMAT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let classic = pipeline(
            "mntscrl classic",
            &classic_pl,
            "vs_full",
            "fs_classic",
            COLOR_FORMAT,
            false,
        );
        let picture = pipeline(
            "mntscrl picture",
            &statics_only,
            "vs_full",
            "fs_picture",
            PICTURE_FORMAT,
            false,
        );
        let down = pipeline(
            "mntscrl down",
            &down_pl,
            "vs_full",
            "fs_down",
            PICTURE_FORMAT,
            false,
        );
        let surface = pipeline(
            "mntscrl surface",
            &statics_only,
            "vs_surface",
            "fs_surface",
            SURFACE_FORMAT,
            true,
        );
        let composite = pipeline(
            "mntscrl composite",
            &composite_pl,
            "vs_full",
            "fs_composite",
            COLOR_FORMAT,
            false,
        );

        // The mesh.
        let vertices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mntscrl mesh vertices"),
            size: std::mem::size_of_val(timeline.vertices.as_slice()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&vertices, 0, bytemuck::cast_slice(&timeline.vertices));
        let indices = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mntscrl mesh indices"),
            size: std::mem::size_of_val(timeline.indices.as_slice()) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        gpu.queue
            .write_buffer(&indices, 0, bytemuck::cast_slice(&timeline.indices));

        // Smooth's picture: the art's layers, or decoded once in the tick-0
        // palette (and again whenever the picture palette changes).
        let art = art.map(|(leaves, sky)| {
            let load = |png: &[u8], name: &str, alpha: bool| {
                PictureTexture::from_art(gpu, png, pic, alpha, art::allowed_scales(name))
                    .unwrap_or_else(|e| {
                        panic!("assets/art/{name}.png (bundled replacement art) is unusable: {e:#}")
                    })
            };
            (
                load(leaves, "hillback-leaves", true),
                load(sky, "hillback-sky", false),
            )
        });
        let enhancer = PictureDecoder::new(gpu);
        let enhanced = PictureTexture::new(gpu, pic);
        let mut pass = MntscrlPass {
            params,
            statics,
            classic,
            picture,
            down,
            surface,
            composite,
            picture_levels,
            down_binds,
            enhancer,
            enhanced,
            index_view: smooth_index,
            last_palette: None,
            art,
            runs: 0,
            composite_layout,
            classic_bind,
            vertices,
            indices,
            index_count: timeline.indices.len() as u32,
            target: None,
        };
        if pass.art.is_none() {
            let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("mntscrl decode"),
            });
            pass.decode(gpu, &mut enc, &smooth::picture_palette(data, 0.0));
            gpu.queue.submit([enc.finish()]);
        }
        pass
    }

    /// Makes the surface target `size`, if it is not already.
    fn ensure_target(&mut self, gpu: &Gpu, size: (u32, u32)) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let make = |label, format, usage| {
            gpu.device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent(size.0, size.1),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let attach = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let texture = make(
            "mntscrl surface",
            SURFACE_FORMAT,
            attach | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        let view = texture.create_view(&Default::default());
        let depth =
            make("mntscrl surface depth", DEPTH_FORMAT, attach).create_view(&Default::default());
        let (leaves, sky) = match &self.art {
            Some((leaves, sky)) => (leaves.view(), sky.view()),
            None => (self.enhanced.view(), self.enhanced.view()),
        };
        let bind = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("mntscrl composite"),
            layout: &self.composite_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(self.enhanced.view()),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(leaves),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(sky),
                },
            ],
        });
        self.target = Some(SurfaceTarget {
            size,
            texture,
            view,
            depth,
            bind,
        });
    }

    /// Records one full-screen draw of `pipeline` into `view`.
    fn full_screen(
        &self,
        enc: &mut wgpu::CommandEncoder,
        label: &str,
        view: &wgpu::TextureView,
        pipeline: &wgpu::RenderPipeline,
        groups: &[(u32, &wgpu::BindGroup)],
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some(label),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.statics, &[]);
        for &(index, group) in groups {
            pass.set_bind_group(index, group, &[]);
        }
        pass.draw(0..3, 0..1);
    }

    /// Records the picture and its mips, in the uniforms' palette. The
    /// uniforms must already be written.
    fn record_picture(&self, enc: &mut wgpu::CommandEncoder) {
        self.full_screen(
            enc,
            "mntscrl picture",
            &self.picture_levels[0],
            &self.picture,
            &[],
        );
        for (level, src) in self.down_binds.iter().enumerate() {
            self.full_screen(
                enc,
                "mntscrl picture mip",
                &self.picture_levels[level + 1],
                &self.down,
                &[(1, src)],
            );
        }
    }

    /// Decodes smooth's picture indices through the picture palette `palette`
    /// (6-bit, [`smooth::picture_palette`]) into smooth's picture and rebuilds
    /// its mips.
    fn decode(&mut self, gpu: &Gpu, enc: &mut wgpu::CommandEncoder, palette: &[[f32; 3]; 256]) {
        self.enhancer.run(
            gpu,
            enc,
            &Input {
                index: &self.index_view,
                size: (WIDTH as u32, HEIGHT as u32),
                mask: MaskRule::IndexAtLeast(LEAF_INDEX),
                cutout: false,
            },
            &Palette::from_6bit_f32(palette),
            &self.enhanced,
        );
        self.last_palette = Some(*palette);
        self.runs += 1;
    }

    /// Whether smooth draws replacement art (review round 4).
    pub fn has_art(&self) -> bool {
        self.art.is_some()
    }

    /// How many times the picture has been decoded (never with art).
    pub fn runs(&self) -> u32 {
        self.runs
    }

    /// Records the surface into the target of `size`. The uniforms must already be written.
    fn record_smooth_inputs(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        size: (u32, u32),
    ) {
        self.ensure_target(gpu, size);
        let target = self.target.as_ref().expect("just made");
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("mntscrl surface"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&self.surface);
        pass.set_bind_group(0, &self.statics, &[]);
        pass.set_vertex_buffer(0, self.vertices.slice(..));
        pass.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        pass.draw_indexed(0..self.index_count, 0, 0..1);
    }

    /// Draws `state` over the whole of `target.view` (single-sample): classic
    /// as the picture with its mips (for the outside, ruling MS-M3) and one
    /// full-screen pass; smooth as the picture with its mips, the surface and the
    /// composite. A 0×0 frame draws nothing.
    ///
    /// The uniforms are written with `queue.write_buffer`, so draw at most
    /// once per submitted encoder.
    pub fn draw(
        &mut self,
        gpu: &Gpu,
        enc: &mut wgpu::CommandEncoder,
        target: &Target,
        state: &MntscrlState,
        frame: &Framing,
        style: Style,
    ) {
        if frame.width == 0 || frame.height == 0 {
            return;
        }
        let p = Params::new(state, frame, style, self.art.is_some());
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        match style {
            Style::Classic => {
                self.record_picture(enc);
                self.full_screen(
                    enc,
                    "mntscrl classic",
                    &target.view,
                    &self.classic,
                    &[(2, &self.classic_bind)],
                );
            }
            Style::Smooth => {
                if self.art.is_none() && self.last_palette.as_ref() != Some(&state.picture_palette)
                {
                    self.decode(gpu, enc, &state.picture_palette);
                }
                self.record_smooth_inputs(gpu, enc, (frame.width, frame.height));
                let bind = &self.target.as_ref().expect("made").bind;
                self.full_screen(
                    enc,
                    "mntscrl composite",
                    &target.view,
                    &self.composite,
                    &[(2, bind)],
                );
            }
        }
    }

    /// Smooth's surface target for `state` at `frame`'s size, read back:
    /// (u, v, strip mip level, covered) per output pixel, row-major. For
    /// tests; submits its own encoder and waits.
    pub fn surface_texels(
        &mut self,
        gpu: &Gpu,
        state: &MntscrlState,
        frame: &Framing,
    ) -> Vec<[f32; 4]> {
        let (w, h) = (frame.width, frame.height);
        let p = Params::new(state, frame, Style::Smooth, self.art.is_some());
        gpu.queue
            .write_buffer(&self.params, 0, bytemuck::bytes_of(&p));
        let mut enc = gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("mntscrl surface readback"),
            });
        self.record_smooth_inputs(gpu, &mut enc, (w, h));
        let target = self.target.as_ref().expect("made");
        let row = (w * 16).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mntscrl surface readback"),
            size: u64::from(row * h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            target.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            extent(w, h),
        );
        let submission = gpu.queue.submit([enc.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| {
            r.expect("map surface readback");
        });
        gpu.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: None,
            })
            .expect("device poll failed");
        let bytes = buffer.get_mapped_range(..).expect("mapped range");
        let mut out = Vec::with_capacity((w * h) as usize);
        for r in 0..h as usize {
            let line = &bytes[r * row as usize..][..w as usize * 16];
            let (texels, _) = line.as_chunks::<16>();
            out.extend(texels.iter().map(|t| {
                let (channels, _) = t.as_chunks::<4>();
                std::array::from_fn(|c| f32::from_le_bytes(channels[c]))
            }));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32) -> Framing {
        Framing { width, height }
    }

    fn apply(k: [f32; 4], px: f32, py: f32) -> (f32, f32) {
        (px * k[0] + k[2], py * k[1] + k[3])
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-4
    }

    #[test]
    fn the_view_is_the_4_3_frame_centred() {
        let k = view_transform_centred(&frame(1600, 1200));
        assert_eq!(apply(k, 0.0, 0.0), (0.0, 0.0));
        let (x, y) = apply(k, 1600.0, 1200.0);
        assert!(near(x, 320.0) && near(y, 240.0));
        // 16:9 gains 53.3 units at each side, 9:16 rows −137 to 337.
        let (l, _) = apply(view_transform_centred(&frame(320, 180)), 0.0, 0.0);
        assert!(near(l, 160.0 - 240.0 * 16.0 / 9.0 / 2.0), "{l}");
        let tall = view_transform_centred(&frame(180, 320));
        let (_, top) = apply(tall, 0.0, 0.0);
        let (_, bottom) = apply(tall, 180.0, 320.0);
        assert!((top / 1.2 + 137.0).abs() < 0.3, "{}", top / 1.2);
        assert!((bottom / 1.2 - 337.0).abs() < 0.3, "{}", bottom / 1.2);
    }

    /// Portrait layout (review round 4, ruling MS-P1): the anchor is 0 up to
    /// 1:1 (4:3, 16:9 and 1:1 unchanged), 1 from 3:4 on, and rises
    /// continuously and monotonically between.
    #[test]
    fn the_portrait_anchor_ramps_from_square_to_3_4() {
        for (w, h) in [(3840, 2160), (1600, 1200), (320, 180), (1000, 1000)] {
            assert_eq!(portrait_anchor(&frame(w, h)), 0.0, "{w}x{h}");
        }
        for (w, h) in [(2160, 3840), (180, 320), (1000, 4000), (1199, 1600)] {
            assert_eq!(portrait_anchor(&frame(w, h)), 1.0, "{w}x{h}");
        }
        let mut last = 0.0;
        for h in 1001..1333 {
            let a = portrait_anchor(&frame(1000, h));
            assert!(a >= last && a - last < 0.006 && a < 1.0, "{h}: {a}");
            last = a;
        }
    }

    /// Smooth's portrait frame stands on the bottom of the screen (ruling
    /// MS-P1); classic and every frame up to 1:1 keep the centred view.
    #[test]
    fn smooth_portrait_stands_on_the_bottom() {
        let tall = frame(2160, 3840);
        let k = view_transform(&tall, Style::Smooth);
        let (x0, top) = apply(k, 0.0, 0.0);
        let (x1, bottom) = apply(k, 2160.0, 3840.0);
        assert!(near(x0, 0.0) && near(x1, 320.0), "{x0} {x1}");
        assert!(near(bottom, 240.0), "{bottom}");
        assert!((top - (240.0 - 320.0 * 16.0 / 9.0)).abs() < 1e-3, "{top}");
        assert_eq!(
            view_transform(&tall, Style::Classic),
            view_transform_centred(&tall)
        );
        for (w, h) in [(3840, 2160), (1600, 1200), (1000, 1000), (320, 180)] {
            let f = frame(w, h);
            assert_eq!(
                view_transform(&f, Style::Smooth),
                view_transform_centred(&f)
            );
            assert_eq!(
                view_transform(&f, Style::Classic),
                view_transform_centred(&f)
            );
        }
    }

    /// The shader's night sky (ruling MS-P1) carries palette entry 1 and the
    /// sky level 1 up from the picture's top row: every sky pixel of rows
    /// 0..=9 is index 1 (the top-right tree's leaves aside; row 10 has the
    /// first index 2).
    #[test]
    fn the_top_rows_sky_is_entry_1() {
        let data = crate::data::Data::new().expect("data");
        for y in 0..10 {
            for x in 0..WIDTH {
                let i = data.bg[y * WIDTH + x];
                assert!(i == 1 || i >= LEAF_INDEX, "({x}, {y}): {i}");
            }
        }
    }

    /// The depth rule (spec §5): the mesh's u range maps onto [0, 1] in
    /// order, so under `Less` the smaller u is drawn.
    #[test]
    fn the_smaller_u_is_nearer() {
        assert_eq!(depth(MESH_U_MIN), 0.0);
        assert_eq!(depth(MESH_U_MAX), 1.0);
        let mut last = -1.0;
        for i in 0..=534 {
            let d = depth(MESH_U_MIN + f64::from(i) * 0.5);
            assert!(d > last && (0.0..=1.0).contains(&d));
            last = d;
        }
    }

    #[test]
    fn the_mip_chains_reach_one_texel() {
        let chain = mip_chain(vec![1.0; STRIP_WIDTH * STRIP_ROWS], STRIP_WIDTH, STRIP_ROWS);
        let dims: Vec<_> = chain.iter().map(|&(w, h, _)| (w, h)).collect();
        assert_eq!(
            dims,
            [
                (640, 31),
                (320, 15),
                (160, 7),
                (80, 3),
                (40, 1),
                (20, 1),
                (10, 1),
                (5, 1),
                (2, 1),
                (1, 1)
            ]
        );
        assert!(chain.iter().all(|(_, _, v)| v.iter().all(|&x| x == 1.0)));
        assert_eq!(mip_chain(vec![0.0; WIDTH * HEIGHT], WIDTH, HEIGHT).len(), 9);
    }
}
