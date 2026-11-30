//! GPU plumbing for Second Reality Remastered: device, float targets, tonemap and readback.
//!
//! Every effect renders into a [`Target`] (linear `Rgba16Float`). [`Tonemap`] turns that into an
//! sRGB 8-bit image, and [`Readback`] brings frames back to the CPU for export and golden tests.

mod bind;
mod device;
mod fullscreen;
pub mod golden;
pub mod image;
mod readback;
pub mod srgb;
mod target;
mod tonemap;

pub use srr_core::f16;

pub use bind::bind_group;
pub use device::{Gpu, instance, require_adapter};
pub use fullscreen::{
    clear_pass, draw_fullscreen, fullscreen_pipeline, fullscreen_pipeline_in, with_wgsl,
};
pub use readback::{
    Readback, ReadbackStats, RgbaOut, read_f16, render_to_rgba, render_to_rgba_samples,
};
pub use target::{COLOR_FORMAT, DEPTH_FORMAT, SAMPLES, Target};
pub use tonemap::{DITHER_PHASES, Dither, Tonemap, output_step, shader_encode_format};
