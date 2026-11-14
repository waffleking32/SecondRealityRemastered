// The landscape's canvas (spec §4.5, ruling A4; sharp-pixels spec §4.9), composed once by
// `LandscapeGpu` into level 0 of an `Rgba16Float` target; `srr-picture`'s mip pass builds
// the rest. Prepend `srr_gpu::srgb::with_wgsl`'s transfer functions.
//
// The canvas's scale `s` is the band's width over the panorama's 640 columns: 1 (the
// decoded panorama: a 640 × 950 canvas of original pixels) or 2 (replacement art, read
// at its 2× level: 1280 × 1900).
//
// Output rows, in 1× rows (each `s` texels tall): 0-399 the sky, each star cell `s` × `s`
// texels; 400-549 the band; 550-949 the ground, the band's rows mirrored between 149 and
// 122 (`canvas::ground_source_row_at`) at the 1× rows' gains. Linear light, alpha 1.

@group(0) @binding(0) var canvas_sky: texture_2d<u32>;
@group(0) @binding(1) var<uniform> canvas_pal: array<vec4<u32>, 64>;
@group(0) @binding(2) var canvas_band: texture_2d<f32>;
@group(0) @binding(3) var<uniform> canvas_gains: array<vec4<f32>, 400>;

// The panorama's columns.
const CANVAS_WIDTH: i32 = 640;
// The sky's rows (1×), and the band's.
const CANVAS_SKY_ROWS: i32 = 400;
const CANVAS_BAND_ROWS: i32 = 150;
// The first band row (1×) of the ice the ground mirrors: `canvas::GROUND_TOP`.
const CANVAS_GROUND_TOP: i32 = 122;

@vertex
fn vs_canvas(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// The band row (in the band's own rows, `s` a 1× row) that ground row `g` (0 just below
// the band) holds: 150·s − 1 down to 122·s, then back up, mirror-repeating.
// `canvas::ground_source_row_at` is its Rust twin.
fn landscape_ground_row(g: i32, s: i32) -> i32 {
    let last = CANVAS_BAND_ROWS * s - 1;
    let top = CANVAS_GROUND_TOP * s;
    let period = last + 1 - top;
    let t = g % (2 * period);
    if (t < period) {
        return last - t;
    }
    return top + (t - period);
}

@fragment
fn fs_canvas(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
    let s = i32(textureDimensions(canvas_band, 0).x) / CANVAS_WIDTH;
    let x = i32(p.x);
    let y = i32(p.y);
    if (y < CANVAS_SKY_ROWS * s) {
        let index = textureLoad(canvas_sky, vec2<i32>(x / s, y / s), 0).r;
        let c = vec3<f32>(canvas_pal[min(index, 63u)].rgb) / 63.0;
        return vec4<f32>(srgb_decode(c), 1.0);
    }
    let b = y - CANVAS_SKY_ROWS * s;
    if (b < CANVAS_BAND_ROWS * s) {
        return textureLoad(canvas_band, vec2<i32>(x, b), 0);
    }
    let g = b - CANVAS_BAND_ROWS * s;
    let t = textureLoad(canvas_band, vec2<i32>(x, landscape_ground_row(g, s)), 0);
    return vec4<f32>(t.rgb * canvas_gains[g / s].rgb, t.a);
}
