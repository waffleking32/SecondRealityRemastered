// The VISU object pass (U2E spec §4.8, U2A spec §4.8), moved from U2E's `u2e.wgsl`.
// `srgb_decode` comes from srr-gpu's `srgb.wgsl`, prepended by `srr_gpu::srgb::with_wgsl`.
//
// 1. Classic: camera-space vertices projected with the original's multipliers,
//    u = x' + dx, v = 1.2 (y' + dy - 25), clip = (xform (u, v)) Z with z = Z - 512 and w = Z
//    (the near plane at Z = 512, no depth test). Flat faces read `pal[flat]`, Gouraud faces
//    `pal[floor(colour / 256)]` with the 8.8 colour interpolated in screen space. The palette is
//    the part's DAC as it shows (U2E's fade rotation included).
// 2. Smooth: the same projection with reversed-Z depth 512 / Z, nudged by the coplanar layer;
//    the original's light in float (per pixel for Gouraud faces) reading the material ramp
//    between neighbouring entries, then min(63, c + add6) on every colour (U2E's fade).

struct ObjectParams {
    // Reference (u, v) to NDC: ndc = (u, v) * xy + zw.
    xform: vec4<f32>,
    // (mul_x, mul_y, add_x + dx, add_y + dy): x' = mul_x X / Z + add_x, likewise y'.
    proj: vec4<f32>,
    // (target width, target height, smooth's 6-bit add, -).
    misc: vec4<f32>,
    // The camera's world-to-camera rotation rows in xyz, its world position in the w's.
    cam0: vec4<f32>,
    cam1: vec4<f32>,
    cam2: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: ObjectParams;
// The palette, 6-bit units in rgb.
@group(0) @binding(1) var<uniform> pal: array<vec4<f32>, 256>;

// The original's window starts at row 25; a row is 1.2 square units.
const TOP_ROW: f32 = 25.0;
const ROW: f32 = 1.2;
const NEAR: f32 = 512.0;
const F_GOURAUD: u32 = 0x1000u;
const F_SHADE32: u32 = 0x0C00u;
// `newlight` (ADRAW.ASM:46-72) in 1.14 units, fixed in camera space.
const LIGHT: vec3<f32> = vec3<f32>(12118.0, 10603.0, 3030.0);
// One coplanar layer's depth nudge, relative.
const LAYER_NUDGE: f32 = 1.0 / 1048576.0;

fn decode6(c: vec3<f32>) -> vec4<f32> {
    return vec4<f32>(srgb_decode(clamp(c / 63.0, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}

// Smooth's add: every colour, in display units.
fn add6(c: vec3<f32>) -> vec3<f32> {
    return min(vec3<f32>(63.0), c + params.misc.z);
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
    // The spans truncate their 8.8 colour; the bias, 1e-3 of an index (0.256 in 8.8 units), keeps
    // a constant colour from flooring one index down through interpolation error.
    let c = select(in.flat_colour, in.colour, gouraud);
    let index = u32(clamp(floor(c / 256.0 + 1.0e-3), 0.0, 255.0));
    return decode6(pal[index].rgb);
}

// ---------------------------------------------------------------------------------------------
// Smooth's objects

struct SmoothOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(perspective) normal: vec3<f32>,
    @location(1) @interpolate(flat) face: vec4<u32>,
    @location(2) @interpolate(flat) flat_shade: f32,
}

@vertex
fn vs_smooth(in: VertexIn) -> SmoothOut {
    var out: SmoothOut;
    out.clip = project(in.pos);
    // Reversed Z: z_ndc = 512 / Z (1 + layer 2^-20); the near plane stays at Z = 512 (1 + ...).
    out.clip.z = NEAR * (1.0 + f32(in.face.w) * LAYER_NUDGE);
    out.normal = in.normal;
    out.face = in.face;
    out.flat_shade = in.flat_shade;
    return out;
}

// The original's light in float (spec §4.6): b = 128 + n.L / 2^21 in [0, 255], then b / 2^k,
// k = 5, 4, 3 by the shade bits, in [1, 30]; 1 with none.
fn shade(n: vec3<f32>, flags: u32) -> f32 {
    let bits = flags & F_SHADE32;
    if bits == 0u {
        return 1.0;
    }
    let b = clamp(128.0 + dot(n, LIGHT) / 2097152.0, 0.0, 255.0);
    let k = 6.0 - f32(bits >> 10u);
    return clamp(b / exp2(k), 1.0, 30.0);
}

@fragment
fn fs_smooth(in: SmoothOut) -> @location(0) vec4<f32> {
    let base = in.face.x;
    let end = f32(in.face.y);
    var s = in.flat_shade;
    if (in.face.z & F_GOURAUD) != 0u {
        s = shade(in.normal, in.face.z);
    }
    // The ramp pal[base + s], between neighbouring entries, never past base + end.
    s = clamp(s, 0.0, end);
    let i0 = floor(s);
    let i1 = min(i0 + 1.0, end);
    let a = pal[(base + u32(i0)) & 255u].rgb;
    let b = pal[(base + u32(i1)) & 255u].rgb;
    return decode6(add6(mix(a, b, s - i0)));
}
