// Linear float target -> display: clamp, sRGB encode, optional 4x4 ordered dither of
// +-0.5/255 in encoded space. The output is decoded back to linear when the destination
// format is sRGB (the hardware re-encodes it), so both kinds of destination match.

override DITHER: bool = false;
override OUT_SRGB: bool = true;

@group(0) @binding(0) var src: texture_2d<f32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the viewport.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    let lo = c * 12.92;
    let hi = 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055;
    return select(hi, lo, c <= vec3<f32>(0.0031308));
}

fn decode(s: vec3<f32>) -> vec3<f32> {
    let lo = s / 12.92;
    let hi = pow((s + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, s <= vec3<f32>(0.04045));
}

const BAYER: array<u32, 16> = array<u32, 16>(
    0u, 8u, 2u, 10u,
    12u, 4u, 14u, 6u,
    3u, 11u, 1u, 9u,
    15u, 7u, 13u, 5u,
);

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let dims = vec2<i32>(textureDimensions(src));
    let p = clamp(vec2<i32>(pos.xy), vec2<i32>(0), dims - 1);
    let c = textureLoad(src, p, 0);
    let lin = clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let a = clamp(c.a, 0.0, 1.0);
    if OUT_SRGB && !DITHER {
        // The destination encodes; a decode/encode round trip here would only lose precision.
        return vec4<f32>(lin, a);
    }
    var s = encode(lin);
    if DITHER {
        let b = BAYER[(u32(p.y) & 3u) * 4u + (u32(p.x) & 3u)];
        s = clamp(s + (f32(b) / 15.0 - 0.5) / 255.0, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    if OUT_SRGB {
        return vec4<f32>(decode(s), a);
    }
    return vec4<f32>(s, a);
}
