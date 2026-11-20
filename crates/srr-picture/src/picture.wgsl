// The picture module's WGSL. All names start with `picture_`.
//
// Two ways to draw a picture texture. `picture_sample` is the filtered picture: de-ringed
// Catmull-Rom over two mips (with `picture_lod`). `picture_pixels` is the picture as sharp pixels
// (sharp-pixels spec §2): each source pixel a crisp block whose edges ramp over one output pixel,
// handing over to `picture_sample` when minified; its helpers are `picture_edge`,
// `picture_footprint_of`, `picture_footprint` and `picture_pixels_lod`.
//
// A picture painted to its own edge sits on the ambient stage (`stage.rs`): `picture_cover` is
// the picture's edge and `picture_stage` the stage around it.

// Catmull-Rom weights for taps -1, 0, 1, 2 at fraction t.
fn picture_catmull_rom(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return 0.5 * vec4<f32>(
        -t3 + 2.0 * t2 - t,
        3.0 * t3 - 5.0 * t2 + 2.0,
        -3.0 * t3 + 4.0 * t2 + t,
        t3 - t2,
    );
}

// Catmull-Rom at normalised `uv` on mip `level`, as nine bilinear taps. De-ringed: the
// result is clamped, per channel, to the range of the 2 x 2 texels it interpolates between
// (four more taps, each at a texel centre). Addressing is the sampler's.
fn picture_catmull9(t: texture_2d<f32>, s: sampler, uv: vec2<f32>, level: i32) -> vec4<f32> {
    let dims = vec2<f32>(textureDimensions(t, level));
    let q = uv * dims - 0.5;
    let b = floor(q);
    let f = q - b;
    let wx = picture_catmull_rom(f.x);
    let wy = picture_catmull_rom(f.y);
    let mx = wx.y + wx.z;
    let my = wy.y + wy.z;
    let tx = vec3<f32>(b.x - 0.5, b.x + 0.5 + wx.z / mx, b.x + 2.5) / dims.x;
    let ty = vec3<f32>(b.y - 0.5, b.y + 0.5 + wy.z / my, b.y + 2.5) / dims.y;
    let kx = vec3<f32>(wx.x, mx, wx.w);
    let ky = vec3<f32>(wy.x, my, wy.w);
    let lv = f32(level);
    var sum = vec4<f32>(0.0);
    for (var j = 0; j < 3; j++) {
        var row = vec4<f32>(0.0);
        for (var i = 0; i < 3; i++) {
            row += kx[i] * textureSampleLevel(t, s, vec2<f32>(tx[i], ty[j]), lv);
        }
        sum += ky[j] * row;
    }
    let c0 = (b + 0.5) / dims;
    let c1 = (b + 1.5) / dims;
    let n00 = textureSampleLevel(t, s, c0, lv);
    let n10 = textureSampleLevel(t, s, vec2<f32>(c1.x, c0.y), lv);
    let n01 = textureSampleLevel(t, s, vec2<f32>(c0.x, c1.y), lv);
    let n11 = textureSampleLevel(t, s, c1, lv);
    let lo = min(min(n00, n10), min(n01, n11));
    let hi = max(max(n00, n10), max(n01, n11));
    return clamp(sum, lo, hi);
}

// The picture at normalised uv, mip `lod` (in this texture's levels): de-ringed Catmull-Rom as
// nine bilinear taps per level (the construction of landscape_catmull9), the two nearest levels
// blended; addressing is the sampler's (clamp, mirror or repeat).
fn picture_sample(t: texture_2d<f32>, s: sampler, uv: vec2<f32>, lod: f32) -> vec4<f32> {
    let top = f32(textureNumLevels(t) - 1u);
    let l = clamp(lod, 0.0, top);
    let l0 = floor(l);
    var c = picture_catmull9(t, s, uv, i32(l0));
    if (l > l0) {
        c = mix(c, picture_catmull9(t, s, uv, i32(l0) + 1), l - l0);
    }
    return c;
}

// log2 of the larger texel footprint of the two derivatives of uv x size, at least 0.
fn picture_lod(duv_dx: vec2<f32>, duv_dy: vec2<f32>, size: vec2<f32>) -> f32 {
    let fx = length(duv_dx * size);
    let fy = length(duv_dy * size);
    return max(0.0, log2(max(fx, fy)));
}

// The level of detail at which the hand-over from the pixels to the filtered picture is complete.
const PICTURE_HANDOVER: f32 = 1.0;
// The least footprint the edge ramp divides by.
const PICTURE_MIN_FOOTPRINT: f32 = 1.0 / 1024.0;

// One axis of the sharp rule. `x` is a source position in pixels (pixel i spans [i, i + 1)), `fw`
// the output pixel's footprint on that axis in source pixels. The output pixel covers
// [x - w/2, x + w/2], w = clamp(fw, MIN, 1). Returns (i, a): the pixel holding the footprint's low
// edge, and the share of the footprint in pixel i + 1.
fn picture_edge(x: f32, fw: f32) -> vec2<f32> {
    let w = clamp(fw, PICTURE_MIN_FOOTPRINT, 1.0);
    let lo = x - 0.5 * w;
    let i = floor(lo);
    return vec2<f32>(i, clamp((lo - i - (1.0 - w)) / w, 0.0, 1.0));
}

