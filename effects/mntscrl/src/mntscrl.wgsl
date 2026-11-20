// MNTSCRL's passes (spec §4.8). `pass.rs` writes the uniform block; its
// slot order is `U`'s.
//
// Coordinates: `view` maps an output pixel position to reference units
// (x, 1.2·row) of the 320 × 240 frame; a reference pixel is (x, row) of the
// original 320×200 screen. Every colour is a 6-bit display value, formed in
// 6-bit units and decoded to linear here.
//
// - classic: the picture (`fs_picture`, `fs_down`, as smooth's, in classic's
//   palette), then `fs_classic`: the closed-form index of §4.3 per reference
//   cell, nearest, in the tick's palette; outside the frame smooth's
//   mirrored, blurred, darkened continuation of the picture, no letters
//   (rulings MS3, MS-M3).
// - smooth: the picture (`fs_picture`, then `fs_down` per mip level), or
//   the replacement art's two layers faded per group (review round 4), the
//   surface (`vs_surface`/`fs_surface`: the mesh's (u, v) into an
//   `Rgba32Float` target, the nearer u winning by depth), and the composite
//   (`fs_composite`): picture, leaves, sky level and letters (§4.5, §4.6).
//   In portrait (`size.z`, the anchor, > 0) the frame stands on the bottom
//   of the screen and the night sky goes on above it (ruling MS-P1).

struct U {
    // Output pixel → reference units: ref = p · view.xy + view.zw.
    view: vec4<f32>,
    // x: classic's whole tick T; y: 1 = classic; z: 1 = the lettering is on
    // (τ ≥ 136); w: smooth's strip offset, s = u + w (`smooth::strip_coord`).
    misc: vec4<f32>,
    // x, y: the output's width and height in pixels; z: smooth's portrait
    // anchor (`pass::portrait_anchor`, ruling MS-P1), 0 in classic.
    size: vec4<f32>,
    // Smooth with replacement art (review round 4; `smooth::group_fade`):
    // x: the leaves' level, y: the sky's level, z: the fade-out's
    // subtraction, all 6-bit; w: 1 = the picture is the art's two layers.
    fade: vec4<f32>,
    // The tick's palette, 6-bit.
    palette: array<vec4<f32>, 256>,
};

@group(0) @binding(0) var<uniform> u: U;
// HILLBACK's indices, 320×200.
@group(0) @binding(1) var index_tex: texture_2d<u32>;
// Classic's list map: k << 16 | row << 8 | col, or 0xffffffff.
@group(0) @binding(2) var pixel_map: texture_2d<u32>;
// Classic's biased strip S(row, col), 641×31.
@group(0) @binding(3) var classic_strip: texture_2d<u32>;
// Smooth's strip, raw values 0..7, 640×31 with mips.
@group(0) @binding(4) var smooth_strip: texture_2d<f32>;
// Smooth's sky level b̃, 320×200 with mips.
@group(0) @binding(5) var sky_tex: texture_2d<f32>;
// Linear, mirror-repeat, linear mips.
@group(0) @binding(6) var mirror: sampler;
// The downsample's source level.
@group(1) @binding(0) var src: texture_2d<f32>;
// The composite's inputs: the picture (B, L) with its mips, and the surface
// target (u, v, strip mip level, covered).
@group(2) @binding(0) var picture: texture_2d<f32>;
@group(2) @binding(1) var surface: texture_2d<f32>;
// Smooth's replacement art (review round 4), when `fade.w` is 1: the leaves
// (linear, premultiplied, alpha the leaf coverage) and the sky (linear,
// opaque), each a whole multiple of 320×200 with mips. Without art both are
// the picture, unread.
@group(2) @binding(2) var leaves_art: texture_2d<f32>;
@group(2) @binding(3) var sky_art: texture_2d<f32>;

const PIC: vec2<f32> = vec2<f32>(320.0, 200.0);
const FRAME: vec2<f32> = vec2<f32>(320.0, 240.0);
const ROW: f32 = 1.2;
const NO_LIST: u32 = 0xffffffffu;
const LEAF_INDEX: u32 = 32u;
const SCROLL_TICK: i32 = 136;
const FONT_OFFSET: i32 = 104;
const SCP_MAX: i32 = 640;
const RAMP: i32 = 128;
const RAMP_LAST: i32 = 159;
// Some output pixel centres land exactly on a cell boundary (180×320 is
// 40/27 rows a pixel), where f32 rounding would pick the cell differently per
// GPU. Classic nudges its cell lookups off such ties (as TECHNO).
const TIE_BIAS: f32 = 1.0 / 256.0;
// The mesh's u range, for the depth (u + 30)/267.
const MESH_U_MIN: f32 = -30.0;
const MESH_U_MAX: f32 = 237.0;
const FAR_FADE: f32 = 13.0;
// The extension (spec §4.6): blur level log2(1 + d/EXT_BLUR), darkening
// 1 − EXT_DARK·smoothstep(0, EXT_DARK_RANGE, d), d in reference units.
const EXT_BLUR: f32 = 8.0;
const EXT_DARK: f32 = 0.4;
const EXT_DARK_RANGE: f32 = 96.0;

