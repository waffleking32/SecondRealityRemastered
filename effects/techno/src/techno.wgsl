// TECHNO's full-screen pass (spec §4.7): one branch per scene. `pass.rs`
// writes the uniform block; its slot order is `U`'s.
//
// Coordinates: `view` maps an output pixel position to reference units
// (x, 1.2·row); a reference cell is (x, row) of the original 320×200 screen.
// `troll_view` maps to the troll's units (x, 0.6·row) of its 320×400 picture.
// Every colour is a 6-bit display value, decoded to linear here.

struct Quad {
    a: vec4<f32>, // corners 0 and 1
    b: vec4<f32>, // corners 2 and 3
};

struct U {
    view: vec4<f32>,
    troll_view: vec4<f32>,
    // x: scene (0 black, 1 rings, 2 wipe, 3 bars, 4 troll); y: 1 = classic;
    // z: 1 = the rings' second pass; w: 1 = the troll is replacement art.
    misc: vec4<f32>,
    // scrn.xy, over.xy
    rings_a: vec4<f32>,
    // wobble, power (sp), shift
    rings_b: vec4<f32>,
    lo: array<vec4<f32>, 8>,
    hi: array<vec4<f32>, 8>,
    // Each column's cleared share of the height.
    cleared: vec4<f32>,
    wipe_zero: vec4<f32>,
    wipe_page: vec4<f32>,
    // x: the scroll's shift in units; y: the field's left edge (black left of it).
    bars: vec4<f32>,
    // 1 where layer i is present.
    present: vec4<f32>,
    bar_colours: array<vec4<f32>, 5>,
    // Per layer: (centre.xy, h.xy), (v.xy, -, -).
    axes: array<vec4<f32>, 8>,
    // Per layer, 11 quads.
    corners: array<Quad, 44>,
    // x: the slide in troll units; y: the fade; z: 1 = at rest (TC6);
    // w: the troll texture's level of detail.
    troll: vec4<f32>,
    // The output's width and height in pixels; z: 1 = the wipes are laid
    // out on the frame's side (`StripLayout`: smooth in a portrait frame).
    size: vec4<f32>,
};

