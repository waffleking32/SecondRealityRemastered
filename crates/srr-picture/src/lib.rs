//! The smooth style's hand-drawn pictures. The design is in
//! `docs/superpowers/specs/2026-11-13-sharp-pixels-design.md` (the "sharp-pixels spec" the
//! comments cite by section).
//!
//! - The decode: [`PictureDecoder::run`] writes an index picture through a [`Palette`] into a
//!   [`PictureTexture`], the picture at its own size in linear light, and builds its mips. It is
//!   run again whenever the palette changes.
//! - The art slots: [`art`] lists them and holds the replacement PNGs embedded from
//!   `assets/art/` at build time; [`PictureTexture::from_art`] makes the texture of one, a whole
//!   multiple of its picture.
//! - The mips: [`mips`] is the CPU chain; the GPU chain ([`PictureDecoder::mips`]) is the same
//!   boxes.
//! - The two samplers, in [`WGSL`] (which [`shader_source`] prepends to a shader):
//!   `picture_pixels` shows a picture as its original pixels, crisp blocks with edges one output
//!   pixel wide, and hands over to `picture_sample`, the filtered picture, where it is minified. Replacement art is always filtered.
//! - The stage: [`stage`] is what surrounds a picture painted to its own edge where the original
//!   shows black: the picture's own blurred, darkened light. `picture_cover` draws the
//!   picture's edge and `picture_stage` the stage.

pub mod art;
mod decoder;
pub mod mips;
mod palette;
pub mod stage;
mod texture;

pub use decoder::PictureDecoder;
pub use palette::Palette;
pub use texture::{ArtImage, ArtLevels, Input, MaskRule, PictureTexture, validate_art};

/// `picture.wgsl`: the filtered picture (`picture_sample`, `picture_lod`) and the picture as sharp
/// pixels (`picture_pixels`, with `picture_edge`, `picture_footprint_of`, `picture_footprint` and
/// `picture_pixels_lod`; sharp-pixels spec §2), and the picture's edge and stage (`picture_cover`,
/// `picture_stage`; [`stage`]).
pub const WGSL: &str = include_str!("picture.wgsl");

/// The sampler `picture_sample` and `picture_pixels` read a picture with: trilinear, clamped to
/// the edge.
pub fn picture_sampler(gpu: &srr_gpu::Gpu, label: &str) -> wgpu::Sampler {
    gpu.device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some(label),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    })
}

/// The source of a shader that uses [`WGSL`]: `shader` with it and the shared WGSL
/// (`srr_gpu::with_wgsl`) prepended.
pub fn shader_source(shader: &str) -> String {
    srr_gpu::with_wgsl(&format!("{WGSL}\n{shader}"))
}