// An output pixel's footprint in source pixels, per texture axis, from the two screen derivatives
// of the source position: each axis's gradient length, so an edge's ramp is one output pixel wide
// measured across the edge at any rotation.
fn picture_footprint_of(dst_dx: vec2<f32>, dst_dy: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(
        length(vec2<f32>(dst_dx.x, dst_dy.x)),
        length(vec2<f32>(dst_dx.y, dst_dy.y)),
    );
}

// The same from the hardware derivatives of the source position `st` (pixels). Call it in uniform
// control flow, on a position that is continuous across the screen: before any wrap, clamp or
// branch (sharp-pixels spec §2.4).
fn picture_footprint(st: vec2<f32>) -> vec2<f32> {
    return picture_footprint_of(dpdxFine(st), dpdyFine(st));
}

// The picture as sharp pixels. `uv` is normalised; `size` is the source picture's size in pixels;
// `fw` is the output pixel's footprint in source pixels per axis; `lod` is the level of detail in
// this texture's levels, as picture_sample's. A texture of the picture's own size holds the
// original pixels: each is a crisp block whose edges ramp over one output pixel (the box average
// of the nearest-neighbour picture over the footprint, as one bilinear tap at level 0), handing
// over to picture_sample as lod goes from 0 to PICTURE_HANDOVER. A larger texture is replacement
// art and is picture_sample alone. Addressing is the sampler's, which must be linear.
fn picture_pixels(
    t: texture_2d<f32>,
    s: sampler,
    uv: vec2<f32>,
    fw: vec2<f32>,
    lod: f32,
    size: vec2<f32>,
) -> vec4<f32> {
    if (any(vec2<f32>(textureDimensions(t, 0)) != size)) {
        return picture_sample(t, s, uv, lod);
    }
    let k = clamp(lod / PICTURE_HANDOVER, 0.0, 1.0);
    var c = vec4<f32>(0.0);
    if (k < 1.0) {
        let st = uv * size;
        let ex = picture_edge(st.x, fw.x);
        let ey = picture_edge(st.y, fw.y);
        c = textureSampleLevel(t, s, (vec2<f32>(ex.x + ex.y, ey.x + ey.y) + 0.5) / size, 0.0);
    }
    if (k > 0.0) {
        c = mix(c, picture_sample(t, s, uv, lod), k);
    }
    return c;
}

// The level of detail to give picture_pixels where the footprint varies across the screen (a
// curved map: the lens, the jelly). `lod` is the view's, as picture_pixels'; `fw` is the whole
// output pixel's footprint in source pixels. Where the map itself minifies (fw > 1) the level
// rises to the footprint's own, so those pixels hand over to the mips; where it magnifies the log
// is negative and `lod` stands. Replacement art (a texture larger than `size`) keeps `lod`: its
// levels are not the picture's, and its behaviour does not change.
fn picture_pixels_lod(t: texture_2d<f32>, fw: vec2<f32>, lod: f32, size: vec2<f32>) -> f32 {
    if (any(vec2<f32>(textureDimensions(t, 0)) != size)) {
        return lod;
    }
    return max(lod, log2(max(max(fw.x, fw.y), PICTURE_MIN_FOOTPRINT)));
}

// Texels per source pixel of a picture texture, per axis: 1 for a picture at its own size `size`,
// the art's multiple for replacement art. A footprint in source pixels times it is the footprint
// in the texture's texels, whose log2 is the lod picture_pixels wants for art.
fn picture_art_scale(t: texture_2d<f32>, size: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(textureDimensions(t, 0)) / size;
}

// The share of an output pixel's footprint on one axis (`k` across, centred on `r`) that lies
// inside [lo, hi): the coverage of a picture's straight edge, a ramp one output pixel wide.
fn picture_cover(r: f32, k: f32, lo: f32, hi: f32) -> f32 {
    return clamp((min(r + 0.5 * k, hi) - max(r - 0.5 * k, lo)) / k, 0.0, 1.0);
}

// The ambient stage (`stage.rs`; ruling JL-M2's tone): the blurred picture's display value is
// desaturated toward its luma, keeping PICTURE_STAGE_SATURATION of its chroma, then scaled to
// PICTURE_STAGE_GAIN of its display brightness.
const PICTURE_STAGE_GAIN: f32 = 0.2;
const PICTURE_STAGE_SATURATION: f32 = 0.7;
// The stage texture's texel in picture texels (2^`stage::LEVEL`).
const PICTURE_STAGE_STEP: f32 = 2.0;

// The stage's display value (sRGB-encoded, 0 to 1; decode it) at position `r`. `t` is
// `stage::build`'s texture of a picture `size` texels large, `s` a linear clamping sampler. The
// picture's box, centred on `centre` with half-size `half`, is stretched about its centre, per
// axis, by the least factor >= 1 that makes it cover the frame from `lo` to `hi` (all in r's
// units); `r` maps through that into the blurred picture.
fn picture_stage(
    t: texture_2d<f32>,
    s: sampler,
    r: vec2<f32>,
    centre: vec2<f32>,
    half: vec2<f32>,
    lo: vec2<f32>,
    hi: vec2<f32>,
    size: vec2<f32>,
) -> vec3<f32> {
    let z = max(vec2<f32>(1.0), max(centre - lo, hi - centre) / half);
    let at = (0.5 + (r - centre) / (2.0 * half * z)) * size;
    let uv = at / (vec2<f32>(textureDimensions(t)) * PICTURE_STAGE_STEP);
    let c = textureSampleLevel(t, s, uv, 0.0).rgb;
    let luma = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return mix(vec3<f32>(luma), c, PICTURE_STAGE_SATURATION) * PICTURE_STAGE_GAIN;
}
