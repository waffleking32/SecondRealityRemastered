// The picture enhancer's passes (spec §3). Pass 1 classifies and de-bands at the picture's size,
// pass 2 upscales, the down pass builds the mip chain. At scale 1 the one pass is fs_decode, the
// picture as it is (sharp-pixels spec §3.1). Needs srgb_decode prepended.
//
// The edge rule is a translation of the algorithm of Hyllian's xBR-lv2 shader, whose licence is:
//
// Copyright (C) 2011-2022 Hyllian - sergiogdb@gmail.com
//
// Permission is hereby granted, free of charge, to any person obtaining a
// copy of this software and associated documentation files (the
// "Software"), to deal in the Software without restriction, including
// without limitation the rights to use, copy, modify, merge, publish,
// distribute, sublicense, and/or sell copies of the Software, and to permit
// persons to whom the Software is furnished to do so, subject to the
// following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL
// THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
// FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
// DEALINGS IN THE SOFTWARE.

override T_LO: f32;
override T_HI: f32;
override SIGMA_C: f32;
override SIGMA_S: f32;
override LV2_COEFFICIENT: f32;
override N_BAND: f32;
override N_TEXTURE: f32;
override N_RADIUS: i32; // 1 = 3×3, 2 = 5×5, 3 = 7×7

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

// Scale 1 (sharp-pixels spec §3.1): the picture as it is. Each texel is its palette colour in
// linear light (times the mask when cutting out); alpha is the mask.
@fragment
fn fs_decode(@builtin(position) f: vec4<f32>) -> @location(0) vec4<f32> {
    return linear_at(vec2<i32>(f.xy));
}

fn dist(a: vec4<f32>, b: vec4<f32>) -> f32 {
    let d = abs(a - b);
    return 0.299 * d.r + 0.587 * d.g + 0.114 * d.b + d.a;
}

struct Out {
    @location(0) s: vec4<f32>,
    @location(1) e: f32,
}

// Pass 1 (spec §3.2, A10): S the de-banded colour, E the edge-ness. The bilateral mean only shows
// where the (2·N_RADIUS+1)² window around the pixel holds at most N_BAND distinct palette entries (a band step or a
// dither checker); from N_TEXTURE entries up (fine texture) S is the pixel's own colour.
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
    // Distinct palette entries (index and mask flag) in the window.
    var seen: array<vec2<u32>, 49>;
    var n = 0;
    for (var j = -3; j <= 3; j++) {
        for (var i = -3; i <= 3; i++) {
            if max(abs(i), abs(j)) > N_RADIUS {
                continue;
            }
            let v = index_at(c + vec2<i32>(i, j));
            var fresh = true;
            for (var q = 0; q < n; q++) {
                if all(seen[q] == v) {
                    fresh = false;
                }
            }
            if fresh {
                seen[n] = v;
                n++;
            }
        }
    }
    let k = 1.0 - smoothstep(N_BAND, N_TEXTURE, f32(n));
    var o: Out;
    o.s = mix(linear_at(c), sum / wsum, k);
    o.e = smoothstep(T_LO, T_HI, edge);
    return o;
}

// Catmull-Rom weights of taps -1, 0, 1, 2 at fraction t.
fn catmull_rom(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return 0.5 * vec4<f32>(
        -t3 + 2.0 * t2 - t,
        3.0 * t3 - 5.0 * t2 + 2.0,
        -3.0 * t3 + 4.0 * t2 + t,
        t3 - t2,
    );
}

// The smooth candidate: Catmull-Rom of S at picture position `pos` (texel centres at k + 0.5),
// clamped per channel to the 2×2 nearest taps so it cannot ring (ruling SR1, as LOGOS' `filtered`).
fn smooth_at(pos: vec2<f32>) -> vec4<f32> {
    let q = pos - 0.5;
    let base = floor(q);
    let wx = catmull_rom(q.x - base.x);
    let wy = catmull_rom(q.y - base.y);
    let b = vec2<i32>(base);
    var sum = vec4<f32>(0.0);
    var lo = vec4<f32>(1.0e9);
    var hi = vec4<f32>(-1.0e9);
    for (var j = 0; j < 4; j++) {
        var row = vec4<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            let s = textureLoad(s_tex, clamp_tap(b + vec2<i32>(i - 1, j - 1)), 0);
            row += wx[i] * s;
            if (i == 1 || i == 2) && (j == 1 || j == 2) {
                lo = min(lo, s);
                hi = max(hi, s);
            }
        }
        sum += wy[j] * row;
    }
    return clamp(sum, lo, hi);
}

