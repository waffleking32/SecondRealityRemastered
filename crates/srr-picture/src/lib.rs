//! The picture enhancer's shared pieces: palettes, the enhanced-picture texture, CPU mips and the
//! `picture_sample` WGSL.

pub mod art;
mod enhanced;
mod enhancer;
pub mod mips;
mod palette;

pub use enhanced::{Enhanced, Input, MaskRule};
pub use enhancer::Enhancer;
pub use palette::Palette;

/// `picture.wgsl`: `picture_sample` and `picture_lod`.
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
}
