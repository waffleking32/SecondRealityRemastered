//! The picture enhancer's shared pieces: palettes, the enhanced-picture texture, CPU mips and the
//! `picture_sample` and `picture_pixels` WGSL.

pub mod art;
mod enhanced;
mod enhancer;
pub mod mips;
mod palette;

pub use enhanced::{ArtImage, Enhanced, Input, MaskRule, validate_art};
pub use enhancer::Enhancer;
pub use palette::Palette;

/// `picture.wgsl`: the filtered picture (`picture_sample`, `picture_lod`) and the picture as sharp
/// pixels (`picture_pixels`, with `picture_edge`, `picture_footprint_of`, `picture_footprint` and
/// `picture_pixels_lod`; sharp-pixels spec §2).
pub const WGSL: &str = include_str!("picture.wgsl");

/// `shader` with [`WGSL`] prepended. The sRGB functions are not included; wrap with
/// `srr_gpu::srgb::with_wgsl` as well when needed.
pub fn with_wgsl(shader: &str) -> String {
    format!("{WGSL}\n{shader}")
}

/// Tuning constants of the enhancer (spec §3).
pub mod tuning {
    pub const T_LO: f32 = 0.06;
    pub const T_HI: f32 = 0.14;
    pub const SIGMA_C: f32 = 0.05;
    pub const SIGMA_S: f32 = 1.4;
    pub const LV2_COEFFICIENT: f32 = 2.0;
    pub const N_BAND: f32 = 2.0;
    pub const N_TEXTURE: f32 = 3.0;
    /// Radius of the distinct-colour window: 1 is 3×3, 2 is 5×5, 3 is 7×7.
    pub const N_RADIUS: i32 = 2;
}

/// The enhancer's tuning as values, for comparing variants at run time; [`Default`] is the
/// production [`tuning`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub t_lo: f32,
    pub t_hi: f32,
    pub sigma_c: f32,
    pub sigma_s: f32,
    pub lv2_coefficient: f32,
    pub n_band: f32,
    pub n_texture: f32,
    pub n_radius: i32,
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning {
            t_lo: tuning::T_LO,
            t_hi: tuning::T_HI,
            sigma_c: tuning::SIGMA_C,
            sigma_s: tuning::SIGMA_S,
            lv2_coefficient: tuning::LV2_COEFFICIENT,
            n_band: tuning::N_BAND,
            n_texture: tuning::N_TEXTURE,
            n_radius: tuning::N_RADIUS,
        }
    }
}
