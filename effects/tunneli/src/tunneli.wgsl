// TUNNELI's dot pass (spec §4.5). `srgb_decode` comes from srr-gpu's `srgb.wgsl`, prepended by
// `srr_gpu::srgb::with_wgsl`.
//
// One instance a dot, six vertices a quad, drawn far to near and blended "over" (`One`,
// `OneMinusSrcAlpha`) in linear light.
// - classic: the original pixel cell, 1 × 1.2 units, widened to one output pixel when smaller;
//   flat and opaque.
// - smooth: a round dot of radius max(size/2, 0.7 px) with one pixel of margin; analytic
//   coverage, its alpha scaled by the dot's opacity and by the area ratio when the radius was
//   raised.

struct View {
    // Reference units (x, 1.2·row) to NDC: `ndc = p · scale + offset`, where p is (x, y), or
    // (y, x) when `rotate` (portrait, a quarter turn clockwise).
    scale: vec2<f32>,
    offset: vec2<f32>,
    // (reference units per output pixel, rotate: 0 or 1, classic: 0 or 1, -).
    misc: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

struct DotOut {
    @builtin(position) pos: vec4<f32>,
    // The fragment's offset from the dot's centre, in reference units.
    @location(0) local: vec2<f32>,
    // (radius, alpha scale, grey, -).
    @location(1) @interpolate(flat) dot: vec4<f32>,
}

// The two triangles' corners, in -1..1.
fn corner(i: u32) -> vec2<f32> {
    var c = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    return c[i];
}

@vertex
fn vs_dot(
    @builtin(vertex_index) vi: u32,
    // (x, y, size, grey) and the opacity.
    @location(0) d: vec4<f32>,
    @location(1) opacity: f32,
) -> DotOut {
    let px = view.misc.x;
    let rotate = view.misc.y > 0.5;
    let classic = view.misc.z > 0.5;
    var half: vec2<f32>;
    var radius = 0.0;
    var alpha = opacity;
    if classic {
        // At least half an output pixel each way (a hair more, so a one-pixel cell can never
        // fall between two pixel centres by rounding).
        half = max(vec2<f32>(0.5, 0.6), vec2<f32>(0.5005 * px));
    } else {
        let r = d.z * 0.5;
        let floor_r = 0.7 * px;
        radius = max(r, floor_r);
        if r < floor_r {
            alpha *= (r / floor_r) * (r / floor_r);
        }
        half = vec2<f32>(radius + px);
    }
    let local = corner(vi) * half;
    let p = d.xy + local;
    let q = select(p, p.yx, rotate);
    let ndc = q * view.scale + view.offset;
    var out: DotOut;
    out.pos = vec4<f32>(ndc, 0.0, 1.0);
    out.local = local;
    out.dot = vec4<f32>(radius, alpha, d.w, 0.0);
    return out;
}

@fragment
fn fs_dot(in: DotOut) -> @location(0) vec4<f32> {
    let colour = srgb_decode(vec3<f32>(in.dot.z / 63.0));
    if view.misc.z > 0.5 {
        return vec4<f32>(colour, 1.0);
    }
    let px = view.misc.x;
    let cov = clamp((in.dot.x - length(in.local)) / px + 0.5, 0.0, 1.0) * in.dot.y;
    return vec4<f32>(colour * cov, cov);
}
