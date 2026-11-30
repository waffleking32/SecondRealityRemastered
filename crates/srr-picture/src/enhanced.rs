//! [`Enhanced`]: the `Rgba16Float` mip-chained texture a picture lives in, with the uniform
//! buffers the decode uses. The name is historical (ruling SP9): it holds the decoded picture at
//! its own size, a canvas, or replacement art at a whole multiple of its picture.

use srr_gpu::f16::f32_to_f16;
use srr_gpu::{Gpu, srgb};

use crate::mips;

/// Which texels of an index picture are covered (mask 1, kept) rather than cut out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaskRule {
    /// Covered everywhere: nothing is masked.
    None,
    /// Covered where the index texture's g channel is non-zero.
    Green,
    /// Covered where the index texture's r channel is at least the value.
    IndexAtLeast(u8),
    /// Covered where the index texture's r channel is not the value.
    IndexIsNot(u8),
}

impl MaskRule {
    /// Whether a texel of index `index` and green channel `green` is covered: the decode
    /// shader's `mask_at`, on the CPU.
    pub fn covers(self, index: u8, green: u8) -> bool {
        match self {
            MaskRule::None => true,
            MaskRule::Green => green != 0,
            MaskRule::IndexAtLeast(n) => index >= n,
            MaskRule::IndexIsNot(n) => index != n,
        }
    }
}

/// A decoded replacement-art PNG: linear premultiplied texels, row-major.
pub struct ArtImage {
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// The whole multiple of the picture size.
    pub scale: u32,
    /// Linear RGB premultiplied by alpha, then alpha.
    pub texels: Vec<[f32; 4]>,
}

impl ArtImage {
    /// The source picture's size: the art's size over its multiple.
    pub fn picture(&self) -> (u32, u32) {
        (self.width / self.scale, self.height / self.scale)
    }

    /// Every mip level of the art as `Rgba16Float` bytes, ready for [`Enhanced::from_levels`]:
    /// the CPU half of [`Enhanced::from_art`], which a caller may run off the render thread.
    pub fn levels(&self) -> ArtLevels {
        let levels = mips::mip_chain(&self.texels, self.width, self.height)
            .iter()
            .map(|data| {
                data.iter()
                    .flat_map(|t| t.iter().flat_map(|&v| f32_to_f16(v).to_le_bytes()))
                    .collect()
            })
            .collect();
        ArtLevels {
            picture: self.picture(),
            scale: self.scale,
            levels,
        }
    }
}

/// Replacement art decoded and mipped on the CPU ([`ArtImage::levels`]), to upload with
/// [`Enhanced::from_levels`].
pub struct ArtLevels {
    /// The source picture's size.
    pub picture: (u32, u32),
    /// The art's multiple of it.
    pub scale: u32,
    /// Level 0 first, each `Rgba16Float` texels, row-major, tightly packed.
    pub levels: Vec<Vec<u8>>,
}

impl ArtLevels {
    /// The bytes the texture holds (every level), which is also its GPU memory.
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(Vec::len).sum()
    }
}

/// Decodes and checks a replacement-art PNG without a GPU: 8-bit RGB or RGBA (after expansion),
/// a non-empty `picture`, and a size that is a whole multiple of it with the multiple in
/// `allowed`. Alpha is read only when `alpha`, else 1.
pub fn validate_art(
    png: &[u8],
    picture: (u32, u32),
    alpha: bool,
    allowed: &[u32],
) -> anyhow::Result<ArtImage> {
    let mut dec = png::Decoder::new(std::io::Cursor::new(png));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::ALPHA);
    let mut reader = dec.read_info()?;
    let mut buf = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or_else(|| anyhow::anyhow!("png too large"))?
    ];
    let info = reader.next_frame(&mut buf)?;
    anyhow::ensure!(
        info.bit_depth == png::BitDepth::Eight,
        "art PNG must be 8-bit, is {:?}",
        info.bit_depth
    );
    anyhow::ensure!(
        info.color_type == png::ColorType::Rgba,
        "art PNG did not expand to RGBA ({:?}): it must be RGB or RGBA, not greyscale or indexed",
        info.color_type
    );
    let (w, h) = (info.width, info.height);
    anyhow::ensure!(
        picture.0 > 0 && picture.1 > 0,
        "the picture size {}x{} is empty",
        picture.0,
        picture.1
    );
    let k = w / picture.0;
    anyhow::ensure!(
        allowed.contains(&k) && w == picture.0 * k && h == picture.1 * k,
        "art PNG is {w}x{h}, not a multiple ({allowed:?}) of the {}x{} picture",
        picture.0,
        picture.1
    );
    let texels = buf[..info.buffer_size()]
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let a = if alpha { f32::from(p[3]) / 255.0 } else { 1.0 };
            let c = |v: u8| srgb::decode(f32::from(v) / 255.0) * a;
            [c(p[0]), c(p[1]), c(p[2]), a]
        })
        .collect();
    Ok(ArtImage {
        width: w,
        height: h,
        scale: k,
        texels,
    })
}

/// An index picture to decode.
pub struct Input<'a> {
    /// The index texture (`R8Uint` or similar).
    pub index: &'a wgpu::TextureView,
    /// Its size in texels.
    pub size: (u32, u32),
    /// The mask rule.
    pub mask: MaskRule,
    /// Whether the result keeps alpha (premultiplied) for cut-outs.
    pub cutout: bool,
}

