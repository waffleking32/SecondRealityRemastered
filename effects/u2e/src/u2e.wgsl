// U2E's own passes (spec §4.8); the objects are visu's `visu.wgsl`. `srgb_decode` comes from
// srr-gpu's `srgb.wgsl`, prepended by `srr_gpu::srgb::with_wgsl`.
//
// 1. The intro (ticks < 282): full screen, the column u in [68, 253) at full height in
//    `misc.z`, the sides in `misc.w`, 6-bit display units (spec §4.2). Classic tests the pixel
//    centre. Smooth lays the column out in the frame's strip layout (`strip`): in a portrait
//    frame it is a band across the frame.
// 2. Smooth's world (spec §4.6, ruling U6): full screen, the view ray from the pixel through the
//    inverse of the §4.1 projection and the camera; the road plane at world z = -152 with depth
//    512 / Z_cam, and the night sky with depth 0. Smooth's fade is min(63, c + 4n) on every
//    colour, with no rotation (spec §4.7); the objects take the same add.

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
    // Smooth's intro, in the frame's strip layout (srr-core's `StripLayout`): the layout's
    // reference u to NDC x, ndc = u * x + y; z: 1 = the layout is the frame on its side, shown
    // a quarter turn clockwise, so u runs down the output.
    strip: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;

// The original's window starts at row 25; a row is 1.2 square units.
const TOP_ROW: f32 = 25.0;
const ROW: f32 = 1.2;
const NEAR: f32 = 512.0;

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
// linear light. The column stands in the frame's strip layout (review round 3): the output
// itself, or for a portrait frame the frame on its side, turned a quarter turn clockwise
// (`StripLayout::place`), where the layout's x is the output's y: a band across the frame, the
// layout's left side at the top.
@fragment
fn fs_intro_smooth(in: FullOut) -> @location(0) vec4<f32> {
    let turned = params.strip.z > 0.5;
    // The pixel's position along the layout's x, and the layout's width, in pixels.
    let x = select(in.pos.x, in.pos.y, turned);
    let width = select(params.size.x, params.size.y, turned);
    let u0 = ((x - 0.5) / width * 2.0 - 1.0 - params.strip.y) / params.strip.x;
    let u1 = ((x + 0.5) / width * 2.0 - 1.0 - params.strip.y) / params.strip.x;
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
