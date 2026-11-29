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
    // Smooth: the slots holding layers k (x) and k + 1 (y), -, -.
    slots: vec4<i32>,
    // The frames' and the background page's LOD (ruling A8: in the pictures' own levels).
    lod: f32,
};

@group(0) @binding(0) var<uniform> u: U;
// Classic: the tick's copy of PAL.PAL, 6-bit per channel.
@group(0) @binding(1) var<uniform> pam_copy: array<vec4<u32>, 256>;
// The 40 drawn frames, 320 × 200: r the index, g the mask F_k ≠ B (`srr-picture`'s).
@group(0) @binding(2) var pam_frames: texture_2d_array<u32>;
// Smooth: two frames through `srr-picture` (linear, α the mask), and the background page B.
// Smooth's star visibility per frame (`star_visibility`), on and around each star's texels,
// over `VISIBILITY_MAX` (pass.rs).
@group(0) @binding(3) var pam_vis: texture_2d_array<f32>;
const PAM_VIS_MAX: f32 = 8.0;
@group(0) @binding(4) var pam_slot0: texture_2d<f32>;
@group(0) @binding(5) var pam_slot1: texture_2d<f32>;
@group(0) @binding(6) var pam_bg: texture_2d<f32>;
// Smooth: the graded canvas without replacement art (the grade's own canvas when PAM has none),
// the landscape under the explosion's cloud (`pam_cover`).
@group(0) @binding(7) var pam_plain: texture_2d<f32>;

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

// D at continuous frame position `p` from the frame in `slot`: the frame minus the
// background page, weighted by the frame's mask coverage (B where the frame is B, so D is
// zero there), and the coverage itself (a). Frame and background page are both the filtered
// picture (`picture_sample`, de-ringed Catmull-Rom with mips, clamp-to-edge through
// `landscape_linear_clamp`) at the same position and level, at every tick (review round 3,
// "Explosion effect is very pixelated": no blocks, and key frames and in-betweens alike, so
// nothing pulses), as the base under them is (the landscape is filtered too), so inside the
// mask `base − b` stays the small smooth difference of ruling A3, and outside it the frame
// equals the page and D is zero.
fn pam_delta(slot: i32, p: vec2<f32>) -> vec4<f32> {
    let uv = p / vec2<f32>(f32(PAM_WIDTH), f32(PAM_HEIGHT));
    var s: vec4<f32>;
    if (slot == 0) {
        s = picture_sample(pam_slot0, landscape_linear_clamp, uv, u.lod);
    } else {
        s = picture_sample(pam_slot1, landscape_linear_clamp, uv, u.lod);
    }
    let b = picture_sample(pam_bg, landscape_linear_clamp, uv, u.lod);
    return vec4<f32>(s.a * (s.rgb - b.rgb), s.a);
}

// How much the explosion covers the landscape (fix round of the learned-art round, review
// finding "the background art leaks into the explosion"). D is the frame's difference from the
// filtered page, added to the canvas; over the art canvas, the art's detail beyond the filtered
// page then came through the densest cloud at full strength. The owner asked that the filter
// stay on the explosion and the background be the art ("Keep the filter we use today. This
// filter only applies to the explosion right? Not the background."), so under the cloud the
// landscape is the filtered picture the frames were drawn on (`pam_plain`), and the art shows
// where the cloud is thin. The cover is the mask's coverage `mask` (0 outside the explosion, so
// there the canvas is the art exactly) times a smoothstep of how far the frame is from the page
// over a few frame pixels round: the largest channel of their difference (linear) at frame mip
// level `PAM_COVER_LEVEL`, blended as D is, from `PAM_COVER_FROM` to `PAM_COVER_TO`.
const PAM_COVER_LEVEL: f32 = 2.0;
const PAM_COVER_FROM: f32 = 0.005;
const PAM_COVER_TO: f32 = 0.04;

