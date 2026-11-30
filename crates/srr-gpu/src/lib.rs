//! GPU plumbing for Second Reality Remastered: device, float targets, tonemap and readback.
//!
//! [`Gpu`] holds the device and queue ([`Gpu::submit`] records and submits one encoder). Every
//! effect renders into a [`Target`] (linear `Rgba16Float`; [`Target::clear_pass`] begins a
//! pass over it). [`Tonemap`] turns that into an
//! sRGB 8-bit image, and [`Readback`] brings frames back to the CPU for export and golden tests.
//! [`with_wgsl`] prepends the WGSL every shader shares, and the full-screen helpers
//! ([`fullscreen_pipeline_in`], [`clear_pass`], [`draw_fullscreen`]), [`bind_group`] and
//! [`bind_group_layout`] (with its binding-type constructors), [`uniform_buffer`], [`extent`] and
//! [`texture_with_data`] serve the most common passes. [`golden`] and [`image`] are the golden-image checks and PNG helpers
//! every effect's tests use.

mod bind;
mod device;
mod fullscreen;
pub mod golden;
pub mod image;
mod readback;
pub mod srgb;
mod target;
mod texture;
mod tonemap;

pub use srr_core::f16;

pub use bind::{
    bind_group, bind_group_layout, buffer_binding, texture_2d, texture_2d_array, uniform_buffer,
};
pub use device::{Gpu, instance, require_adapter};
pub use fullscreen::{
    clear_pass, clear_pass_to, draw_fullscreen, fullscreen_pipeline, fullscreen_pipeline_in,
    with_wgsl,
};
pub use readback::{
    Readback, ReadbackStats, RgbaOut, read_f16, render_to_rgba, render_to_rgba_samples,
};
pub use target::{COLOR_FORMAT, DEPTH_FORMAT, SAMPLES, Target};
pub use texture::{extent, texture_with_data};
pub use tonemap::{DITHER_PHASES, Dither, Tonemap, output_step, shader_encode_format};