/// A picture in linear light: `picture × scale` texels, `Rgba16Float`, premultiplied, full mip
/// chain. `scale` is 1 for a decoded picture and for a canvas, and the art's multiple for
/// replacement art.
pub struct Enhanced {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    level_views: Vec<wgpu::TextureView>,
    picture: (u32, u32),
    scale: u32,
    pub(crate) params: wgpu::Buffer,
    pub(crate) palette: wgpu::Buffer,
}

const COLOR_USAGE: wgpu::TextureUsages = wgpu::TextureUsages::RENDER_ATTACHMENT
    .union(wgpu::TextureUsages::TEXTURE_BINDING)
    .union(wgpu::TextureUsages::COPY_DST)
    .union(wgpu::TextureUsages::COPY_SRC);

fn texture_2d(
    gpu: &Gpu,
    label: &str,
    size: (u32, u32),
    mips: u32,
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: mips,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

fn uniform(gpu: &Gpu, label: &str, size: u64) -> wgpu::Buffer {
    gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Enhanced {
    fn build(gpu: &Gpu, picture: (u32, u32), scale: u32) -> Enhanced {
        let size = (picture.0 * scale, picture.1 * scale);
        let levels = mips::level_count(size.0, size.1);
        let texture = texture_2d(
            gpu,
            "srr-picture picture",
            size,
            levels,
            wgpu::TextureFormat::Rgba16Float,
            COLOR_USAGE,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let level_views = (0..levels)
            .map(|level| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("srr-picture picture level"),
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();
        Enhanced {
            texture,
            view,
            level_views,
            picture,
            scale,
            params: uniform(gpu, "srr-picture params", 32),
            palette: uniform(gpu, "srr-picture palette", 256 * 16),
        }
    }

    /// A picture of `picture` texels for [`crate::Enhancer::run`] to fill: the decoded picture, its
    /// original pixels in linear light (sharp-pixels spec §3.1).
    pub fn new(gpu: &Gpu, picture: (u32, u32)) -> Enhanced {
        Enhanced::build(gpu, picture, 1)
    }

    /// A scale-1 canvas of `size` the consumer composes into. Its mips are made by
    /// [`crate::Enhancer::mips`].
    pub fn target(gpu: &Gpu, size: (u32, u32)) -> Enhanced {
        Enhanced::build(gpu, size, 1)
    }

    /// Replacement art from a pre-made PNG (8-bit, `k × picture` for one `k` in `allowed`; a
    /// slot's are [`crate::art::allowed_scales`]). Colour is sRGB-decoded; alpha is read only
    /// when `alpha`, else 1. Premultiplied, mips on the CPU.
    pub fn from_art(
        gpu: &Gpu,
        png: &[u8],
        picture: (u32, u32),
        alpha: bool,
        allowed: &[u32],
    ) -> anyhow::Result<Enhanced> {
        let art = validate_art(png, picture, alpha, allowed)?;
        Ok(Enhanced::from_levels(gpu, &art.levels()))
    }

    /// The texture of replacement art already decoded and mipped on the CPU
    /// ([`ArtImage::levels`]): the GPU half of [`Enhanced::from_art`].
    pub fn from_levels(gpu: &Gpu, art: &ArtLevels) -> Enhanced {
        let out = Enhanced::build(gpu, art.picture, art.scale);
        let (w, h) = out.size();
        assert_eq!(
            art.levels.len() as u32,
            out.mip_levels(),
            "the art's mip levels"
        );
        for (level, bytes) in art.levels.iter().enumerate() {
            let (lw, lh) = ((w >> level).max(1), (h >> level).max(1));
            assert_eq!(bytes.len(), (lw * lh * 8) as usize, "level {level}");
            gpu.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &out.texture,
                    mip_level: level as u32,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                bytes,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(lw * 8),
                    rows_per_image: Some(lh),
                },
                wgpu::Extent3d {
                    width: lw,
                    height: lh,
                    depth_or_array_layers: 1,
                },
            );
        }
        out
    }

    /// The texture seen through all its mips.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    /// A view of mip `level` alone (to render into).
    pub fn level_view(&self, level: u32) -> &wgpu::TextureView {
        &self.level_views[level as usize]
    }

    /// The texture.
    pub fn texture(&self) -> &wgpu::Texture {
        &self.texture
    }

    /// The source picture's size.
    pub fn picture(&self) -> (u32, u32) {
        self.picture
    }

    /// The texture's size, `picture × scale`.
    pub fn size(&self) -> (u32, u32) {
        (self.picture.0 * self.scale, self.picture.1 * self.scale)
    }

    /// Texels per source pixel: 1, or the replacement art's multiple.
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// The GPU memory of the texture, every mip level (`Rgba16Float`, 8 bytes a texel).
    pub fn bytes(&self) -> u64 {
        let (w, h) = self.size();
        (0..self.mip_levels())
            .map(|l| u64::from((w >> l).max(1)) * u64::from((h >> l).max(1)) * 8)
            .sum()
    }

    /// The number of mip levels.
    pub fn mip_levels(&self) -> u32 {
        self.level_views.len() as u32
    }

    /// `log2(scale)`: the lod at which one source texel is one texel.
    pub fn lod_bias(&self) -> f32 {
        (self.scale as f32).log2()
    }
}
