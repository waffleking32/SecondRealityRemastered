// The landscape's sampling module (spec §4.2, §4.9), shared by ALKU and U2A:
// `landscape::WGSL`. Prepend it to a part's shader (after `srr_gpu::srgb::with_wgsl`'s
// transfer functions) and bind `LandscapeGpu::bind_group()` at group 1.
//
// Coordinates: X is a panorama column position and Y a band row position, so column c
// spans [c, c + 1) with its centre at c + 0.5, and band row r spans [r, r + 1). The band
// is rows 0-149; the canvas holds it at rows EXTEND..EXTEND + 150.

@group(1) @binding(0) var landscape_panorama: texture_2d<u32>;
@group(1) @binding(1) var<uniform> landscape_pal: array<vec4<u32>, 64>;
@group(1) @binding(2) var landscape_canvas: texture_2d<f32>;
@group(1) @binding(3) var landscape_canvas_sampler: sampler;
@group(1) @binding(4) var landscape_linear_clamp: sampler;

const LANDSCAPE_WIDTH: i32 = 640;
const LANDSCAPE_ROWS: i32 = 150;
const LANDSCAPE_EXTEND: f32 = 400.0;
// The index classic shows off the band: entry 0, which is black.
const LANDSCAPE_BLACK: u32 = 0u;

// Classic: the panorama's index at column `col` (clamped to 0-639, so the edge column
// repeats past the ends) and band row `row`; LANDSCAPE_BLACK off the band.
fn landscape_classic_index(col: i32, row: i32) -> u32 {
    if (row < 0 || row >= LANDSCAPE_ROWS) {
        return LANDSCAPE_BLACK;
    }
    let c = clamp(col, 0, LANDSCAPE_WIDTH - 1);
    return textureLoad(landscape_panorama, vec2<i32>(c, row), 0).r;
}

// The palette entry `v` (0-63), 6-bit per channel.
fn landscape_palette(v: u32) -> vec3<u32> {
    return landscape_pal[min(v, 63u)].rgb;
}

// Catmull-Rom weights for taps -1, 0, 1, 2 at fraction t.
fn landscape_catmull_rom(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return 0.5 * vec4<f32>(
        -t3 + 2.0 * t2 - t,
        3.0 * t3 - 5.0 * t2 + 2.0,
        -3.0 * t3 + 4.0 * t2 + t,
        t3 - t2,
    );
}

// Catmull-Rom on the canvas at mip `level`, as nine bilinear taps (LNS&ZOOM's form):
// `pos` in level-0 texels. The sampler mirrors past the panorama's ends and clamps
// above the sky and below the ground.
//
// De-ringed: the result is clamped, per channel, to the range of the 2 × 2 texels it
// interpolates between (four more taps, each at a texel centre, so exact and still
// mirrored). Without it, Catmull-Rom's negative lobes ring around every star: a dark
// halo on the sky, black where it undershoots past 0.
fn landscape_catmull9(pos: vec2<f32>, level: i32) -> vec3<f32> {
    let dims = vec2<f32>(textureDimensions(landscape_canvas, level));
    let full = vec2<f32>(textureDimensions(landscape_canvas, 0));
    let q = pos * dims / full - 0.5;
    let b = floor(q);
    let f = q - b;
    let wx = landscape_catmull_rom(f.x);
    let wy = landscape_catmull_rom(f.y);
    let mx = wx.y + wx.z;
    let my = wy.y + wy.z;
    let tx = vec3<f32>(b.x - 0.5, b.x + 0.5 + wx.z / mx, b.x + 2.5) / dims.x;
    let ty = vec3<f32>(b.y - 0.5, b.y + 0.5 + wy.z / my, b.y + 2.5) / dims.y;
    let kx = vec3<f32>(wx.x, mx, wx.w);
    let ky = vec3<f32>(wy.x, my, wy.w);
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < 3; j++) {
        var row = vec3<f32>(0.0);
        for (var i = 0; i < 3; i++) {
            row += kx[i] * textureSampleLevel(
                landscape_canvas,
                landscape_canvas_sampler,
                vec2<f32>(tx[i], ty[j]),
                f32(level),
            ).rgb;
        }
        sum += ky[j] * row;
    }
    let c0 = (b + 0.5) / dims;
    let c1 = (b + 1.5) / dims;
    let n00 = textureSampleLevel(landscape_canvas, landscape_canvas_sampler, c0, f32(level)).rgb;
    let n10 = textureSampleLevel(
        landscape_canvas,
        landscape_canvas_sampler,
        vec2<f32>(c1.x, c0.y),
        f32(level),
    ).rgb;
    let n01 = textureSampleLevel(
        landscape_canvas,
        landscape_canvas_sampler,
        vec2<f32>(c0.x, c1.y),
        f32(level),
    ).rgb;
    let n11 = textureSampleLevel(landscape_canvas, landscape_canvas_sampler, c1, f32(level)).rgb;
    let lo = min(min(n00, n10), min(n01, n11));
    let hi = max(max(n00, n10), max(n01, n11));
    return clamp(sum, lo, hi);
}