// A 6-bit display value to linear.
fn decode6(c: vec3<f32>) -> vec3<f32> {
    return srgb_decode(clamp(c, vec3<f32>(0.0), vec3<f32>(63.0)) / 63.0);
}

fn to_ref(p: vec2<f32>) -> vec2<f32> {
    return p * u.view.xy + u.view.zw;
}

// ---- Full screen ----

@vertex
fn vs_full(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    return vec4<f32>(x, y, 0.0, 1.0);
}

// ---- Classic (spec §4.3) ----

@fragment
fn fs_classic(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let r = to_ref(frag.xy);
    let cellf = floor(vec2<f32>(r.x, r.y / ROW) + TIE_BIAS);
    let inside = all(cellf >= vec2<f32>(0.0)) && all(cellf < PIC);
    if (!inside) {
        return vec4<f32>(continued(r).rgb, 1.0);
    }
    let cell = clamp(vec2<i32>(cellf), vec2<i32>(0), vec2<i32>(319, 199));
    var index = textureLoad(index_tex, cell, 0).r;
    let m = textureLoad(pixel_map, cell, 0).r;
    let n = i32(u.misc.x) - SCROLL_TICK;
    if (m != NO_LIST) {
        let k = i32(m >> 16u);
        let row = i32((m >> 8u) & 0xffu);
        let col = i32(m & 0xffu);
        // List k is blitted from tick 136 + k on; before, the background.
        if (n >= k) {
            let jj = col + (n - k) / 3;
            var f = 0u;
            if (jj >= FONT_OFFSET) {
                f = textureLoad(classic_strip, vec2<i32>(min(jj - FONT_OFFSET, SCP_MAX), row), 0).r;
            }
            index = (index + f) & 255u;
        }
    }
    return vec4<f32>(decode6(u.palette[index].rgb), 1.0);
}

// ---- Smooth: the picture (spec §4.8 step 1) ----

// Level 0: the tick's palette colour (linear) and the leaf coverage L.
@fragment
fn fs_picture(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let index = textureLoad(index_tex, vec2<i32>(frag.xy), 0).r;
    let leaf = select(0.0, 1.0, index >= LEAF_INDEX);
    return vec4<f32>(decode6(u.palette[index].rgb), leaf);
}

// The levels below: a 2×2 box of the level above.
@fragment
fn fs_down(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let hi = vec2<i32>(textureDimensions(src, 0)) - 1;
    let b = vec2<i32>(frag.xy) * 2;
    var sum = vec4<f32>(0.0);
    for (var j = 0; j < 2; j++) {
        for (var i = 0; i < 2; i++) {
            sum += textureLoad(src, min(b + vec2<i32>(i, j), hi), 0);
        }
    }
    return sum * 0.25;
}

// ---- Smooth: the surface (spec §4.4, §4.8 step 2) ----

struct SurfaceIn {
    @location(0) pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
};

struct SurfaceOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// The mesh vertex at reference pixel `pos` (x, row) to clip space; depth
// (u + 30)/267, so the smaller u is nearer.
@vertex
fn vs_surface(in: SurfaceIn) -> SurfaceOut {
    let r = vec2<f32>(in.pos.x, in.pos.y * ROW);
    let p = (r - u.view.zw) / u.view.xy;
    let ndc = vec2<f32>(2.0 * p.x / u.size.x - 1.0, 1.0 - 2.0 * p.y / u.size.y);
    var out: SurfaceOut;
    out.clip = vec4<f32>(ndc, (in.uv.x - MESH_U_MIN) / (MESH_U_MAX - MESH_U_MIN), 1.0);
    out.uv = in.uv;
    return out;
}

// (u, v), the strip's mip level from this triangle's own derivatives of
// (s, v) (s = u + const, so ds = du), and 1 for covered.
@fragment
fn fs_surface(in: SurfaceOut) -> @location(0) vec4<f32> {
    let texels = max(length(dpdx(in.uv)), length(dpdy(in.uv)));
    let level = max(log2(max(texels, 1e-6)), 0.0);
    return vec4<f32>(in.uv, level, 1.0);
}

