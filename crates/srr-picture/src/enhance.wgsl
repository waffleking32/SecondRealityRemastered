// The picture enhancer's passes (spec §3). Pass 1 classifies and de-bands at the picture's size,
// pass 2 upscales, the down pass builds the mip chain. Needs srgb_decode prepended.
//
// Edge rule after Hyllian's xBR-lv2, MIT, Copyright (C) 2011-2022 Hyllian

override T_LO: f32;
override T_HI: f32;
override SIGMA_C: f32;
override SIGMA_S: f32;
override LV2_COEFFICIENT: f32;

struct Params {
    size: vec2<u32>,
    scale: u32,
    mask_kind: u32,
    mask_arg: u32,
    cutout: u32,
    _pad: vec2<u32>,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<uniform> pal: array<vec4<f32>, 256>; // 6-bit units
@group(0) @binding(2) var index_tex: texture_2d<u32>;

@group(1) @binding(0) var s_tex: texture_2d<f32>; // S (pass 2 only)
@group(1) @binding(1) var e_tex: texture_2d<f32>; // E
@group(1) @binding(2) var lin_clamp: sampler;

// Shares (0, 0) with `p`: no entry point uses both.
@group(0) @binding(0) var down_src: texture_2d<f32>;

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

fn clamp_tap(t: vec2<i32>) -> vec2<i32> {
    return clamp(t, vec2<i32>(0), vec2<i32>(p.size) - 1);
}

fn index_at(t: vec2<i32>) -> vec2<u32> {
    return textureLoad(index_tex, clamp_tap(t), 0).rg;
}

// 1 where the picture covers the texel, 0 where it is cut out.
fn mask_at(t: vec2<i32>) -> f32 {
    let texel = index_at(t);
    switch p.mask_kind {
        case 1u: { return select(0.0, 1.0, texel.g != 0u); }
        case 2u: { return select(0.0, 1.0, texel.r >= p.mask_arg); }
        case 3u: { return select(0.0, 1.0, texel.r != p.mask_arg); }
        default: { return 1.0; }
    }
}

// (palette colour in encoded space, mask)
fn encoded_at(t: vec2<i32>) -> vec4<f32> {
    return vec4<f32>(pal[index_at(t).r].rgb / 63.0, mask_at(t));
}

// (linear colour, premultiplied by the mask when cutting out; mask)
fn linear_at(t: vec2<i32>) -> vec4<f32> {
    let e = encoded_at(t);
    let k = select(1.0, e.a, p.cutout != 0u);
    return vec4<f32>(srgb_decode(e.rgb) * k, e.a);
}

fn dist(a: vec4<f32>, b: vec4<f32>) -> f32 {
    let d = abs(a - b);
    return 0.299 * d.r + 0.587 * d.g + 0.114 * d.b + d.a;
}

struct Out {
    @location(0) s: vec4<f32>,
    @location(1) e: f32,
}

// Pass 1 (spec §3.2): S the de-banded colour, E the edge-ness.
@fragment
fn fs_classify(@builtin(position) f: vec4<f32>) -> Out {
    let c = vec2<i32>(f.xy);
    let centre = encoded_at(c);

    var sum = vec4<f32>(0.0);
    var wsum = 0.0;
    var edge = 0.0;
    for (var j = -2; j <= 2; j++) {
        for (var i = -2; i <= 2; i++) {
            let t = c + vec2<i32>(i, j);
            let d = dist(centre, encoded_at(t));
            let r2 = f32(i * i + j * j);
            let k = d / SIGMA_C;
            let w = exp(-(k * k)) * exp(-r2 / (2.0 * SIGMA_S * SIGMA_S));
            sum += linear_at(t) * w;
            wsum += w;
            if abs(i) <= 1 && abs(j) <= 1 && (i != 0 || j != 0) {
                edge = max(edge, d);
            }
        }
    }
    var o: Out;
    o.s = sum / wsum;
    o.e = smoothstep(T_LO, T_HI, edge);
    return o;
}

// Pass 2: placeholder, nearest S (replaced by the real upscale).
@fragment
fn fs_upscale(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    return textureLoad(s_tex, vec2<i32>(f.xy) / i32(p.scale), 0);
}

// The source range [lo, hi) of one axis's destination texel i: 2i and 2i+1, and on an odd size the
// last texel also takes the edge texel (as mips::taps on the CPU).
fn taps(i: i32, n: i32) -> vec2<i32> {
    if n == 1 {
        return vec2<i32>(0, 1);
    }
    let last = n / 2 - 1;
    let extra = select(2, 3, i == last && (n % 2) == 1);
    return vec2<i32>(2 * i, 2 * i + extra);
}

// The levels below: a 2×2 box of the level above, folding the odd edge in (the same construction
// as mips::mip_chain, so GPU and CPU chains agree).
@fragment
fn fs_down(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let n = vec2<i32>(textureDimensions(down_src, 0));
    let d = vec2<i32>(frag.xy);
    let tx = taps(d.x, n.x);
    let ty = taps(d.y, n.y);
    var sum = vec4<f32>(0.0);
    for (var y = ty.x; y < ty.y; y++) {
        for (var x = tx.x; x < tx.y; x++) {
            sum += textureLoad(down_src, vec2<i32>(x, y), 0);
        }
    }
    return sum / f32((tx.y - tx.x) * (ty.y - ty.x));
}
