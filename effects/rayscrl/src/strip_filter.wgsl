// Smooth's strip as sharp square pixels (the sharp-pixels spec §2; RAYSCRL spec §4.7), with no
// bindings of its own so that a probe can draw it (`tests/strip_filter.rs`). `pass.rs` puts it
// ahead of `rayscrl.wgsl`, after the picture module.
//
// The strip is sampled four times a pixel (the rotated grid); each sample takes its quarter of the
// pixel's footprint on each axis. Where the pixel covers at most one texel on each axis each sample
// is one sharp box (`picture_pixels` at level 0). Where it covers more, the footprint is usually
// squeezed along one direction only (the strip seen at a grazing angle): there each sample
// averages STRIP_TAPS sharp boxes spread along the footprint's major direction, so the minor
// direction stays as sharp as the geometry allows. Only where the minor direction minifies too, or
// the major one beyond the taps' reach, does it hand over to the mips.
//
// Along the major direction rather than per texture axis: the squeezes are mostly off the strip's
// axes (in the spheres' reflections the major direction lies 10 to 90 degrees from u), where the
// samples' box exceeds a texel on both axes although the footprint's minor extent is under one.
// The fit's minor extent is what tells the two apart, and with it the boxes follow the footprint
// with a fixed count (no n_u × n_v grid) and a shape that changes continuously with it.

const STRIP_SIZE: vec2<f32> = vec2<f32>(400.0, 34.0);
// Smooth's samples a pixel, at `rgss(0..SAMPLES)`, and their extent in output pixels (−3/8..3/8).
const SAMPLES: u32 = 4u;
const SAMPLE_EXTENT: f32 = 0.75;
// One sample's share of the pixel's footprint, per axis: the four samples sit
// a quarter pixel apart on each axis (−3/8, −1/8, 1/8, 3/8), so four boxes a
// quarter pixel wide add up to the one-output-pixel box of the sharp rule
// (sharp-pixels spec §2.1) along either axis.
const SAMPLE_FOOTPRINT: f32 = 0.25;
// Sharp boxes a sample averages along its footprint's major direction: with the four samples, 12
// a pixel, each at most one texel long while the pixel's major footprint is at most 12 texels.
const STRIP_TAPS: u32 = 3u;

// Sample s's offset in output pixels: (−1/8, −3/8) turned by s quarter
// turns, the rotated grid (±1/8, ±3/8), (±3/8, ∓1/8).
fn rgss(s: u32) -> vec2<f32> {
    var v = vec2<f32>(-0.125, -0.375);
    for (var i = 0u; i < s; i++) {
        v = vec2<f32>(-v.y, v.x);
    }
    return v;
}

// The strip positions the samples of one pixel see on one path, as sums for a least-squares fit
// of their linear map: which samples (bit q for sample q, at offset rgss(q)), and their positions
// p (strip texels, relative to the first sample's) summed alone and times each offset. The
// offsets' own sums follow from the mask. Kept small: it is live across the other samples'
// traces, and every register there costs the whole frame.
struct StripSpread {
    mask: u32,
    p: vec2<f32>,
    // Σ p o.x, Σ p o.y.
    pox: vec2<f32>,
    poy: vec2<f32>,
};

// The first sample, sample `s`; its position is the origin.
fn strip_spread(s: u32) -> StripSpread {
    return StripSpread(1u << s, vec2<f32>(0.0), vec2<f32>(0.0), vec2<f32>(0.0));
}

// `sp` with sample `q` at strip position `p` relative to the first sample's.
fn strip_spread_add(sp: StripSpread, p: vec2<f32>, q: u32) -> StripSpread {
    let o = rgss(q);
    return StripSpread(sp.mask | (1u << q), sp.p + p, sp.pox + p * o.x, sp.poy + p * o.y);
}

// The fitted map's derivatives (d/dx in xy, d/dy in zw; strip texels per output pixel) where the
// fit holds (three samples or more: no three of the rotated grid's lie on a line), else 0.
fn strip_spread_jacobian(sp: StripSpread) -> vec4<f32> {
    var n = 0.0;
    var o = vec2<f32>(0.0);
    var oo = vec3<f32>(0.0);
    for (var q = 0u; q < SAMPLES; q++) {
        if ((sp.mask & (1u << q)) != 0u) {
            let v = rgss(q);
            n += 1.0;
            o += v;
            oo += vec3<f32>(v.x * v.x, v.x * v.y, v.y * v.y);
        }
    }
    if (n < 2.5) {
        return vec4<f32>(0.0);
    }
    let inv = 1.0 / n;
    let sxx = oo.x - o.x * o.x * inv;
    let sxy = oo.y - o.x * o.y * inv;
    let syy = oo.z - o.y * o.y * inv;
    let cx = sp.pox - sp.p * (o.x * inv);
    let cy = sp.poy - sp.p * (o.y * inv);
    let det = sxx * syy - sxy * sxy;
    return vec4<f32>(cx * syy - cy * sxy, cy * sxx - cx * sxy) / det;
}