// ---- Smooth: the composite (spec §4.5, §4.6, §4.8 step 3) ----

// Catmull-Rom weights for taps −1, 0, 1, 2 at fraction t.
fn catmull_rom(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return 0.5 * vec4<f32>(
        -t3 + 2.0 * t2 - t,
        3.0 * t3 - 5.0 * t2 + 2.0,
        -3.0 * t3 + 4.0 * t2 + t,
        t3 - t2,
    );
}

// classic only; smooth samples its picture through picture_pixels (ruling: classic is byte-identical)
// The two bilinear taps' positions and weights of one axis of Catmull-Rom
// as nine bilinear taps (LNS&ZOOM's form): at fraction f from base texel b.
struct Axis {
    t: vec3<f32>,
    k: vec3<f32>,
};

fn axis(b: f32, f: f32, dim: f32) -> Axis {
    let w = catmull_rom(f);
    let m = w.y + w.z;
    var a: Axis;
    a.t = vec3<f32>(b - 0.5, b + 0.5 + w.z / m, b + 2.5) / dim;
    a.k = vec3<f32>(w.x, m, w.w);
    return a;
}

// The picture (B, L) by Catmull-Rom at mip `level` through the mirror
// sampler, at reference pixel position `pos` (level-0 texels). Each texel is
// already its decoded linear colour, so this is the per-tap decode.
fn picture_cr(pos: vec2<f32>, level: i32) -> vec4<f32> {
    let dims = vec2<f32>(textureDimensions(picture, level));
    let q = pos * dims / PIC - 0.5;
    let b = floor(q);
    let f = q - b;
    let ax = axis(b.x, f.x, dims.x);
    let ay = axis(b.y, f.y, dims.y);
    var sum = vec4<f32>(0.0);
    for (var j = 0; j < 3; j++) {
        var row = vec4<f32>(0.0);
        for (var i = 0; i < 3; i++) {
            row += ax.k[i] * textureSampleLevel(picture, mirror, vec2<f32>(ax.t[i], ay.t[j]), f32(level));
        }
        sum += ay.k[j] * row;
    }
    return sum;
}

fn sky_cr(pos: vec2<f32>, level: i32) -> f32 {
    let dims = vec2<f32>(textureDimensions(sky_tex, level));
    let q = pos * dims / PIC - 0.5;
    let b = floor(q);
    let f = q - b;
    let ax = axis(b.x, f.x, dims.x);
    let ay = axis(b.y, f.y, dims.y);
    var sum = 0.0;
    for (var j = 0; j < 3; j++) {
        var row = 0.0;
        for (var i = 0; i < 3; i++) {
            row += ax.k[i] * textureSampleLevel(sky_tex, mirror, vec2<f32>(ax.t[i], ay.t[j]), f32(level)).r;
        }
        sum += ay.k[j] * row;
    }
    return sum;
}

struct Picture {
    // B (linear), L.
    bl: vec4<f32>,
    // b̃.
    sky: f32,
};

// B, L and b̃ at reference pixel `pos` and blur level `lod`. Inside the frame
// lod is 0; the mirror sampler reflects about each edge, so the extension
// starts as the inside ends. Smooth: the picture and the sky level are their
// own pixels, sharp (`picture_pixels`), at the larger of the blur level and
// the view's own level of detail, so they hand over to the mip-mapped,
// de-ringed Catmull-Rom of `picture_sample` where the view minifies them and
// as the extension blurs. Classic keeps its own 1× chain code.
fn picture_at(pos: vec2<f32>, lod: f32) -> Picture {
    var out: Picture;
    if (u.misc.y > 0.5) {
        let top = f32(textureNumLevels(picture) - 1u);
        let l = clamp(lod, 0.0, top);
        let l0 = floor(l);
        out.bl = picture_cr(pos, i32(l0));
        out.sky = sky_cr(pos, i32(l0));
        if (l > l0) {
            out.bl = mix(out.bl, picture_cr(pos, i32(l0) + 1), l - l0);
            out.sky = mix(out.sky, sky_cr(pos, i32(l0) + 1), l - l0);
        }
    } else {
        let fw = vec2<f32>(u.view.x, u.view.y / ROW);
        let l = max(lod, log2(max(fw.x, fw.y)));
        if (u.fade.w > 0.5) {
            out.bl = art_at(pos, fw, lod);
        } else {
            out.bl = picture_pixels(picture, mirror, pos / PIC, fw, l, PIC);
        }
        out.sky = picture_pixels(sky_tex, mirror, pos / PIC, fw, l, PIC).r;
    }
    return out;
}

