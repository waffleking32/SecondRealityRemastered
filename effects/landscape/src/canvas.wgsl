// The landscape's 2× canvas (spec §4.5, ruling A4), composed once by `LandscapeGpu::new`
// into level 0 of a 1280 × 1900 `Rgba16Float` target; the enhancer's mip pass builds the
// rest. Prepend `srr_gpu::srgb::with_wgsl`'s transfer functions.
//
// Output rows, in 2× texels: 0-799 the sky, each 1× star cell 2 × 2; 800-1099 the enhanced
// band; 1100-1899 the ground, the band's rows mirrored between 299 and 244 (the 2× twin of
// `canvas::ground_source_row`) at the 1× rows' gains. Linear light, alpha 1.

@group(0) @binding(0) var canvas_sky: texture_2d<u32>;
@group(0) @binding(1) var<uniform> canvas_pal: array<vec4<u32>, 64>;
@group(0) @binding(2) var canvas_band: texture_2d<f32>;
@group(0) @binding(3) var<uniform> canvas_gains: array<vec4<f32>, 400>;

// The sky's rows (2×), and the band's.
const CANVAS_SKY_ROWS: i32 = 800;
const CANVAS_BAND_ROWS: i32 = 300;
// The 2× band rows the ground mirrors between: 2·150 − 1 and 2·122.
const CANVAS_GROUND_LAST: i32 = 299;
const CANVAS_GROUND_TOP: i32 = 244;

@vertex
fn vs_canvas(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// The 2× band row ground row `g2` (0 just below the band) holds: 299 down to 244, then
// back up, mirror-repeating. `canvas::ground_source_row_2x` is its Rust twin.
fn landscape_ground_row_2x(g2: i32) -> i32 {
    let period = CANVAS_GROUND_LAST + 1 - CANVAS_GROUND_TOP;
    let t = g2 % (2 * period);
    if (t < period) {
        return CANVAS_GROUND_LAST - t;
    }
    return CANVAS_GROUND_TOP + (t - period);
}

@fragment
fn fs_canvas(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let x = i32(p.x);
    let y = i32(p.y);
    if (y < CANVAS_SKY_ROWS) {
        let index = textureLoad(canvas_sky, vec2<i32>(x / 2, y / 2), 0).r;
        let c = vec3<f32>(canvas_pal[min(index, 63u)].rgb) / 63.0;
        return vec4<f32>(srgb_decode(c), 1.0);
    }
    let b = y - CANVAS_SKY_ROWS;
    if (b < CANVAS_BAND_ROWS) {
        return textureLoad(canvas_band, vec2<i32>(x, b), 0);
    }
    let g2 = b - CANVAS_BAND_ROWS;
    let t = textureLoad(canvas_band, vec2<i32>(x, landscape_ground_row_2x(g2)), 0);
    return vec4<f32>(t.rgb * canvas_gains[g2 / 2].rgb, t.a);
}
