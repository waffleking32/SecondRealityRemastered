// U2E's own passes (spec §4.8); the objects are visu's `visu.wgsl`. `NEAR`, `TOP_ROW`, `ROW`,
// `decode6` and `add6` are among what `visu::objects::with_wgsl` prepends.
//
// 1. The intro (ticks 49–281): full screen, the column u in [68, 253) at full height in
//    `misc.z`, the sides in `misc.w`, 6-bit display units (spec §4.2). Classic tests the pixel
//    centre. Smooth lays the column out in the frame's strip layout (`strip`): in a portrait
//    frame it is a band across the frame. Over ticks 49–67 the white rectangle grows from the
//    whitened JPLOGO picture's (`picture`) to the column's in both styles (ruling U18). Before 49 the effect
//    draws JPLOGO's picture (`logos::JellyPicture`), not this.
// 2. Smooth's world (spec §4.6): full screen, the view ray from the pixel through the
//    inverse of the §4.1 projection and the camera; the road plane at world z = -152 with depth
//    512 / Z_cam, and the night sky with depth 0. Smooth's fade is min(63, c + 4n) on every
//    colour, with no rotation (spec §4.7); the objects take the same add.

struct Params {
    // Reference (u, v) to NDC: ndc = (u, v) * xy + zw.
    xform: vec4<f32>,
    // (mul_x, mul_y, add_x, add_y): x' = mul_x X / Z + add_x, likewise y'.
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
    // a quarter turn clockwise, so u runs down the output; w: the morph m, 0 (the picture's
    // rectangle) to 1 (the column).
    strip: vec4<f32>,
    // JPLOGO's settled picture in the style's framing, output pixels (x0, y0, x1, y1), y down.
    picture: vec4<f32>,
}

@group(0) @binding(0) var<uniform> params: Params;

// Smooth's world, 6-bit display units (spec §4.6).
// The road plane's world height, just under the lowest wheel (Car02's local z -150, r0 z >= 1).
const ROAD_Z: f32 = -152.0;
const ROAD: vec3<f32> = vec3<f32>(5.0, 5.0, 7.0);
const HORIZON: vec3<f32> = vec3<f32>(6.0, 8.0, 12.0);
// The road hazes linearly to the horizon colour over these view distances.
const HAZE_NEAR: f32 = 20000.0;
const HAZE_FAR: f32 = 200000.0;
// The sky is black from this elevation up (30 degrees).
const SKY_TOP: f32 = 0.5235988;

// ---------------------------------------------------------------------------------------------
// The intro

@fragment
//
// While m < 1 (ticks 49–67, whole ticks) the white is the rectangle `mix(picture, column, m)` in
// output pixels, the picture's in classic's JPLOGO framing and the upright column's at full
// height, tested at the pixel centre as the column's edges are: no anti-aliasing (ruling U18).
// From m = 1 the column is as it was.
fn fs_intro_classic(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    if params.strip.w < 1.0 {
        let e0 = (68.0 * params.xform.x + params.xform.z + 1.0) * 0.5 * params.size.x;
        let e1 = (253.0 * params.xform.x + params.xform.z + 1.0) * 0.5 * params.size.x;
        let r = mix(params.picture, vec4<f32>(e0, 0.0, e1, params.size.y), params.strip.w);
        let inside = pos.x >= r.x && pos.x < r.z && pos.y >= r.y && pos.y < r.w;
        return decode6(vec3<f32>(select(params.misc.w, params.misc.z, inside)));
    }
    let ndc_x = pos.x / params.size.x * 2.0 - 1.0;
    let u = (ndc_x - params.xform.z) / params.xform.x;
    let column = u >= 68.0 && u < 253.0;
    let c = select(params.misc.w, params.misc.z, column);
    return decode6(vec3<f32>(c));
}

// Smooth: the column fades in and its edges are exact coverage of the pixel's width, blended in
// linear light. The column stands in the frame's strip layout: the output
// itself, or for a portrait frame the frame on its side, turned a quarter turn clockwise
// (`StripLayout::place`), where the layout's x is the output's y: a band across the frame, the
// layout's left side at the top.
//
// While m < 1 (ticks 49–67) the white is a rectangle in output pixels, `mix(picture, column, m)`,
// its coverage the product of the pixel's overlap along each axis: from the whitened picture's
// rectangle to the column's (in a portrait frame, the band's). From m = 1 the column is as it
// was.
@fragment
fn fs_intro_smooth(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let turned = params.strip.z > 0.5;
    // The pixel's position along the layout's x, and the layout's width, in pixels.
    let x = select(pos.x, pos.y, turned);
    let width = select(params.size.x, params.size.y, turned);
    let column = decode6(vec3<f32>(params.misc.z));
    let sides = decode6(vec3<f32>(params.misc.w));
    if params.strip.w < 1.0 {
        // The column's edges along the layout's x, in pixels.
        let e0 = (68.0 * params.strip.x + params.strip.y + 1.0) * 0.5 * width;
        let e1 = (253.0 * params.strip.x + params.strip.y + 1.0) * 0.5 * width;
        let band = select(
            vec4<f32>(e0, 0.0, e1, params.size.y),
            vec4<f32>(0.0, e0, params.size.x, e1),
            turned,
        );
        let r = mix(params.picture, band, params.strip.w);
        let cx = clamp(min(pos.x + 0.5, r.z) - max(pos.x - 0.5, r.x), 0.0, 1.0);
        let cy = clamp(min(pos.y + 0.5, r.w) - max(pos.y - 0.5, r.y), 0.0, 1.0);
        return mix(sides, column, cx * cy);
    }
    let u0 = ((x - 0.5) / width * 2.0 - 1.0 - params.strip.y) / params.strip.x;
    let u1 = ((x + 0.5) / width * 2.0 - 1.0 - params.strip.y) / params.strip.x;
    let cover = clamp((min(u1, 253.0) - max(u0, 68.0)) / (u1 - u0), 0.0, 1.0);
    return mix(sides, column, cover);
}

// ---------------------------------------------------------------------------------------------
// Smooth's world

struct WorldOut {
    @location(0) colour: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn fs_world(@builtin(position) pos: vec4<f32>) -> WorldOut {
    // The pixel centre in reference (u, v), then back through §4.1 to the camera-space ray
    // (X/Z, Y/Z, 1).
    let ndc = vec2<f32>(pos.x / params.size.x * 2.0 - 1.0, 1.0 - pos.y / params.size.y * 2.0);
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
    // Smooth's fade, with continuous n (spec §4.7).
    out.colour = decode6(add6(c, 4.0 * params.misc.y));
    return out;
}