// A linear colour faded as the palette fades its group (review round 4,
// `smooth::group_fade`): per channel, its 6-bit value capped at the group's
// `level`, less the fade-out's subtraction, decoded.
fn group_fade(lin: vec3<f32>, level: f32) -> vec3<f32> {
    let c = srgb_encode(clamp(lin, vec3<f32>(0.0), vec3<f32>(1.0))) * 63.0;
    return decode6(min(c, vec3<f32>(level)) - u.fade.z);
}

// The level of an art texture at blur level `blur` (in picture levels, as
// the extension's) and the view's footprint `fw` (picture pixels): the
// larger of the view's level in the art's own texels and the blur's. The
// blur's box of 2^blur picture pixels holds k·2^blur texels; it is mapped
// to log2(1 + k·(2^blur − 1)), 0 where the picture is not blurred (inside
// the frame) and blur + log2 k far out, so the extension stays continuous.
fn art_lod(t: texture_2d<f32>, fw: vec2<f32>, blur: f32) -> f32 {
    let k = picture_art_scale(t, PIC);
    let b = log2(1.0 + k.x * (exp2(blur) - 1.0));
    return max(b, log2(max(max(fw.x * k.x, fw.y * k.y), PICTURE_MIN_FOOTPRINT)));
}

// B and L from the replacement art (review round 4): the leaves layer over
// the sky layer, each filtered at its own level (`picture_pixels` on art is
// the de-ringed Catmull-Rom of `picture_sample`) and faded as its group:
// the leaves from tick 1, the sky from 137 at half speed, then the common
// fade-out. The leaves are premultiplied, so a leaf's edge mixes its own
// faded colour with the faded sky in proportion to its coverage, with no
// dark or bright rim. L is the leaves' coverage.
fn art_at(pos: vec2<f32>, fw: vec2<f32>, blur: f32) -> vec4<f32> {
    let uv = pos / PIC;
    let lv = picture_pixels(leaves_art, mirror, uv, fw, art_lod(leaves_art, fw, blur), PIC);
    let sv = picture_pixels(sky_art, mirror, uv, fw, art_lod(sky_art, fw, blur), PIC).rgb;
    let a = clamp(lv.a, 0.0, 1.0);
    let leaf = select(vec3<f32>(0.0), lv.rgb / max(lv.a, 1e-4), lv.a > 1e-4);
    let b = group_fade(leaf, u.fade.x) * a + group_fade(sv, u.fade.y) * (1.0 - a);
    return vec4<f32>(b, a);
}

// The strip's raw value at texel t of `level`; blank outside the strip.
fn strip_texel(t: vec2<i32>, level: i32) -> f32 {
    let dims = vec2<i32>(textureDimensions(smooth_strip, level));
    if (any(t < vec2<i32>(0)) || any(t >= dims)) {
        return 0.0;
    }
    return textureLoad(smooth_strip, t, level).r;
}

// f̃ at strip position (s, v) (level-0 texels) at `level`: Catmull-Rom of 16
// taps.
fn letter_cr(sv: vec2<f32>, level: i32) -> f32 {
    let dims = vec2<f32>(textureDimensions(smooth_strip, level));
    let full = vec2<f32>(textureDimensions(smooth_strip, 0));
    let q = sv * dims / full - 0.5;
    let base = floor(q);
    let wx = catmull_rom(q.x - base.x);
    let wy = catmull_rom(q.y - base.y);
    let b = vec2<i32>(base);
    var sum = 0.0;
    for (var j = 0; j < 4; j++) {
        var row = 0.0;
        for (var i = 0; i < 4; i++) {
            row += wx[i] * strip_texel(b + vec2<i32>(i - 1, j - 1), level);
        }
        sum += wy[j] * row;
    }
    return sum;
}

// f̃ at (s, v) and mip level `lod`, clamped at 0.
fn letter(sv: vec2<f32>, lod: f32) -> f32 {
    let top = f32(textureNumLevels(smooth_strip) - 1u);
    let l = clamp(lod, 0.0, top);
    let l0 = floor(l);
    var f = letter_cr(sv, i32(l0));
    if (l > l0) {
        f = mix(f, letter_cr(sv, i32(l0) + 1), l - l0);
    }
    return max(f, 0.0);
}

// R(x): the ramp 128.. at x, interpolated in 6-bit units, decoded.
fn ramp(x: f32) -> vec3<f32> {
    let c = clamp(x, 0.0, f32(RAMP_LAST - RAMP));
    let i = floor(c);
    let e0 = RAMP + i32(i);
    let e1 = min(e0 + 1, RAMP_LAST);
    return decode6(mix(u.palette[e0].rgb, u.palette[e1].rgb, c - i));
}

