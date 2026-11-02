// GLENZ's two passes (spec §4.6). `srgb_decode` comes from srr-gpu's `srgb.wgsl`, prepended by
// `srr_gpu::srgb::with_wgsl`.
//
// 1. Coverage: the solids' 48 triangles, projected on the CPU, drawn with no culling and additive
//    blending into an `Rgba16Float` coverage texture (4 samples in smooth, 1 in classic):
//    R = the first solid's front face + 1; G, B, A count the triangles toggling bits 2, 0, 1 of
//    the palette index (the original's XOR, `NEW.ASM` `fillmacro`).
// 2. Composite: per sample, the background index (the wipe, or the plate with its erase), then
//    `j = (G&1)<<2 | (A&1)<<1 | (B&1) | bg`, the 6-bit colour (a face's group
//    `min(63, base + backpal[j]/4)`, else `pal[j]`), `/63`, the sRGB decode, and the average.

struct Params {
    // Output pixel to reference units (x, 1.2·row): `ref = px · k + c`, as (kx, ky, cx, cy).
    to_ref: vec4<f32>,
    // (phase: 0 black, 1 wipe, 2 plate and main; classic: 0 or 1; -; -).
    misc: vec4<f32>,
    // The wipe: (top band's end, bottom band's start) in 400-line rows, grey in 6-bit units.
    wipe: vec4<f32>,
    // (y1, y2) of the plate's band in 200-line rows, the erase row, the groups' fade.
    plate: vec4<f32>,
    pal: array<vec4<f32>, 16>,
    backpal: array<vec4<f32>, 16>,
    base: array<vec4<f32>, 24>,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var fc: texture_2d<u32>;
@group(0) @binding(2) var coverage_ms: texture_multisampled_2d<f32>;
@group(0) @binding(3) var coverage_1: texture_2d<f32>;

// ---------------------------------------------------------------------------------------------
// Coverage

struct CoverageOut {
    @builtin(position) pos: vec4<f32>,
    // (solid, face).
    @location(0) @interpolate(flat) ids: vec2<u32>,
}

@vertex
fn vs_coverage(@location(0) p: vec2<f32>, @location(1) ids: vec2<u32>) -> CoverageOut {
    return CoverageOut(vec4<f32>(p, 0.0, 1.0), ids);
}

@fragment
fn fs_coverage(in: CoverageOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let face = in.ids.y;
    if in.ids.x == 0u {
        // The first solid (`epolys`, words 0x4002 + 2·face): a front face names its group; a
        // back face whose word has bit 1 set ORs 4.
        let word = 0x4002u + 2u * face;
        if front {
            return vec4<f32>(f32(face + 1u), 0.0, 0.0, 0.0);
        }
        return vec4<f32>(0.0, f32((word >> 1u) & 1u), 0.0, 0.0);
    }
    // The second solid (`epolysb`, 0x4004 and 0x4002 alternating): a front face XORs
    // `(word >> 1) & 1`, a back face its low byte, 2 or 4.
    let word = select(0x4002u, 0x4004u, face % 2u == 0u);
    if front {
        return vec4<f32>(0.0, 0.0, f32((word >> 1u) & 1u), 0.0);
    }
    let low = word & 0xffu;
    return vec4<f32>(0.0, select(0.0, 1.0, low == 4u), 0.0, select(0.0, 1.0, low == 2u));
}

// ---------------------------------------------------------------------------------------------
// Composite

@vertex
fn vs_composite(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the viewport.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn classic() -> bool {
    return params.misc.y > 0.5;
}

// `plate::procedural_index`: smooth's analytic perspective checkerboard fitted to FC.UH, at
// picture column x and picture row p.
fn procedural_index(x: f32, p: f32) -> u32 {
    let top = 1.0;
    let front = 100.0;
    let horizon = -140.0;
    if p < top || p >= 108.0 {
        return 0u;
    }
    let depth = p - horizon;
    let half_width = 160.0 * depth / (front - horizon);
    let across = (x - 160.0) / half_width;
    if abs(across) >= 1.0 {
        return 0u;
    }
    if p >= front + 1.0 {
        return 12u;
    }
    let u = 10.0 / 2.0 * (1.0 + across) - 0.14;
    let near = 1.0 / (top - horizon);
    let far = 1.0 / (front - horizon);
    let v = 6.0 * (near - 1.0 / depth) / (near - far);
    let s = i32(floor(u)) + i32(floor(v));
    if ((s % 2) + 2) % 2 == 1 {
        return 6u;
    }
    return 2u;
}

// The plate's index at reference point r (spec §4.3), with the erase (§4.5).
fn plate_index(r: vec2<f32>) -> u32 {
    let row = r.y / 1.2;
    let erase = params.plate.z;
    if classic() {
        // The original's integer rows and columns: `fcrow[c/256]`, `c += 25600/(y2 − y1)`, then
        // `fcrow2`'s rows 100–107 at 1:1.
        let ri = i32(floor(row));
        let xi = i32(floor(r.x));
        if f32(ri) >= 150.0 && f32(ri) < erase {
            return 0u;
        }
        if xi < 0 || xi >= 320 {
            return 0u;
        }
        let y1 = i32(params.plate.x);
        let y2 = i32(params.plate.y);
        var p = -1;
        if ri >= y1 && ri < y2 {
            p = (ri - y1) * (25600 / (y2 - y1)) / 256;
        } else if ri >= y2 && ri < y2 + 8 {
            p = 100 + ri - y2;
        }
        if p < 0 {
            return 0u;
        }
        return textureLoad(fc, vec2<i32>(xi, p), 0).r;
    }
    if row >= 150.0 && row < erase {
        return 0u;
    }
    let y1 = params.plate.x;
    let y2 = params.plate.y;
    var p = -1.0;
    if row >= y1 && row < y2 {
        p = 100.0 * (row - y1) / (y2 - y1);
    } else if row >= y2 && row < y2 + 8.0 {
        p = 100.0 + row - y2;
    }
    return procedural_index(r.x, p);
}

// The 6-bit colour of the wipe at reference point r (spec §4.1, §4.2): the grey field between
// the edge-anchored black bands.
fn wipe_colour(r: vec2<f32>) -> vec3<f32> {
    var row = r.y / 0.6;
    if classic() {
        row = floor(row);
    }
    if row < params.wipe.x || row >= params.wipe.y {
        return vec3<f32>(0.0);
    }
    return vec3<f32>(params.wipe.z);
}

// The 6-bit colour of one sample: coverage `cov` over background index `bg`.
fn model_colour(cov: vec4<f32>, bg: u32) -> vec3<f32> {
    let n = vec4<u32>(round(cov));
    let j = ((n.g & 1u) << 2u) | ((n.a & 1u) << 1u) | (n.b & 1u) | bg;
    let face = n.r;
    if face > 0u {
        var tint = params.backpal[j].rgb / 4.0;
        if classic() {
            tint = floor(tint);
        }
        let group = min(vec3<f32>(63.0), params.base[face - 1u].rgb + tint);
        return group * params.plate.w;
    }
    return params.pal[j].rgb;
}

// The linear colour of the sample at output position `px` with coverage `cov`.
fn sample_colour(px: vec2<f32>, cov: vec4<f32>) -> vec3<f32> {
    let r = px * params.to_ref.xy + params.to_ref.zw;
    let phase = u32(params.misc.x);
    var c = vec3<f32>(0.0);
    if phase == 1u {
        c = wipe_colour(r);
    } else if phase == 2u {
        c = model_colour(cov, plate_index(r));
    }
    return srgb_decode(c / 63.0);
}

// The standard 4× sample positions, in sixteenths of a pixel from its centre.
const OFFSETS: array<vec2<f32>, 4> = array<vec2<f32>, 4>(
    vec2<f32>(-2.0, -6.0),
    vec2<f32>(6.0, -2.0),
    vec2<f32>(-6.0, 2.0),
    vec2<f32>(2.0, 6.0),
);

@fragment
fn fs_composite_ms(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(pos.xy);
    let centre = floor(pos.xy) + 0.5;
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let cov = textureLoad(coverage_ms, p, i);
        sum += sample_colour(centre + OFFSETS[i] / 16.0, cov);
    }
    return vec4<f32>(sum / 4.0, 1.0);
}

@fragment
fn fs_composite_1(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(pos.xy);
    let cov = textureLoad(coverage_1, p, 0);
    return vec4<f32>(sample_colour(floor(pos.xy) + 0.5, cov), 1.0);
}
