// ALKU's full-screen pass (spec §4.4-§4.7). `pass.rs` writes `U`; `landscape::WGSL`
// (group 1) and `srgb_encode`/`srgb_decode` are prepended.
//
// Coordinates: an output pixel's centre maps to reference units (u, v) through the
// inverse of `xform`; the original screen's pixel is (x, l) = (u, v/0.6 + 50) and the
// panorama's (X, Y) = (u + o, v/1.2). Classic's colour maths is the CPU reference's,
// in whole 6-bit display units.

struct U {
    // Reference units to NDC: sx, sy, ox, oy.
    xform: vec4<f32>,
    // width, height, the canvas's LOD, 1 = smooth
    misc: vec4<f32>,
    // phase (0 black, 1 card, 2 landscape), mask layer (-1 none), the card's a,
    // 1 when `coverage` holds this frame's text (smooth)
    state: vec4<i32>,
    // classic's o, k, j, -
    land: vec4<i32>,
    // smooth's o, picture fade, text fade, card fade
    sm: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var masks: texture_2d_array<u32>;
// Smooth's text coverage α per output pixel, from the glyph pass (`glyphs.wgsl`).
@group(2) @binding(0) var coverage: texture_2d<f32>;

const SCREEN_W: i32 = 320;
const SCREEN_H: i32 = 400;
// The band's lines: 50-349, two per band row.
const BAND_TOP: i32 = 50;
const BAND_BOTTOM: i32 = 350;
// Some output pixel centres land exactly on a cell boundary (180×320 is 16/9 units a
// pixel), where f32 rounding would pick the cell differently per GPU. Classic nudges
// its cell lookups off such ties; on the original grid every centre is at least ¼ of a
// cell from an edge, so the nudge never moves one there.
const TIE_BIAS: f32 = 1.0 / 256.0;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// The text colours T1, T2, T3 (D24's grey entries 1-3), 6-bit.
fn text_level(level: u32) -> i32 {
    return select(select(63, 30, level == 2u), 10, level == 1u);
}

// A 6-bit value per channel, displayed.
fn decode6(c: vec3<u32>) -> vec3<f32> {
    return srgb_decode(vec3<f32>(min(c, vec3<u32>(63u))) / 63.0);
}

// The mask level at screen pixel (x, l) of layer `layer`; 0 off the screen.
fn mask_level(x: i32, l: i32, layer: i32) -> u32 {
    if (layer < 0 || x < 0 || x >= SCREEN_W || l < 0 || l >= SCREEN_H) {
        return 0u;
    }
    return textureLoad(masks, vec2<i32>(x, l), layer, 0).r;
}

// Classic (spec §4.6): integer maths on the reference's rules.
fn classic(r: vec2<f32>) -> vec3<f32> {
    let x = i32(floor(r.x + TIE_BIAS));
    let l = i32(floor(r.y / 0.6 + 50.0 + TIE_BIAS));
    let phase = u.state.x;
    if (phase == 1) {
        // Cards: ⌊T·a/64⌋, a already 64 - a6 while fading out.
        let level = mask_level(x, l, u.state.y);
        if (level == 0u) {
            return vec3<f32>(0.0);
        }
        let v = u32(text_level(level) * u.state.z / 64);
        return decode6(vec3<u32>(v));
    }
    if (phase != 2) {
        return vec3<f32>(0.0);
    }
    let row = i32(floor(r.y / 1.2 + TIE_BIAS));
    let index = landscape_classic_index(x + u.land.x, row);
    if (row < 0 || row >= 150) {
        return vec3<f32>(0.0);
    }
    // The picture's fade, ⌊P·k/128⌋.
    let p = landscape_palette(index) * u32(u.land.y) / 128u;
    var level = 0u;
    if (l >= BAND_TOP && l < BAND_BOTTOM) {
        level = mask_level(x, l, u.state.y);
    }
    if (level == 0u) {
        return decode6(p);
    }
    // palette2's q = ⌊(T·63 + P·(63 − T))/64⌋, then P + ⌊4·(q − P)·j/256⌋: an
    // arithmetic shift floors the possibly negative numerator.
    let t = text_level(level);
    let pi = vec3<i32>(p);
    let q = (t * 63 + pi * (63 - t)) / 64;
    let v = pi + ((4 * (q - pi) * u.land.z) >> vec3<u32>(8u));
    return decode6(vec3<u32>(max(v, vec3<i32>(0))));
}

// Smooth (spec §4.7), in display units: a card is α·f; the landscape is the canvas at
// (u + o, v/1.2), encoded and faded, with the text over it as the screen blend
// e + α·f_t·(1 − e) (palette2's T + P·(1 − T/63) in reals); then decoded.
fn smooth_frag(r: vec2<f32>, px: vec2<i32>) -> vec3<f32> {
    let phase = u.state.x;
    var alpha = 0.0;
    if (u.state.w == 1) {
        alpha = textureLoad(coverage, px, 0).r;
    }
    if (phase == 1) {
        return srgb_decode(vec3<f32>(alpha * u.sm.w));
    }
    if (phase != 2) {
        return vec3<f32>(0.0);
    }
    // The view's centre, u = 160, is panorama column 160 + o.
    let lin = landscape_smooth(r.x + u.sm.x, r.y / 1.2, u.misc.z, 160.0 + u.sm.x);
    let e = srgb_encode(lin) * u.sm.y;
    return srgb_decode(e + alpha * u.sm.z * (1.0 - e));
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let size = u.misc.xy;
    let ndc = vec2<f32>(frag.x / size.x * 2.0 - 1.0, 1.0 - frag.y / size.y * 2.0);
    let r = (ndc - u.xform.zw) / u.xform.xy;
    if (u.misc.w < 0.5) {
        return vec4<f32>(classic(r), 1.0);
    }
    return vec4<f32>(smooth_frag(r, vec2<i32>(frag.xy)), 1.0);
}