// xBR's colour tests on encoded colours: equal within T_LO, and exactly different.
fn eq(a: vec4<f32>, b: vec4<f32>) -> f32 {
    return select(0.0, 1.0, dist(a, b) <= T_LO);
}

fn neq(a: vec4<f32>, b: vec4<f32>) -> f32 {
    return 1.0 - eq(a, b);
}

fn differ(a: vec4<f32>, b: vec4<f32>) -> f32 {
    return select(0.0, 1.0, any(a != b));
}

// The 5×5 neighbourhood that the bottom-right corner of the centre texel E and its two neighbouring
// corners read, mirrored so the corner in question is the bottom-right one (Hyllian's names):
//
//           B1 C1
//         A  B  C C4
//     D0  D  E  F F4
//     G0  G  H  I I4
//        G5 H5 I5
struct Hood {
    b1: vec4<f32>, c1: vec4<f32>,
    a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, c4: vec4<f32>,
    d0: vec4<f32>, d: vec4<f32>, e: vec4<f32>, f: vec4<f32>, f4: vec4<f32>,
    g0: vec4<f32>, g: vec4<f32>, h: vec4<f32>, i: vec4<f32>, i4: vec4<f32>,
    g5: vec4<f32>, h5: vec4<f32>, i5: vec4<f32>,
}

// Encoded colours (with mask) around source texel `c`, mirrored by `flip` (±1 per axis).
fn hood_at(c: vec2<i32>, flip: vec2<i32>) -> Hood {
    var n: Hood;
    n.b1 = encoded_at(c + vec2<i32>(0, -2) * flip);
    n.c1 = encoded_at(c + vec2<i32>(1, -2) * flip);
    n.a = encoded_at(c + vec2<i32>(-1, -1) * flip);
    n.b = encoded_at(c + vec2<i32>(0, -1) * flip);
    n.c = encoded_at(c + vec2<i32>(1, -1) * flip);
    n.c4 = encoded_at(c + vec2<i32>(2, -1) * flip);
    n.d0 = encoded_at(c + vec2<i32>(-2, 0) * flip);
    n.d = encoded_at(c + vec2<i32>(-1, 0) * flip);
    n.e = encoded_at(c);
    n.f = encoded_at(c + vec2<i32>(1, 0) * flip);
    n.f4 = encoded_at(c + vec2<i32>(2, 0) * flip);
    n.g0 = encoded_at(c + vec2<i32>(-2, 1) * flip);
    n.g = encoded_at(c + vec2<i32>(-1, 1) * flip);
    n.h = encoded_at(c + vec2<i32>(0, 1) * flip);
    n.i = encoded_at(c + vec2<i32>(1, 1) * flip);
    n.i4 = encoded_at(c + vec2<i32>(2, 1) * flip);
    n.g5 = encoded_at(c + vec2<i32>(-1, 2) * flip);
    n.h5 = encoded_at(c + vec2<i32>(0, 2) * flip);
    n.i5 = encoded_at(c + vec2<i32>(1, 2) * flip);
    return n;
}

// xBR's dominant-diagonal test for the corner between f and h (e the centre, i the diagonal
// across that corner, c and g the other two diagonals, b and d the far sides, h5 f4 i5 i4 the
// level-2 ring): (wd1, wd2), the weighted distances across and along the e-i diagonal. An edge
// crosses that diagonal, cutting the corner, where wd1 < wd2.
fn corner_cut(
    e: vec4<f32>, f: vec4<f32>, h: vec4<f32>, i: vec4<f32>,
    c: vec4<f32>, g: vec4<f32>, b: vec4<f32>, d: vec4<f32>,
    h5: vec4<f32>, f4: vec4<f32>, i5: vec4<f32>, i4: vec4<f32>,
) -> vec2<f32> {
    let wd1 = dist(e, c) + dist(e, g) + dist(i, h5) + dist(i, f4) + 4.0 * dist(h, f);
    let wd2 = dist(h, d) + dist(h, i5) + dist(f, i4) + dist(f, b) + 4.0 * dist(e, i);
    return vec2<f32>(wd1, wd2);
}

