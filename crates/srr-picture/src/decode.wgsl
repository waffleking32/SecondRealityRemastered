// The decode and the mips of a picture (sharp-pixels spec §3.1). fs_decode writes level 0: each
// texel of the index picture as its palette colour in linear light. fs_down builds each level
// below from the one above. Needs srgb_decode prepended.

struct Params {
    size: vec2<u32>,
    mask_kind: u32,
    mask_arg: u32,
    cutout: u32,
}

@group(0) @binding(0) var<uniform> p: Params;
@group(0) @binding(1) var<uniform> pal: array<vec4<f32>, 256>; // 6-bit units
@group(0) @binding(2) var index_tex: texture_2d<u32>;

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

// (linear colour, premultiplied by the mask when cutting out; mask)
fn linear_at(t: vec2<i32>) -> vec4<f32> {
    let mask = mask_at(t);
    let k = select(1.0, mask, p.cutout != 0u);
    return vec4<f32>(srgb_decode(pal[index_at(t).r].rgb / 63.0) * k, mask);
}

// The picture as it is: each texel is its palette colour in linear light (times the mask when
// cutting out); alpha is the mask.
@fragment
fn fs_decode(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    return linear_at(vec2<i32>(f.xy));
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