// Catmull-Rom at canvas position `pos` (level-0 texels), blending the two mip levels
// nearest `lod`.
fn landscape_canvas_at(pos: vec2<f32>, lod: f32) -> vec3<f32> {
    let top = f32(textureNumLevels(landscape_canvas) - 1u);
    let l = clamp(lod, 0.0, top);
    let l0 = floor(l);
    var c = landscape_catmull9(pos, i32(l0));
    if (l > l0) {
        c = mix(c, landscape_catmull9(pos, i32(l0) + 1), l - l0);
    }
    return c;
}

// How fast the band's texture gives way to the flat ground below it, in band rows: the
// mirrored band's weight is exp(-(Y - 150)/LANDSCAPE_SEAM_ROWS).
const LANDSCAPE_SEAM_ROWS: f32 = 10.0;
// The mirrored band's extra level of detail is log2(1 + (Y - 150)/LANDSCAPE_SEAM_BLUR_ROWS).
const LANDSCAPE_SEAM_BLUR_ROWS: f32 = 3.0;
// Past this weight the mirrored band is not sampled.
const LANDSCAPE_SEAM_MIN: f32 = 1.0 / 1024.0;

// Smooth: the canvas at panorama position (X, Y), band row Y (negative above the band,
// 150 and more below), Catmull-Rom in linear light at level of detail `lod` (log2 of
// canvas texels per output pixel), blending the two nearest levels. Linear RGB, 0-1.
//
// Below the band the canvas's ground is flat per column, which would meet the painted
// ground in a hard line at Y = 150. So the band is mirrored about its bottom edge and
// blended in, fading out and blurring over a few rows: at Y = 150 the two are the same
// point, so the texture runs on without a seam and softens into the flat ground.
fn landscape_smooth(X: f32, Y: f32, lod: f32) -> vec3<f32> {
    var c = landscape_canvas_at(vec2<f32>(X, Y + LANDSCAPE_EXTEND), lod);
    let below = Y - f32(LANDSCAPE_ROWS);
    if (below > 0.0) {
        let w = exp(-below / LANDSCAPE_SEAM_ROWS);
        if (w > LANDSCAPE_SEAM_MIN) {
            let mirrored = vec2<f32>(X, f32(LANDSCAPE_ROWS) - below + LANDSCAPE_EXTEND);
            // Blurred more the further it is reflected, so it reads as ground, not a mirror.
            let blur = log2(1.0 + below / LANDSCAPE_SEAM_BLUR_ROWS);
            c = mix(c, landscape_canvas_at(mirrored, max(lod, 0.0) + blur), w);
        }
    }
    // De-ringed per level, so already within the texels' range; kept as a guard.
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}
