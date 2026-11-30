// Linear float target -> display: clamp and sRGB encode. `fs` is the plain path (goldens, export,
// classic); `fs_dither` adds triangular noise of +-1 output step in encoded space before the
// destination quantises (less within a step of black and white, which stay exact). The output is
// decoded back to linear when the destination format is sRGB (the hardware re-encodes it), so
// both kinds of destination match. `srgb_encode` / `srgb_decode` come from `srgb.wgsl`.

override OUT_SRGB: bool = true;

@group(0) @binding(0) var src: texture_2d<f32>;

struct Vertex {
    @builtin(position) pos: vec4<f32>,
    // The position in `src`'s texels. The viewport is the picture's rectangle of the
    // destination, so this needs no origin: the letterbox (`Tonemap::run_at`) only moves it.
    @location(0) texel: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Vertex {
    // One triangle covering the viewport.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Vertex;
    out.pos = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    out.texel = vec2<f32>(uv.x, 1.0 - uv.y) * vec2<f32>(textureDimensions(src));
    return out;
}

// The texel under a fragment, clamped into the picture.
fn texel_of(v: Vertex) -> vec2<i32> {
    let dims = vec2<i32>(textureDimensions(src));
    return clamp(vec2<i32>(floor(v.texel)), vec2<i32>(0), dims - 1);
}

// The texel's colour and alpha, clamped to 0-1.
fn load(p: vec2<i32>) -> vec4<f32> {
    return clamp(textureLoad(src, p, 0), vec4<f32>(0.0), vec4<f32>(1.0));
}

@fragment
fn fs(v: Vertex) -> @location(0) vec4<f32> {
    let c = load(texel_of(v));
    if OUT_SRGB {
        // The destination encodes; a decode/encode round trip here would only lose precision.
        return c;
    }
    return vec4<f32>(srgb_encode(c.rgb), c.a);
}

// Only `fs_dither` reads this, so only the dithered pipeline has the group.
struct DitherParams {
    // Added to the pixel position: `PHASE_STEP * (frame % 64)`; 0 is the static pattern.
    offset: f32,
    // The size of the noise: one step of the destination (1/255 for 8 bits), or of whatever
    // coarser depth the picture is reduced to later.
    lsb: f32,
    // The noise amplitude, in `lsb`, at exact black and white: a quarter of a step of the
    // destination (`END_AMPLITUDE` in tonemap.rs, which says why a quarter).
    end: f32,
}
@group(1) @binding(0) var<uniform> dither: DitherParams;

// Interleaved gradient noise (Jimenez, "Next Generation Post Processing in Call of Duty: Advanced
// Warfare", 2014): uniform in [0, 1), well spread over any small neighbourhood.
fn ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}

@fragment
fn fs_dither(v: Vertex) -> @location(0) vec4<f32> {
    let p = texel_of(v);
    let c = load(p);
    // Two samples with the gradient along different axes (a shifted copy of the first would be
    // the same sawtooth, so the sum would not be triangular). Their sum minus one is triangular
    // in (-1, 1): the rounding error then has zero mean and a variance that does not depend on
    // the value, so a slow ramp shows neither steps nor patches of more and less noise.
    let q = vec2<f32>(p) + 0.5 + dither.offset;
    let n = ign(q) + ign(q.yx + vec2<f32>(19.19, 73.31)) - 1.0;
    // The same noise on r, g and b: greys stay neutral.
    let e = srgb_encode(c.rgb);
    // The clamp below would cut off the half of the noise that leaves the range and keep the
    // other half: one pixel in eight of a pure black field would come out as code 1, and of a
    // white one as 254. So the amplitude falls from a full step, 0.75 of a step from either end,
    // to `dither.end` at the end itself, where the noise can no longer reach the next code.
    let room = min(e, vec3<f32>(1.0) - e) / dither.lsb;
    let amp = clamp(room + dither.end, vec3<f32>(dither.end), vec3<f32>(1.0));
    let s = clamp(e + n * amp * dither.lsb, vec3<f32>(0.0), vec3<f32>(1.0));
    if OUT_SRGB {
        return vec4<f32>(srgb_decode(s), c.a);
    }
    return vec4<f32>(s, c.a);
}