// One sharp box of the strip at strip position `st` (texels), `fw` its footprint per axis in
// texels: premultiplied linear rgb and coverage, its own edges the share of the box inside the
// strip's 400 × 34 (nothing past them is sampled).
fn strip_box(t: texture_2d<f32>, s: sampler, st: vec2<f32>, fw: vec2<f32>) -> vec4<f32> {
    let c = picture_pixels(t, s, st / STRIP_SIZE, fw, 0.0, STRIP_SIZE);
    let rect = picture_cover(st.x, max(fw.x, PICTURE_MIN_FOOTPRINT), 0.0, STRIP_SIZE.x)
        * picture_cover(st.y, max(fw.y, PICTURE_MIN_FOOTPRINT), 0.0, STRIP_SIZE.y);
    return c * rect;
}

// The strip at strip position `uv` (texels) for one of a pixel's samples: premultiplied linear rgb
// and coverage. `fw` is the whole pixel's footprint per axis in texels (the samples' spread), `sp`
// the samples' fit.
//
// - Within one texel a pixel on both axes (`fw` ≤ 1): one sharp box of a quarter of `fw`.
// - From 1 to 2 texels (lod 0 to PICTURE_HANDOVER, the sharp rule's hand-over): to the far look.
// - The far look: the fit's footprint, major direction d with extent L, minor e with extent W
//   (its singular values, texels a pixel). STRIP_TAPS sharp boxes along d share the sample's
//   quarter of L, each as wide as the sample's quarter of W across: an anisotropic box, sharp
//   across d. It hands over to the mips as W goes from 1 to 2 texels (the footprint minifies on
//   both axes) or as one box's length goes from 1 to 2 texels (beyond the taps' reach), and is the
//   mips where there is no fit.
//
// Each step is a blend, so nothing pops as the footprint changes. The mips' level is the larger
// axis's.
fn strip_filter(t: texture_2d<f32>, s: sampler, uv: vec2<f32>, fw: vec2<f32>, sp: StripSpread) -> vec4<f32> {
    let lod = picture_pixels_lod(t, fw, 0.0, STRIP_SIZE);
    let k = clamp(lod / PICTURE_HANDOVER, 0.0, 1.0);
    var c = vec4<f32>(0.0);
    if (k < 1.0) {
        c = strip_box(t, s, uv, fw * SAMPLE_FOOTPRINT);
    }
    if (k > 0.0) {
        let j = strip_spread_jacobian(sp);
        var far = vec4<f32>(0.0);
        var km = 1.0;
        var d = vec2<f32>(1.0, 0.0);
        var major = 0.0;
        var minor = 0.0;
        if (any(j != vec4<f32>(0.0))) {
            // J Jᵀ's eigen-decomposition: its eigenvalues are L² and W².
            let m00 = j.x * j.x + j.z * j.z;
            let m11 = j.y * j.y + j.w * j.w;
            let m01 = j.x * j.y + j.z * j.w;
            let half = 0.5 * (m00 + m11);
            let r = sqrt(0.25 * (m00 - m11) * (m00 - m11) + m01 * m01);
            major = sqrt(half + r);
            minor = sqrt(max(half - r, 0.0));
            if (r > 1e-6 * half) {
                let a = 0.5 * atan2(2.0 * m01, m00 - m11);
                d = vec2<f32>(cos(a), sin(a));
            }
            let reach = major * SAMPLE_FOOTPRINT / f32(STRIP_TAPS);
            km = clamp(log2(max(max(minor, reach), PICTURE_MIN_FOOTPRINT)) / PICTURE_HANDOVER, 0.0, 1.0);
        }
        if (km < 1.0) {
            let e = vec2<f32>(-d.y, d.x);
            let len = major * SAMPLE_FOOTPRINT;
            let tap = len / f32(STRIP_TAPS);
            let across = minor * SAMPLE_FOOTPRINT;
            // Each box's footprint per texture axis: the gradient length of its oriented box, as
            // the sharp rule measures one (picture_footprint_of).
            let fwt = sqrt(d * d * tap * tap + e * e * across * across);
            for (var i = 0u; i < STRIP_TAPS; i++) {
                let at = uv + d * (len * ((f32(i) + 0.5) / f32(STRIP_TAPS) - 0.5));
                far += strip_box(t, s, at, fwt);
            }
            far /= f32(STRIP_TAPS);
        }
        if (km > 0.0) {
            let rect = picture_cover(uv.x, max(fw.x * SAMPLE_FOOTPRINT, PICTURE_MIN_FOOTPRINT), 0.0, STRIP_SIZE.x)
                * picture_cover(uv.y, max(fw.y * SAMPLE_FOOTPRINT, PICTURE_MIN_FOOTPRINT), 0.0, STRIP_SIZE.y);
            far = mix(far, picture_sample(t, s, uv / STRIP_SIZE, lod) * rect, km);
        }
        c = mix(c, far, k);
    }
    return c;
}
