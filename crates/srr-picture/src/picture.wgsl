// The picture module's WGSL. All names start with `picture_`.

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