// The edge candidate after Hyllian's xBR-lv2 (blending on, corner rule C), for the bottom-right
// corner of n.e; `fp` is the position in the texel, `aa` the anti-aliasing width (2 output pixels
// in texel units, as the reference). Returns how much of the side neighbour's colour fills in.
fn xbr_corner(n: Hood, fp: vec2<f32>, aa: f32) -> f32 {
    // This corner (bottom-right) and its two neighbours (top-right, bottom-left), as wd1/wd2.
    let w = corner_cut(n.e, n.f, n.h, n.i, n.c, n.g, n.b, n.d, n.h5, n.f4, n.i5, n.i4);
    let w_tr = corner_cut(n.e, n.b, n.f, n.c, n.a, n.i, n.d, n.h, n.f4, n.b1, n.c4, n.c1);
    let w_bl = corner_cut(n.e, n.h, n.d, n.g, n.i, n.a, n.f, n.b, n.d0, n.h5, n.g0, n.g5);

    let irlv0 = differ(n.e, n.f) * differ(n.e, n.h);
    let irlv1 = saturate(irlv0 * (
        neq(n.f, n.b) * neq(n.f, n.c) + neq(n.h, n.d) * neq(n.h, n.g)
        + eq(n.e, n.i) * (neq(n.f, n.f4) * neq(n.f, n.i4) + neq(n.h, n.h5) * neq(n.h, n.i5))
        + eq(n.e, n.g) + eq(n.e, n.c)));
    let irlv2l = differ(n.e, n.g) * differ(n.d, n.g);
    let irlv2u = differ(n.e, n.c) * differ(n.b, n.c);

    let edri = step(w.x, w.y) * irlv0;
    let edri_tr = step(w_tr.x, w_tr.y) * differ(n.e, n.b) * differ(n.e, n.f);
    let edri_bl = step(w_bl.x, w_bl.y) * differ(n.e, n.h) * differ(n.e, n.d);
    let edr = select(0.0, 1.0, w.x < w.y) * irlv1 * (1.0 - edri_tr * edri_bl);
    let d_fg = dist(n.f, n.g);
    let d_hc = dist(n.h, n.c);
    let edr_l = step(LV2_COEFFICIENT * d_fg, d_hc) * irlv2l * edr * (1.0 - edri_tr) * eq(n.e, n.c);
    let edr_u = step(LV2_COEFFICIENT * d_hc, d_fg) * irlv2u * edr * (1.0 - edri_bl) * eq(n.e, n.g);

    // The three lines through the corner: 45° (and its inner variant), shallow, steep.
    let fx = fp.y + fp.x;
    let fx_l = fp.y + 0.5 * fp.x;
    let fx_u = fp.y + 2.0 * fp.x;
    let fx45i = edri * saturate(0.5 + (fx - 1.5 - 0.25) / aa);
    let fx45 = edr * saturate(0.5 + (fx - 1.5) / aa);
    let fx30 = edr_l * saturate(0.5 + (fx_l - 1.0) / (0.5 * aa));
    let fx60 = edr_u * saturate(0.5 + (fx_u - 2.0) / aa);
    return max(max(fx30, fx60), max(fx45, fx45i));
}

// The edge candidate at position `f` in source texel `c`: the xBR rule for the corner `f` points
// at, filling with the nearer of the two side neighbours. No edge: the texel's own colour.
fn xbr_edge(c: vec2<i32>, f: vec2<f32>) -> vec4<f32> {
    let flip = select(vec2<i32>(1), vec2<i32>(-1), f < vec2<f32>(0.5));
    let fp = select(f, 1.0 - f, f < vec2<f32>(0.5));
    let n = hood_at(c, flip);
    let cover = xbr_corner(n, fp, 2.0 / f32(p.scale));
    let side = select(vec2<i32>(0, 1), vec2<i32>(1, 0), dist(n.e, n.f) <= dist(n.e, n.h));
    return mix(linear_at(c), linear_at(c + side * flip), cover);
}

// Pass 2 (spec §3.3): the smooth candidate from S and the edge candidate from the palette colours,
// blended by E at the output pixel. Each candidate is computed only where it has weight.
@fragment
fn fs_upscale(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let o = vec2<i32>(frag.xy);
    let c = o / i32(p.scale);
    let pos = (vec2<f32>(o) + 0.5) / f32(p.scale);
    let e = textureSampleLevel(e_tex, lin_clamp, pos / vec2<f32>(p.size), 0.0).r;
    var soft = vec4<f32>(0.0);
    if e < 1.0 {
        soft = smooth_at(pos);
    }
    var edge = vec4<f32>(0.0);
    if e > 0.0 {
        edge = xbr_edge(c, pos - vec2<f32>(c));
    }
    return mix(soft, edge, e);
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
