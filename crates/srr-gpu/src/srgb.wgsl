// The sRGB transfer function, shared by every shader (prepended by `srr_gpu::with_wgsl`).
// The same constants as `srr_gpu::srgb::{encode, decode}` in Rust.

// Linear 0-1 to sRGB-encoded display value.
fn srgb_encode(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

// sRGB-encoded display value 0-1 to linear.
fn srgb_decode(s: vec3<f32>) -> vec3<f32> {
    let lo = s / 12.92;
    let hi = pow((s + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, s <= vec3<f32>(0.04045));
}

// A 6-bit DAC value (0-63, clamped) to linear.
fn srgb_decode6(c: vec3<f32>) -> vec3<f32> {
    return srgb_decode(clamp(c, vec3<f32>(0.0), vec3<f32>(63.0)) / 63.0);
}
