// U2E's passes (spec §4.8). `srgb_decode` comes from srr-gpu's `srgb.wgsl`, prepended by
// `srr_gpu::srgb::with_wgsl`.
//
// 1. The intro (ticks < 282): full screen, the column u in [68, 253) at full height in
//    `misc.z`, the sides in `misc.w`, 6-bit display units (spec §4.2). Classic tests the pixel
//    centre.
// 2. Classic's objects: camera-space vertices projected with the original's multipliers,
//    u = x' + dx, v = 1.2 (y' + dy - 25), clip = (xform (u, v)) Z with z = Z - 512 and w = Z
//    (the near plane at Z = 512, no depth test). Flat faces read `pal[flat]`, Gouraud faces
//    `pal[floor(colour / 256)]` with the 8.8 colour interpolated in screen space. The palette is
//    classic's DAC: during the fade (n >= 1) entry j shows min(63, main[j + 1] + 4n).

struct Params {
    // Reference (u, v) to NDC: ndc = (u, v) * xy + zw.
    xform: vec4<f32>,
    // (mul_x, mul_y, add_x + dx, add_y + dy): x' = mul_x X / Z + add_x, likewise y'.
    proj: vec4<f32>,
    // (-, fade step n, intro column, intro sides).
    misc: vec4<f32>,
    // (target width, target height, -, -).
    size: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
// The main palette, 6-bit units in rgb.
@group(0) @binding(1) var<uniform> pal: array<vec4<f32>, 256>;

// The original's window starts at row 25; a row is 1.2 square units.
const TOP_ROW: f32 = 25.0;
const ROW: f32 = 1.2;
const NEAR: f32 = 512.0;
const F_GOURAUD: u32 = 0x1000u;

fn decode6(c: vec3<f32>) -> vec4<f32> {
    return vec4<f32>(srgb_decode(clamp(c / 63.0, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}

// Classic's DAC entry i at fade step n (spec §4.7).
fn dac(i: u32) -> vec3<f32> {
    let n = params.misc.y;
    if n <= 0.0 {
        return pal[i].rgb;
    }
    return min(vec3<f32>(63.0), pal[(i + 1u) & 255u].rgb + 4.0 * n);
}

// ---------------------------------------------------------------------------------------------
// The intro

struct FullOut {
    @builtin(position) pos: vec4<f32>,
}

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> FullOut {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: FullOut;
    out.pos = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

@fragment
fn fs_intro_classic(in: FullOut) -> @location(0) vec4<f32> {
    let ndc_x = in.pos.x / params.size.x * 2.0 - 1.0;
    let u = (ndc_x - params.xform.z) / params.xform.x;
    let column = u >= 68.0 && u < 253.0;
    let c = select(params.misc.w, params.misc.z, column);
    return decode6(vec3<f32>(c));
}

// ---------------------------------------------------------------------------------------------
// The objects

struct VertexIn {
    @location(0) pos: vec3<f32>,
    @location(1) colour: f32,
    @location(2) normal: vec3<f32>,
    @location(3) face: vec4<u32>,
    @location(4) flat_shade: f32,
}

struct ClassicOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(linear) colour: f32,
    @location(1) @interpolate(flat) flat_colour: f32,
    @location(2) @interpolate(flat) face: vec4<u32>,
}

// The projection of spec §4.1, kept homogeneous so that Z <= 0 needs no divide:
// clip.xy = (xform (u, v)) Z.
fn project(p: vec3<f32>) -> vec4<f32> {
    let ux = params.proj.x * p.x + params.proj.z * p.z;
    let vy = ROW * (params.proj.y * p.y + (params.proj.w - TOP_ROW) * p.z);
    let x = params.xform.x * ux + params.xform.z * p.z;
    let y = params.xform.y * vy + params.xform.w * p.z;
    return vec4<f32>(x, y, p.z - NEAR, p.z);
}

@vertex
fn vs_classic(in: VertexIn) -> ClassicOut {
    var out: ClassicOut;
    out.clip = project(in.pos);
    out.colour = in.colour;
    out.flat_colour = in.colour;
    out.face = in.face;
    return out;
}

@fragment
fn fs_classic(in: ClassicOut) -> @location(0) vec4<f32> {
    let gouraud = (in.face.z & F_GOURAUD) != 0u;
    // The spans truncate their 8.8 colour; the bias, 1e-3 of an index (0.256 in 8.8 units, i.e.
    // 0.256 of one 8.8 step), keeps a constant colour from flooring one index down through
    // interpolation error.
    let c = select(in.flat_colour, in.colour, gouraud);
    let index = u32(clamp(floor(c / 256.0 + 1.0e-3), 0.0, 255.0));
    return decode6(dac(index));
}