struct Tables {
    sin: array<i32, 1024>,
    palette: array<vec4<i32>, 256>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> tables: Tables;
@group(0) @binding(2) var lut: texture_2d<u32>;
@group(0) @binding(3) var troll_pic: texture_2d<u32>;
@group(0) @binding(4) var troll_tex: texture_2d<f32>;
@group(0) @binding(5) var troll_sampler: sampler;

const TAU: f32 = 6.283185307179586;
const LUT_SIDE: i32 = 512;
// Some output pixel centres land exactly on a cell boundary (180×320 is
// 40/27 rows a pixel), where f32 rounding would pick the cell differently per
// GPU. Classic nudges its cell lookups off such ties.
const TIE_BIAS: f32 = 1.0 / 256.0;
// Rotated-grid sample offsets, in output pixels.
const RGSS: array<vec2<f32>, 4> = array<vec2<f32>, 4>(
    vec2<f32>(-0.125, -0.375),
    vec2<f32>(0.375, -0.125),
    vec2<f32>(0.125, 0.375),
    vec2<f32>(-0.375, 0.125),
);

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn decode6(c: vec3<f32>) -> vec3<f32> {
    return srgb_decode(clamp(c, vec3<f32>(0.0), vec3<f32>(63.0)) / 63.0);
}

// Output pixel position to reference cell space (x, row).
fn to_cell(p: vec2<f32>) -> vec2<f32> {
    let r = p * u.view.xy + u.view.zw;
    return vec2<f32>(r.x, r.y / 1.2);
}

// ---- Rings (spec §4.2) ----

fn sin_table(i: i32) -> i32 {
    return tables.sin[u32(i & 1023)];
}

fn dist2(x: i32, y: i32) -> i32 {
    let dx = select(x - 319, 320 - x, x <= 319);
    let dy = select(y - 199, 200 - y, y <= 199);
    return dx * dx + dy * dy;
}

fn isqrt(d2: i32) -> i32 {
    var r = i32(sqrt(f32(d2)));
    if (r * r > d2) {
        r -= 1;
    }
    if ((r + 1) * (r + 1) <= d2) {
        r += 1;
    }
    return r;
}

fn classic_phase(d2: i32) -> i32 {
    if (d2 < LUT_SIDE * LUT_SIDE) {
        return i32(textureLoad(lut, vec2<i32>(d2 % LUT_SIDE, d2 / LUT_SIDE), 0).r & 7u);
    }
    return i32(floor(pow(f32(d2), 0.7) / 16.0)) & 7;
}

fn classic_ring(d2: i32) -> i32 {
    if (d2 < LUT_SIDE * LUT_SIDE) {
        return i32(textureLoad(lut, vec2<i32>(d2 % LUT_SIDE, d2 / LUT_SIDE), 0).r >> 3u);
    }
    return (isqrt(d2) / 12) & 1;
}

fn power0(sp: i32, v: i32) -> i32 {
    if (sp == 15) {
        return v;
    }
    return v * sp / 15;
}

fn ring_colour(entry: i32, under: bool) -> vec3<f32> {
    let e = u32(entry & 7);
    return decode6(select(u.lo[e].rgb, u.hi[e].rgb, under));
}

// The original's integer model at reference cell c.
fn rings_classic(c: vec2<i32>) -> vec3<f32> {
    let scrn = vec2<i32>(u.rings_a.xy);
    let shift = i32(u.rings_b.z);
    let phase = classic_phase(dist2(scrn.x + c.x, scrn.y + c.y));
    var under = false;
    if (u.misc.z > 0.5) {
        let over = vec2<i32>(u.rings_a.zw);
        let v = sin_table(i32(u.rings_b.x) + 9 * (c.y + 1)) >> 3u;
        let ox = c.x + over.x - 7 + power0(i32(u.rings_b.y), v);
        under = classic_ring(dist2(ox, c.y + over.y)) == 1;
    }
    return ring_colour(phase - shift, under);
}

// The continuous mirrored distance²: at integer X, Y it is `dist2`.
fn dist2_f(x: f32, y: f32) -> f32 {
    let dx = abs(x - 319.5) + 0.5;
    let dy = abs(y - 199.5) + 0.5;
    return dx * dx + dy * dy;
}

// A table's colour at the real position s along its eight entries (review
// round 3; `rings::ramp`): entry e's own colour in the middle of its band,
// s = e + 1/2, and a straight line from each entry to the next, around the
// table, in 6-bit display units. The second pass's tables are samples of a
// triangle wave, which this draws.
fn ring_ramp(s: f32, under: bool) -> vec3<f32> {
    let x = s - 0.5;
    let i = i32(floor(x));
    let a = u32(i & 7);
    let b = u32((i + 1) & 7);
    let lo = mix(u.lo[a].rgb, u.lo[b].rgb, fract(x));
    let hi = mix(u.hi[a].rgb, u.hi[b].rgb, fract(x));
    return decode6(select(lo, hi, under));
}

// Continuous position q in cell space (q = cell index at a cell's centre).
// The first pass is one blue level on black and keeps its bands; the second
// pass reads its tables as ramps, and the overlay's ring, which picks the
// table, stays a hard edge.
fn rings_smooth(q: vec2<f32>) -> vec3<f32> {
    let phi = pow(dist2_f(u.rings_a.x + q.x, u.rings_a.y + q.y), 0.7) / 16.0;
    if (u.misc.z < 0.5) {
        return ring_colour(i32(floor(phi - u.rings_b.z)), false);
    }
    let turn = fract((u.rings_b.x + 9.0 * (q.y + 1.0)) / 1024.0);
    let dx = 32.0 * sin(TAU * turn) * u.rings_b.y / 15.0;
    let r = sqrt(dist2_f(q.x + u.rings_a.z - 7.0 + dx, q.y + u.rings_a.w));
    let under = (i32(floor(r / 12.0)) & 1) == 1;
    return ring_ramp(phi - u.rings_b.z, under);
}

// ---- Wipe (spec §4.5) ----

// p is a position in a frame of `size` pixels: four columns, each cleared
// from the top.
fn wipe(p: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    let col = u32(clamp(floor(4.0 * p.x / size.x), 0.0, 3.0));
    let cleared = p.y < u.cleared[col] * size.y;
    return decode6(select(u.wipe_page.rgb, u.wipe_zero.rgb, cleared));
}

// Smooth lays the wipes out in the frame's strip layout (srr-core's
// `StripLayout`, review round 3). A portrait frame takes the columns of the
// same frame lying on its side and shows them a quarter turn clockwise
// (`StripLayout::place`): four strips across the frame, the first at the
// top, each cleared from the right edge.
fn wipe_smooth(p: vec2<f32>) -> vec3<f32> {
    if (u.size.z > 0.5) {
        return wipe(vec2<f32>(p.y, u.size.x - p.x), u.size.yx);
    }
    return wipe(p, u.size.xy);
}

// ---- Bars (spec §4.4) ----

fn edge(a: vec2<f32>, b: vec2<f32>, p: vec2<f32>) -> f32 {
    let e = b - a;
    let d = p - a;
    return e.x * d.y - e.y * d.x;
}

// Whether p is inside the quad (either winding, edges included). A
// degenerate quad covers nothing.
fn in_quad(q: Quad, p: vec2<f32>) -> bool {
    let c0 = q.a.xy;
    let c1 = q.a.zw;
    let c2 = q.b.xy;
    let c3 = q.b.zw;
    let area = edge(c0, c1, c2) + edge(c0, c2, c3);
    if (area == 0.0) {
        return false;
    }
    let s = sign(area);
    return s * edge(c0, c1, p) >= 0.0 && s * edge(c1, c2, p) >= 0.0
        && s * edge(c2, c3, p) >= 0.0 && s * edge(c3, c0, p) >= 0.0;
}

fn bar_colour(count: u32) -> vec3<f32> {
    return decode6(u.bar_colours[count].rgb);
}

fn bars_classic(p: vec2<f32>) -> vec3<f32> {
    let r = to_cell(p);
    if (r.x + TIE_BIAS < u.bars.y) {
        return vec3<f32>(0.0);
    }
    let centre = floor(vec2<f32>(r.x - u.bars.x, r.y) + TIE_BIAS) + 0.5;
    var count = 0u;
    for (var i = 0u; i < 4u; i++) {
        if (u.present[i] < 0.5) {
            continue;
        }
        for (var q = 0u; q < 11u; q++) {
            if (in_quad(u.corners[11u * i + q], centre)) {
                count += 1u;
                break;
            }
        }
    }
    return bar_colour(count);
}

fn bars_smooth(r: vec2<f32>) -> vec3<f32> {
    if (r.x < u.bars.y) {
        return vec3<f32>(0.0);
    }
    let p = vec2<f32>(r.x - u.bars.x, r.y);
    var count = 0u;
    for (var i = 0u; i < 4u; i++) {
        if (u.present[i] < 0.5) {
            continue;
        }
        let c = u.axes[2u * i].xy;
        let h = u.axes[2u * i].zw;
        let v = u.axes[2u * i + 1u].xy;
        let det = h.x * v.y - h.y * v.x;
        if (det == 0.0) {
            continue;
        }
        let d = p - c;
        let a = (d.x * v.y - d.y * v.x) / det;
        let b = (h.x * d.y - h.y * d.x) / det;
        let m = (b + 1.0) - 4.0 * floor((b + 1.0) / 4.0);
        if (abs(a) <= 1.0 && abs(b) <= 21.0 && m < 2.0) {
            count += 1u;
        }
    }
    return bar_colour(count);
}

// ---- Troll (spec §4.6) ----

// Texel (x, y)'s linear colour after the fade. Outside the picture the
// edge extends (ruling TC4: clamp to edge, so 9:16 repeats the top and
// bottom rows). Ruling TC6: at rest, smooth also extends the painted columns
// over the asset's index-0 margins (left of 44 takes 44, right of 276 takes
// 276, on the same row) in every shape, mixed in by the weight `troll.z`
// (smooth ramps it over 3497–3505); classic keeps the original margins.
fn troll_texel(t: vec2<i32>) -> vec3<f32> {
    let c = clamp(t, vec2<i32>(0, 0), vec2<i32>(319, 399));
    let own = troll_colour(c);
    if (u.troll.z > 0.0 && u.misc.y < 0.5) {
        let e = vec2<i32>(clamp(t.x, 44, 276), c.y);
        if (e.x != c.x) {
            return mix(own, troll_colour(e), u.troll.z);
        }
    }
    return own;
}

// Texel c's linear colour after the fade; c is inside the picture.
fn troll_colour(c: vec2<i32>) -> vec3<f32> {
    let index = textureLoad(troll_pic, c, 0).r;
    let v = vec3<f32>(tables.palette[index].rgb) + u.troll.y;
    return decode6(min(v, vec3<f32>(63.0)));
}

fn troll(p: vec2<f32>, classic: bool) -> vec3<f32> {
    let r = p * u.troll_view.xy + u.troll_view.zw;
    let t = vec2<f32>(r.x - u.troll.x, r.y / 0.6);
    if (classic) {
        return troll_texel(vec2<i32>(floor(t + TIE_BIAS)));
    }
    // The picture's own pixels, sharp (sharp-pixels spec §4.3; clamp
    // addressing is ruling TC4), with ruling TC6's extension of the painted
    // columns 44 and 276 over the margins. The view is affine, so an output
    // pixel's footprint in troll pixels is known; the clamped sample sits on
    // a pixel centre in x, where it is that column's colour.
    let size = vec2<f32>(320.0, 400.0);
    let lod = u.troll.w;
    let fw = vec2<f32>(u.troll_view.x, u.troll_view.y / 0.6);
    var own = picture_pixels(troll_tex, troll_sampler, t / size, fw, lod, size).rgb;
    if (u.troll.z > 0.0 && (t.x < 44.5 || t.x > 276.5)) {
        let e = vec2<f32>(clamp(t.x, 44.5, 276.5), t.y);
        own = mix(own, picture_pixels(troll_tex, troll_sampler, e / size, fw, lod, size).rgb, u.troll.z);
    }
    // Replacement art has no palette to flash: the 6-bit offset is added in
    // linear light instead.
    if (u.misc.w > 0.5) {
        own += srgb_decode(vec3<f32>(u.troll.y / 63.0));
    }
    return clamp(own, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let scene = u32(u.misc.x);
    let classic = u.misc.y > 0.5;
    let p = frag.xy;
    var c = vec3<f32>(0.0);
    if (scene == 4u) {
        c = troll(p, classic);
    } else if (scene != 0u && classic) {
        if (scene == 1u) {
            c = rings_classic(vec2<i32>(floor(to_cell(p) + TIE_BIAS)));
        } else if (scene == 2u) {
            c = wipe(p, u.size.xy);
        } else {
            c = bars_classic(p);
        }
    } else if (scene != 0u) {
        for (var s = 0; s < 4; s++) {
            let ps = p + RGSS[s];
            if (scene == 1u) {
                c += rings_smooth(to_cell(ps) - 0.5);
            } else if (scene == 2u) {
                c += wipe_smooth(ps);
            } else {
                c += bars_smooth(to_cell(ps));
            }
        }
        c *= 0.25;
    }
    return vec4<f32>(c, 1.0);
}
