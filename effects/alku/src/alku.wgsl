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

// `AlkuPass` prepends the screen's size (`ALKU_SCREEN_W`, `ALKU_SCREEN_H`), its band's first
// line (`ALKU_BAND_TOP`), a line's height in units (`ALKU_LINE_UNITS`) and the text colours
// (`ALKU_T1..3`) from `text.rs`. The band's lines: 50-349, two per band row.
const BAND_BOTTOM: i32 = ALKU_BAND_TOP + 2 * LANDSCAPE_ROWS;

// The text colours T1, T2, T3, 6-bit.
fn text_level(level: u32) -> i32 {
    return select(select(ALKU_T3, ALKU_T2, level == 2u), ALKU_T1, level == 1u);
}

// A 6-bit value per channel, displayed.
fn decode6(c: vec3<u32>) -> vec3<f32> {
    return srgb_decode(vec3<f32>(min(c, vec3<u32>(63u))) / 63.0);
}

// The mask level at screen pixel (x, l) of layer `layer`; 0 off the screen.
fn mask_level(x: i32, l: i32, layer: i32) -> u32 {
    if (layer < 0 || x < 0 || x >= ALKU_SCREEN_W || l < 0 || l >= ALKU_SCREEN_H) {
        return 0u;
    }
    return textureLoad(masks, vec2<i32>(x, l), layer, 0).r;
}

// Classic (spec §4.6): integer maths on the reference's rules.
fn classic(r: vec2<f32>) -> vec3<f32> {
    // The mask's cell, nudged off ties as the landscape's (LANDSCAPE_TIE_BIAS).
    let x = i32(floor(r.x + LANDSCAPE_TIE_BIAS));
    let l = i32(floor(r.y / ALKU_LINE_UNITS + f32(ALKU_BAND_TOP) + LANDSCAPE_TIE_BIAS));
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
    // Off the band, black with no text: the band's lines hold no mask there, except
    // where the biased row and line floors disagree at a tie.
    let row = landscape_classic_row(r.y);
    if (row < 0 || row >= LANDSCAPE_ROWS) {
        return vec3<f32>(0.0);
    }
    let index = landscape_classic_at(r.x, r.y, u.land.x);
    // The picture's fade, ⌊P·k/128⌋.
    let p = landscape_palette(index) * u32(u.land.y) / 128u;
    var level = 0u;
    if (l >= ALKU_BAND_TOP && l < BAND_BOTTOM) {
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
    let lin = landscape_view(r.x, r.y, u.sm.x, u.misc.z);
    let e = srgb_encode(lin) * u.sm.y;
    return srgb_decode(e + alpha * u.sm.z * (1.0 - e));
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let r = landscape_reference_at(frag.xy, u.misc.xy, u.xform);
    if (u.misc.w < 0.5) {
        return vec4<f32>(classic(r), 1.0);
    }
    return vec4<f32>(smooth_frag(r, vec2<i32>(frag.xy)), 1.0);
}
