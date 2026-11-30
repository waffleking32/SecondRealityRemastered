// Shared by `visu.wgsl` and U2E's `u2e.wgsl`, after `srgb.wgsl` and the generated `NEAR` and
// `LAYER_NUDGE` (`visu::objects::with_wgsl`).

// The original's window starts at row 25; a row is 1.2 square units.
const TOP_ROW: f32 = 25.0;
const ROW: f32 = 1.2;

// A 6-bit colour to linear light.
fn decode6(c: vec3<f32>) -> vec4<f32> {
    return vec4<f32>(srgb_decode(clamp(c / 63.0, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}