// The frame in `slot` minus the background page at continuous frame position `p`, at frame
// level `PAM_COVER_LEVEL` (bilinear: an estimate of the cloud's local density, not drawn).
fn pam_apart(slot: i32, p: vec2<f32>) -> vec3<f32> {
    let uv = p / vec2<f32>(f32(PAM_WIDTH), f32(PAM_HEIGHT));
    var s: vec4<f32>;
    if (slot == 0) {
        s = textureSampleLevel(pam_slot0, landscape_linear_clamp, uv, PAM_COVER_LEVEL);
    } else {
        s = textureSampleLevel(pam_slot1, landscape_linear_clamp, uv, PAM_COVER_LEVEL);
    }
    let b = textureSampleLevel(pam_bg, landscape_linear_clamp, uv, PAM_COVER_LEVEL);
    return s.rgb - b.rgb;
}

fn pam_cover(mask: f32, apart: vec3<f32>) -> f32 {
    let m = max(abs(apart.r), max(abs(apart.g), abs(apart.b)));
    return mask * smoothstep(PAM_COVER_FROM, PAM_COVER_TO, m);
}

// Smooth (spec §4.5). The hold: U2A's smooth Done call, `landscape_view(u, v, 320, lod)`
// with HOI bound. From the gate: the same call with the grade bound, plus the
// motion-compensated delta D(t) at frame position (x, y) (ruling PM5), clamped to
// [0, 1]; encoded, washed d′ = w + (1 − w)·d (ruling PM6), decoded. The stars
// (`landscape_view_stars`, review round 3) are out of the canvas, the background page and
// the frames (`smooth_frame_texels`), so D carries no copy of them; where the explosion's
// mask covers a star it is shown at the share of its light the frames leave it
// (`star_visibility`), sharp and in its place, and the rest is taken out by the coverage.
fn pam_smooth(r: vec2<f32>) -> vec3<f32> {
    var base = landscape_view(r.x, r.y, f32(PAM_COLUMN), u.misc.z);
    if (u.state.x == 0) {
        return base;
    }
    let p = vec2<f32>(r.x, f32(PAM_BAND_TOP) + r.y / 1.2);
    let a = u.weights.x;
    let p0 = PAM_CENTRE + (p - PAM_CENTRE) / u.scales.xy;
    let p1 = PAM_CENTRE + (p - PAM_CENTRE) / u.scales.zw;
    var d = (1.0 - a) * pam_delta(u.slots.x, p0);
    var apart = (1.0 - a) * pam_apart(u.slots.x, p0);
    if (a > 0.0) {
        d += a * pam_delta(u.slots.y, p1);
        apart += a * pam_apart(u.slots.y, p1);
    }
    // Under the cloud, the filtered picture for the art (`pam_cover`); the same canvas twice
    // without art, so nothing changes there.
    let cover = pam_cover(d.a, apart);
    if (cover > 0.0) {
        let x = r.x + f32(PAM_COLUMN);
        let y = r.y / 1.2;
        let centre = 160.0 + f32(PAM_COLUMN);
        let plain = landscape_smooth_canvas_of(pam_plain, x, y, u.misc.z, centre);
        base += cover * (plain - landscape_smooth_canvas(x, y, u.misc.z, centre));
    }
    // The stars stay at their place in the sky (the frames are scaled, the sky is not): the
    // visibility is read at the unscaled position, blended as the frames are.
    var vis = 0.0;
    let q = vec2<i32>(floor(p));
    if (q.x >= 0 && q.x < PAM_WIDTH && q.y >= 0 && q.y < PAM_HEIGHT) {
        vis = PAM_VIS_MAX * ((1.0 - a) * textureLoad(pam_vis, q, u.state.z, 0).r
            + a * textureLoad(pam_vis, q, u.state.w, 0).r);
    }
    let stars = landscape_view_stars(r.x, r.y, f32(PAM_COLUMN), u.misc.z);
    let lin = clamp(base - d.a * (1.0 - vis) * stars + d.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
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
