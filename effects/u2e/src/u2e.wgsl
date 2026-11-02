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
// 3. Smooth's world (spec §4.6, ruling U6): full screen, the view ray from the pixel through the
//    inverse of the §4.1 projection and the camera; the road plane at world z = -152 with depth
//    512 / Z_cam, and the night sky with depth 0.
// 4. Smooth's objects: the same projection with reversed-Z depth 512 / Z, nudged by the coplanar
//    layer; the original's light in float (per pixel for Gouraud faces) reading the material ramp
//    between neighbouring entries. Smooth's fade is min(63, c + 4n) on every colour, with no
//    rotation (spec §4.7).

struct Params {
    // Reference (u, v) to NDC: ndc = (u, v) * xy + zw.
    xform: vec4<f32>,
    // (mul_x, mul_y, add_x + dx, add_y + dy): x' = mul_x X / Z + add_x, likewise y'.
    proj: vec4<f32>,
    // (-, fade step n, intro column, intro sides).
    misc: vec4<f32>,
    // (target width, target height, -, -).
    size: vec4<f32>,
    // The camera's world-to-camera rotation rows in xyz, its world position in the w's.
    cam0: vec4<f32>,
    cam1: vec4<f32>,
    cam2: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;
// The main palette, 6-bit units in rgb.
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

// Smooth's world, 6-bit display units (spec §4.6, ruling U6).
// The road plane's world height, just under the lowest wheel (Car02's local z -150, r0 z >= 1).
const ROAD_Z: f32 = -152.0;
const ROAD: vec3<f32> = vec3<f32>(5.0, 5.0, 7.0);
const HORIZON: vec3<f32> = vec3<f32>(6.0, 8.0, 12.0);
// The road hazes linearly to the horizon colour over these view distances.
const HAZE_NEAR: f32 = 20000.0;
const HAZE_FAR: f32 = 200000.0;
// The sky is black from this elevation up (30 degrees).
const SKY_TOP: f32 = 0.5235988;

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

// Smooth: the column fades in and its edges are exact coverage of the pixel's width, blended in
// linear light.
@fragment
fn fs_intro_smooth(in: FullOut) -> @location(0) vec4<f32> {
    let u0 = ((in.pos.x - 0.5) / params.size.x * 2.0 - 1.0 - params.xform.z) / params.xform.x;
    let u1 = ((in.pos.x + 0.5) / params.size.x * 2.0 - 1.0 - params.xform.z) / params.xform.x;
    let cover = clamp((min(u1, 253.0) - max(u0, 68.0)) / (u1 - u0), 0.0, 1.0);
    let column = decode6(vec3<f32>(params.misc.z));
    let sides = decode6(vec3<f32>(params.misc.w));
    return mix(sides, column, cover);
}

// Smooth's fade: every colour, in display units, with continuous n (spec §4.7).
fn fade6(c: vec3<f32>) -> vec3<f32> {
    return min(vec3<f32>(63.0), c + 4.0 * params.misc.y);
}

// ---------------------------------------------------------------------------------------------
// Smooth's world

struct WorldOut {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn fs_world(in: FullOut) -> WorldOut {
    // The pixel centre in reference (u, v), then back through §4.1 to the camera-space ray
    // (X/Z, Y/Z, 1).
    let ndc = vec2<f32>(in.pos.x / params.size.x * 2.0 - 1.0, 1.0 - in.pos.y / params.size.y * 2.0);
    let u = (ndc.x - params.xform.z) / params.xform.x;
    let v = (ndc.y - params.xform.w) / params.xform.y;
    let dx = (u - params.proj.z) / params.proj.x;
    let dy = (v / ROW + TOP_ROW - params.proj.w) / params.proj.y;
    // World = R^T camera.
    let ray = dx * params.cam0.xyz + dy * params.cam1.xyz + params.cam2.xyz;
    let eye = vec3<f32>(params.cam0.w, params.cam1.w, params.cam2.w);

    var out: WorldOut;
    var c: vec3<f32>;
    if ray.z < 0.0 && eye.z > ROAD_Z {
        // The ray's camera Z grows by 1 per unit of t, so t is Z_cam at the road.
        let z = (ROAD_Z - eye.z) / ray.z;
        let haze = clamp((z * length(ray) - HAZE_NEAR) / (HAZE_FAR - HAZE_NEAR), 0.0, 1.0);
        c = mix(ROAD, HORIZON, haze);
        out.depth = min(NEAR / z, 1.0);
    } else {
        let elevation = asin(clamp(ray.z / length(ray), -1.0, 1.0));
        c = mix(HORIZON, vec3<f32>(0.0), clamp(elevation / SKY_TOP, 0.0, 1.0));
        out.depth = 0.0;
    }
    out.colour = decode6(fade6(c));
    return out;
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
    return decode6(dac(index));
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
    return decode6(fade6(mix(a, b, s - i0)));
}
