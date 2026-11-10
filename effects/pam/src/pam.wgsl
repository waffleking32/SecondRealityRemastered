// PAM's full-screen pass (spec §4.4, §4.5). `pass.rs` writes `U` and the classic copy
// once per draw; `landscape::WGSL` (group 1: HOI's `LandscapeGpu` before the gate, the
// grade's from it, same layout) and `srgb_encode`/`srgb_decode` are prepended.
//
// Coordinates: an output pixel's centre maps to reference units (u, v) through the
// inverse of `xform` (`landscape::band_transform`). The 320 × 200 frame's pixel (x, y)
// covers [x, x + 1) × [1.2(y − 25), 1.2(y − 24)), so frame position (x, y) = (u, 25 +
// v/1.2), and panorama position (u + 320, v/1.2) as U2A's.

struct U {
    // Reference units to NDC: sx, sy, ox, oy.
    xform: vec4<f32>,
    // Width, height, the canvas's LOD (smooth), -.
    misc: vec4<f32>,
    // Phase (0 the hold, 1 from the gate), classic's frame layer (−1: the cleared
    // page), smooth's layers k and k + 1.
    state: vec4<i32>,
    // Smooth: the weight α of layer k + 1, the wash w (display units), -, -.
    weights: vec4<f32>,
    // Smooth: layer k is sampled at c + (p − c) / xy, layer k + 1 at c + (p − c) / zw.
    scales: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;
// Classic: the tick's copy of PAL.PAL, 6-bit per channel.
@group(0) @binding(1) var<uniform> pam_copy: array<vec4<u32>, 256>;
// The 40 drawn frames' indices, 320 × 200.
@group(0) @binding(2) var pam_frames: texture_2d_array<u32>;
// Smooth: the 40 deltas D_k, linear RGB, signed.
@group(0) @binding(3) var pam_deltas: texture_2d_array<f32>;

// U2A's page starts at panorama column 320.
const PAM_COLUMN: i32 = 320;
// Frame row 0's band row: v = 1.2·(y − 25).
const PAM_BAND_TOP: i32 = 25;
const PAM_WIDTH: i32 = 320;
const PAM_HEIGHT: i32 = 200;
// The explosion's centre in continuous frame coordinates (spec §4.1).
const PAM_CENTRE: vec2<f32> = vec2<f32>(160.0, 100.0);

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

// Classic (spec §4.4). The hold: U2A's classic Done call, `landscape_classic_at(u, v,
// 320)` through the panorama's palette. From the gate: the cell (⌊x⌋, ⌊y⌋), nudged off
// ties as the hold's lookup is; index 0 off rows 0–199 and on the cleared page;
// columns clamped to the edge (only wider than 16:9); through the tick's copy. /63,
// decoded.
fn pam_classic(r: vec2<f32>) -> vec3<f32> {
    var c: vec3<u32>;
    if (u.state.x == 0) {
        c = landscape_palette(landscape_classic_at(r.x, r.y, PAM_COLUMN));
    } else {
        var index = 0u;
        let row = landscape_classic_row(r.y) + PAM_BAND_TOP;
        let layer = u.state.y;
        if (layer >= 0 && row >= 0 && row < PAM_HEIGHT) {
            let col = clamp(i32(floor(r.x + LANDSCAPE_TIE_BIAS)), 0, PAM_WIDTH - 1);
            index = textureLoad(pam_frames, vec2<i32>(col, row), layer, 0).r;
        }
        c = pam_copy[index].rgb;
    }
    return srgb_decode(vec3<f32>(c) / 63.0);
}

// D_layer at continuous frame position `p` (texel i centred at i + 0.5): Catmull-Rom over
// 4 × 4 texels as nine bilinear taps through `landscape_linear_clamp` (clamp-to-edge),
// de-ringed by clamping per channel to the 2 × 2 nearest texels (LOGOS ruling SR1, PAM
// PM8). Written here: the landscape's `landscape_canvas_at` reads its own canvas only.
fn pam_delta(layer: i32, p: vec2<f32>) -> vec3<f32> {
    let dims = vec2<f32>(f32(PAM_WIDTH), f32(PAM_HEIGHT));
    let q = p - 0.5;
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
        var line = vec3<f32>(0.0);
        for (var i = 0; i < 3; i++) {
            line += kx[i] * textureSampleLevel(
                pam_deltas,
                landscape_linear_clamp,
                vec2<f32>(tx[i], ty[j]),
                layer,
                0.0,
            ).rgb;
        }
        sum += ky[j] * line;
    }
    let hi_texel = vec2<i32>(PAM_WIDTH - 1, PAM_HEIGHT - 1);
    let t0 = clamp(vec2<i32>(b), vec2<i32>(0), hi_texel);
    let t1 = clamp(vec2<i32>(b) + 1, vec2<i32>(0), hi_texel);
    let n00 = textureLoad(pam_deltas, t0, layer, 0).rgb;
    let n10 = textureLoad(pam_deltas, vec2<i32>(t1.x, t0.y), layer, 0).rgb;
    let n01 = textureLoad(pam_deltas, vec2<i32>(t0.x, t1.y), layer, 0).rgb;
    let n11 = textureLoad(pam_deltas, t1, layer, 0).rgb;
    let lo = min(min(n00, n10), min(n01, n11));
    let hi = max(max(n00, n10), max(n01, n11));
    return clamp(sum, lo, hi);
}

// Smooth (spec §4.5). The hold: U2A's smooth Done call, `landscape_view(u, v, 320, lod)`
// with HOI bound. From the gate: the same call with the grade bound, plus the
// motion-compensated delta D(t) at frame position (x, y) (ruling PM5), clamped to
// [0, 1]; encoded, washed d′ = w + (1 − w)·d (ruling PM6), decoded.
fn pam_smooth(r: vec2<f32>) -> vec3<f32> {
    let base = landscape_view(r.x, r.y, f32(PAM_COLUMN), u.misc.z);
    if (u.state.x == 0) {
        return base;
    }
    let p = vec2<f32>(r.x, f32(PAM_BAND_TOP) + r.y / 1.2);
    let a = u.weights.x;
    var d = (1.0 - a) * pam_delta(u.state.z, PAM_CENTRE + (p - PAM_CENTRE) / u.scales.xy);
    if (a > 0.0) {
        d += a * pam_delta(u.state.w, PAM_CENTRE + (p - PAM_CENTRE) / u.scales.zw);
    }
    let lin = clamp(base + d, vec3<f32>(0.0), vec3<f32>(1.0));
    let w = u.weights.y;
    return srgb_decode(w + (1.0 - w) * srgb_encode(lin));
}

@fragment
fn fs_classic(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(pam_classic(reference_at(frag)), 1.0);
}

@fragment
fn fs_smooth(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(pam_smooth(reference_at(frag)), 1.0);
}
