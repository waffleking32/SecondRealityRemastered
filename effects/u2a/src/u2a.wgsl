// U2A's landscape pass (spec §4.2, §4.9). `pass.rs` writes `U`; `landscape::WGSL`
// (group 1) and `srgb_encode`/`srgb_decode` are prepended.
//
// Coordinates: an output pixel's centre maps to reference units (u, v) through the
// inverse of `xform` (`landscape::band_transform`, which is visu's `view_transform`).
// The original's page pixel (x, Y) is the cell [x, x + 1) × [1.2(Y − 25), 1.2(Y − 24)),
// so (u, v) is panorama position (u + 320, v/1.2): page row Y is band row Y − 25.

struct U {
    // Reference units to NDC: sx, sy, ox, oy.
    xform: vec4<f32>,
    // width, height, the canvas's LOD (smooth), -
    misc: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;

// U2A's page starts at panorama column 320 (`U2ABG.UH` is `HOI.U` cut there).
const COLUMN: i32 = 320;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// The reference position (u, v) of the pixel whose centre is `frag`.
fn reference_at(frag: vec4<f32>) -> vec2<f32> {
    let size = u.misc.xy;
    let ndc = vec2<f32>(frag.x / size.x * 2.0 - 1.0, 1.0 - frag.y / size.y * 2.0);
    return (ndc - u.xform.zw) / u.xform.xy;
}

// Classic: the panorama's index at (⌊u⌋ + 320, ⌊v/1.2⌋), nudged off ties, black off
// the band (ALKU's classic rules, so the hand-over matches), through the panorama's
// palette, /63, decoded.
@fragment
fn fs_landscape_classic(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let r = reference_at(frag);
    let index = landscape_classic_at(r.x, r.y, COLUMN);
    let c = vec3<f32>(landscape_palette(index)) / 63.0;
    return vec4<f32>(srgb_decode(c), 1.0);
}

// Smooth: ALKU's canvas at panorama position (u + 320, v/1.2) through `landscape_view`
// (`landscape_smooth(u + 320, v/1.2, lod, 480)`: the ground below the band is magnified
// about the view's centre column, 160 + 320), at `landscape::canvas_lod`'s level of
// detail. Linear RGB: above the band the whole panorama's star field, below it the
// painted ice continued toward the viewer, past column 639 the canvas mirrored. The
// same call as ALKU's smooth at its last pan, so the hand-over is the same lookup.
// Drawn first (writing depth 0, reversed Z: infinitely far) and again as the end
// overlay, blended with a constant factor.
@fragment
fn fs_landscape_smooth(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let r = reference_at(frag);
    return vec4<f32>(landscape_view(r.x, r.y, f32(COLUMN), u.misc.z), 1.0);
}
