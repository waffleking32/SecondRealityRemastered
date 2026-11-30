//! Helpers shared by LOGOS's test files.

use logos::Logo;
use srr_core::{Effect, Framing, Time};
use srr_gpu::{Gpu, SAMPLES, render_to_rgba_samples};

/// `effect` prepared and rendered at `ticks` into a `w × h` 4-sample target, as the player
/// and export create it, read back as RGBA.
pub fn render(gpu: &Gpu, effect: &mut Logo, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &Time::from_ticks(ticks), &frame)
    })
}