// The picture at reference point `r` (§4.6): inside the frame (d = 0) at
// level 0; outside, mirrored, blurred and darkened with the distance d from
// the 4:3 frame (reference units). The darkened B, L, and b̃ in `sky`.
fn continued_at(r: vec2<f32>) -> Picture {
    let pos = vec2<f32>(r.x, r.y / ROW);
    let d = length(max(max(-r, r - FRAME), vec2<f32>(0.0)));
    var pic = picture_at(pos, log2(1.0 + d / EXT_BLUR));
    pic.bl = vec4<f32>(pic.bl.rgb * (1.0 - EXT_DARK * smoothstep(0.0, EXT_DARK_RANGE, d)), pic.bl.a);
    return pic;
}

// Smooth's portrait layout (review round 4, ruling MS-P1): above the frame
// the night sky goes on. The flat sky of the picture's top rows (palette
// entry 1, fading with the sky as the palette does) carried up and darkened
// by 1 − SKY_DARK·smoothstep(0, SKY_DARK_RANGE, d); within TREE_FADE units
// of the top edge the mirrored, blurred picture (the top-right tree cut by
// the edge) fades into it, out of focus. At d = 0 it is the picture's top
// row, so the edge leaves no seam.
const SKY_ENTRY: u32 = 1u;
// b̃ of the top rows' sky (entry 1's index).
const SKY_TOP_LEVEL: f32 = 1.0;
const TREE_FADE: f32 = 16.0;
const TREE_BLUR: f32 = 4.0;
const SKY_DARK: f32 = 0.6;
const SKY_DARK_RANGE: f32 = 200.0;

fn night_sky_at(r: vec2<f32>) -> Picture {
    let pos = vec2<f32>(r.x, r.y / ROW);
    let d = length(max(max(-r, r - FRAME), vec2<f32>(0.0)));
    var pic = picture_at(pos, log2(1.0 + d / TREE_BLUR));
    let w = 1.0 - smoothstep(0.0, TREE_FADE, d);
    let top = decode6(u.palette[SKY_ENTRY].rgb);
    let dark = 1.0 - SKY_DARK * smoothstep(0.0, SKY_DARK_RANGE, d);
    pic.bl = vec4<f32>(mix(top, pic.bl.rgb, w) * dark, pic.bl.a * w);
    pic.sky = mix(SKY_TOP_LEVEL, pic.sky, w);
    return pic;
}

// Smooth's picture at `r`: the extension of §4.6, except above the frame in
// portrait (`size.z`, the anchor, > 0), where it blends into the night sky.
fn smooth_continued_at(r: vec2<f32>) -> Picture {
    var pic = continued_at(r);
    let a = u.size.z;
    if (a > 0.0 && r.y < 0.0) {
        let sky = night_sky_at(r);
        pic.bl = mix(pic.bl, sky.bl, a);
        pic.sky = mix(pic.sky, sky.sky, a);
    }
    return pic;
}

// Classic's outside (ruling MS-M3): the darkened B, L.
fn continued(r: vec2<f32>) -> vec4<f32> {
    let pic = continued_at(r);
    return vec4<f32>(clamp(pic.bl.rgb, vec3<f32>(0.0), vec3<f32>(1.0)), pic.bl.a);
}

@fragment
fn fs_composite(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let r = to_ref(frag.xy);
    let pic = smooth_continued_at(r);
    let b = pic.bl.rgb;
    let leaf = clamp(pic.bl.a, 0.0, 1.0);

    let s = textureLoad(surface, vec2<i32>(frag.xy), 0);
    // Computed everywhere, so its derivative is in uniform control flow;
    // off the mesh at a blank strip position, so f̃ is 0 there and the
    // mesh's edge adds nothing to a covered neighbour's width.
    let sv = select(vec2<f32>(-16.0), vec2<f32>(s.x + u.misc.w, s.y), s.w > 0.5);
    let f = letter(sv, s.z);
    let w = max(fwidth(f), 1e-3);
    let alpha = clamp((f - 0.5) / w + 0.5, 0.0, 1.0);
    let colour = ramp(max(pic.sky, 0.0) + max(f, 1.0));
    let far = clamp((MESH_U_MAX - s.x) / FAR_FADE, 0.0, 1.0);
    let weight = alpha * (1.0 - leaf) * far * s.w * u.misc.z;
    return vec4<f32>(mix(clamp(b, vec3<f32>(0.0), vec3<f32>(1.0)), colour, weight), 1.0);
}
