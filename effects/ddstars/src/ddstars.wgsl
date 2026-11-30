// DDSTARS (spec §4.8), both styles. `srgb_decode` is prepended by
// `srr_gpu::srgb::with_wgsl`.
//
// A star index decodes to (member m, tile j, slot i): idx = (m·T + j)·1024 + i,
// T = (2A + 1)(B + 1). `star` evaluates spec §4.1 for it; classic projects it
// with the integer tables into the grid (`vs_grid`), smooth writes its comet
// record into slot idx (`cs_comets`) and draws the records (`vs_comet`).

struct U {
    // ref (x, y) to NDC: ndc = ref·xy + zw.
    view: vec4<f32>,
    // output pixel (x, y down) to ref: ref = px·xy + zw.
    to_ref: vec4<f32>,
    // the output's extent in ref units: left, top, right, bottom.
    extent: vec4<f32>,
    // classic's grid: c0, q0, cols, rows.
    grid: vec4<i32>,
    // member count, tiles A, tiles B, style (0 smooth, 1 classic).
    info: vec4<i32>,
    // f, one output pixel in ref units, text A (continuous), text fade.
    misc: vec4<f32>,
    // text: first source row, A whole, has text, the scanline-298 clear.
    text: vec4<i32>,
    // star count N, comet capacity, threads in a dispatch row, 0.
    sizes: vec4<u32>,
    // the eight entries, 6-bit display values.
    pal: array<vec4<f32>, 8>,
    // the members, packed `s·4 + family` (0 top, 1 top echo, 2 bottom, 3 bottom echo).
    members: array<vec4<i32>, 100>,
};

@group(0) @binding(0) var<uniform> u: U;
// muldivy[z] at z, muldivx[z] at 256 + z.
@group(0) @binding(1) var<uniform> muldiv: array<vec4<u32>, 128>;
@group(0) @binding(2) var<storage, read> offsets: array<u32>;
// (x, y) as i16 × 2: x low, y high.
@group(0) @binding(3) var<storage, read> xys: array<u32>;
// TEXTS.16: p0 | p1 << 1 per pixel, 320 × 200.
@group(0) @binding(4) var text_tex: texture_2d<u32>;

struct Comet {
    head: vec2<f32>,
    tail: vec2<f32>,
    radius: f32,
    z: f32,
    opacity: f32,
    pad: f32,
};

@group(1) @binding(0) var<storage, read_write> comets_out: array<Comet>;
@group(1) @binding(3) var<storage, read> comets_in: array<Comet>;
@group(1) @binding(4) var grid_tex: texture_2d<f32>;

const STARS: u32 = 1024u;
const CELL_BIAS: f32 = 1.0 / 1024.0;
// The comet's shape (spec §4.7): a full-intensity head disc and a dim tail,
// `TAIL_GAIN · (1 - t)^TAIL_EXPONENT` along it, so that smooth's mean
// luminance stays within ±15% of classic's.
const TAIL_GAIN: f32 = 0.08;
const TAIL_EXPONENT: f32 = 2.0;
// The radius `RADIUS_FAR + RADIUS_NEAR · (1 - z / 255)` (mirrored in `comets.rs`).
const RADIUS_FAR: f32 = 0.37;
const RADIUS_NEAR: f32 = 0.10;

// 0: no pass; 1: `staradd` (slots 0-511); 2: `staradd2` (0-1023).
fn kind(s: i32) -> i32 {
    if s >= -100 && s <= 899 {
        return 1;
    }
    if s >= 1200 {
        return 2;
    }
    return 0;
}

fn walks(i: i32, s: i32) -> i32 {
    var one = 0;
    if i < 512 && s >= -100 {
        one = min(s, 899) + 101;
    }
    return one + max(0, s - 1199);
}

fn z0(i: i32) -> i32 {
    return (1023 - i) & 255;
}

fn respawns(i: i32, w: i32) -> bool {
    return w >= 1 && ((z0(i) - 2 * (w - 1)) & 255) < 2;
}

fn life(i: i32, w: i32) -> i32 {
    let first = z0(i) / 2 + 1;
    if w < first {
        return 0;
    }
    return (w - first) / 128 + 1;
}

fn limit(s: i32) -> i32 {
    let k = kind(s);
    if k == 1 {
        return max(0, 411 - s);
    }
    if k == 2 && s >= 1499 {
        return max(0, 1024 - 4 * (s - 1498));
    }
    return 0;
}

fn member(m: i32) -> i32 {
    return u.members[m / 4][m % 4];
}

fn mdy(z: i32) -> i32 {
    return i32(muldiv[z / 4][z % 4]);
}

fn mdx(z: i32) -> i32 {
    let k = 256 + z;
    return i32(muldiv[k / 4][k % 4]);
}

// A star index's evaluation (spec §4.1), before the gate and the projection.
struct Star {
    live: bool,
    // the pass's entries, the slot, the pass, the family.
    n: i32,
    i: i32,
    s: i32,
    family: i32,
    // the depth after the pass, the tile.
    z: i32,
    a: i32,
    b: i32,
    // the tiled (X, Y).
    x: i32,
    y: i32,
};

fn star(idx: u32) -> Star {
    var st: Star;
    let ta = u.info.y;
    let tiles = u32((2 * ta + 1) * (u.info.z + 1));
    st.i = i32(idx % STARS);
    let rest = idx / STARS;
    let j = i32(rest % tiles);
    let packed = member(i32(rest / tiles));
    st.s = packed >> 2u;
    st.family = packed & 3;
    st.a = j % (2 * ta + 1) - ta;
    st.b = j / (2 * ta + 1);
    let k = kind(st.s);
    st.n = select(1024, 512, k == 1);
    let w = walks(st.i, st.s);
    st.live = k != 0 && st.i < st.n && !respawns(st.i, w);
    if !st.live {
        return st;
    }
    st.z = (z0(st.i) - 2 * w) & 255;
    let v = xys[offsets[st.i] + u32(life(st.i, w))];
    st.x = (bitcast<i32>(v << 16u) >> 16u) + 1024 * st.a;
    st.y = (bitcast<i32>(v) >> 16u) - 1024 * st.b;
    return st;
}

// ---- classic: the OR grid ----

struct GridOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) planes: vec2<f32>,
};

@vertex
fn vs_grid(@builtin(vertex_index) idx: u32) -> GridOut {
    var out: GridOut;
    // Outside the clip volume: culled.
    out.pos = vec4<f32>(2.0, 2.0, 2.0, 1.0);
    out.planes = vec2<f32>(0.0);
    let st = star(idx);
    if !st.live || st.n - st.i < limit(st.s) {
        return out;
    }
    let row = ((st.y * mdy(st.z)) >> 14u) + 100;
    if row > 99 {
        return out;
    }
    let col = ((st.x * mdx(st.z)) >> 14u) + 160;
    var q = 2 * row;
    if st.family >= 2 {
        q = 398 - 2 * row;
    }
    let original = col >= 0 && col < 320 && q >= 0 && q < 400;
    if (st.a != 0 || st.b != 0) && original {
        return out;
    }
    let cell = vec2<i32>(col - u.grid.x, q - u.grid.y);
    if any(cell < vec2<i32>(0)) || any(cell >= u.grid.zw) {
        return out;
    }
    let size = vec2<f32>(u.grid.zw);
    let c = (vec2<f32>(cell) + 0.5) / size;
    out.pos = vec4<f32>(2.0 * c.x - 1.0, 1.0 - 2.0 * c.y, 0.5, 1.0);
    var p = 3;
    if st.z >= 180 {
        p = 1;
    } else if st.z >= 110 {
        p = 2;
    }
    out.planes = vec2<f32>(f32(p & 1), f32((p >> 1u) & 1));
    return out;
}

@fragment
fn fs_grid(in: GridOut) -> @location(0) vec4<f32> {
    return vec4<f32>(in.planes, 0.0, 0.0);
}

struct FullOut {
    @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_full(@builtin(vertex_index) v: u32) -> FullOut {
    let p = vec2<f32>(f32((v << 1u) & 2u), f32(v & 2u));
    var out: FullOut;
    out.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    return out;
}

fn reference(frag: vec4<f32>) -> vec2<f32> {
    return frag.xy * u.to_ref.xy + u.to_ref.zw;
}

fn colour(entry: i32) -> vec3<f32> {
    return srgb_decode(u.pal[entry].rgb / 63.0);
}

@fragment
fn fs_composite(in: FullOut) -> @location(0) vec4<f32> {
    let r = reference(in.pos);
    // At some sizes pixel centres fall exactly on cell edges (at 320×180,
    // every ninth row and third column), where drivers round differently:
    // a fixed bias of 1/1024 cell keeps every pixel off them.
    let col = i32(floor(r.x + CELL_BIAS));
    let q = i32(floor(r.y / 0.6 + CELL_BIAS));
    var index = 0;
    let cell = vec2<i32>(col - u.grid.x, q - u.grid.y);
    if all(cell >= vec2<i32>(0)) && all(cell < u.grid.zw) {
        let g = textureLoad(grid_tex, cell, 0);
        index = select(0, 1, g.r > 0.5) | select(0, 2, g.g > 0.5);
    }
    let inside = col >= 0 && col < 320;
    // The text on odd scanlines: rows src0 + m at 2(150 - A) + 3 + 2m, m 0 … A - 5.
    let a = u.text.y;
    if u.text.z != 0 && inside && a >= 5 && (q & 1) == 1 {
        let top = 2 * (150 - a) + 3;
        if q >= top && q <= 293 {
            let m = (q - top) / 2;
            let v = textureLoad(text_tex, vec2<i32>(col, u.text.x + m), 0).r;
            index = 4 | i32(v);
        }
    }
    if u.text.w != 0 && inside && q == 298 {
        index = 0;
    }
    return vec4<f32>(colour(index), 1.0);
}

// ---- smooth: the compute pre-pass and the comets ----

fn limit_c(s: i32, f: f32) -> f32 {
    let a = f32(limit(s));
    let b = f32(limit(s + 1));
    if b > a {
        return a;
    }
    return a + f * (b - a);
}

fn project(x: f32, y: f32, d: f32, bottom: bool) -> vec2<f32> {
    let rho = 100.0 + 216.0 * y / d;
    var py = 1.2 * rho - 0.3;
    if bottom {
        py = 239.7 - 1.2 * rho;
    }
    return vec2<f32>(160.0 + 288.0 * x / d, py);
}

// Star `idx`'s comet; opacity 0 (drawn as nothing) when it is culled.
fn comet(idx: u32) -> Comet {
    var c: Comet;
    let st = star(idx);
    if !st.live {
        return c;
    }
    let f = u.misc.x;
    let opacity = clamp(f32(st.n - st.i + 1) - limit_c(st.s, f), 0.0, 1.0);
    if opacity <= 0.0 || st.y >= 0 {
        return c;
    }
    let xf = f32(st.x);
    let yf = f32(st.y);
    let z = f32(st.z) - 2.0 * f;
    let d = 150.0 + 4.0 * z;
    let bottom = st.family >= 2;
    c.head = project(xf, yf, d, bottom);
    c.tail = project(xf, yf, d + 8.0, bottom);
    c.radius = RADIUS_FAR + RADIUS_NEAR * (1.0 - z / 255.0);
    c.z = z;
    let e = c.radius + u.misc.y;
    let lo = min(c.head, c.tail) - e;
    let hi = max(c.head, c.tail) + e;
    let ext = u.extent;
    if hi.x > ext.x && lo.x < ext.z && hi.y > ext.y && lo.y < ext.w {
        c.opacity = opacity;
    }
    return c;
}

// Every star index writes its own slot, culled or not, so the comets are
// drawn in star order every frame. `Max` blending is order-independent in
// exact arithmetic, yet on Dozen (RTX 3090) renders of overlapping 4-sample
// comets drawn in a changing order differ by 1/255 at a few pixels.
@compute @workgroup_size(256)
fn cs_comets(
    @builtin(global_invocation_id) gid: vec3<u32>,
) {
    let idx = gid.x + gid.y * u.sizes.z;
    if idx < u.sizes.x && idx < u.sizes.y {
        comets_out[idx] = comet(idx);
    }
}

struct CometOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) p: vec2<f32>,
    @location(1) @interpolate(flat) head: vec2<f32>,
    @location(2) @interpolate(flat) tail: vec2<f32>,
    // radius, z, opacity.
    @location(3) @interpolate(flat) shape: vec3<f32>,
};

@vertex
fn vs_comet(@builtin(vertex_index) v: u32, @builtin(instance_index) k: u32) -> CometOut {
    let c = comets_in[k];
    var out: CometOut;
    if c.opacity <= 0.0 {
        // A culled star: four equal vertices, no area, no fragments.
        out.pos = vec4<f32>(2.0, 2.0, 0.0, 1.0);
        return out;
    }
    let seg = c.tail - c.head;
    let len = length(seg);
    var dir = vec2<f32>(1.0, 0.0);
    if len > 1e-6 {
        dir = seg / len;
    }
    let nrm = vec2<f32>(-dir.y, dir.x);
    let e = c.radius + u.misc.y;
    var p = c.head - dir * e;
    if v >= 2u {
        p = c.tail + dir * e;
    }
    p += nrm * select(-e, e, (v & 1u) == 1u);
    out.pos = vec4<f32>(p * u.view.xy + u.view.zw, 0.0, 1.0);
    out.p = p;
    out.head = c.head;
    out.tail = c.tail;
    out.shape = vec3<f32>(c.radius, c.z, c.opacity);
    return out;
}

// Entries 1-3 by depth, ramps over [172, 188] (1 ↔ 2) and [102, 118] (2 ↔ 3).
fn depth_colour(z: f32) -> vec3<f32> {
    let p1 = u.pal[1].rgb;
    let p2 = u.pal[2].rgb;
    let p3 = u.pal[3].rgb;
    var c = mix(p3, p2, clamp((z - 102.0) / 16.0, 0.0, 1.0));
    if z >= 145.0 {
        c = mix(p2, p1, clamp((z - 172.0) / 16.0, 0.0, 1.0));
    }
    return srgb_decode(c / 63.0);
}

@fragment
fn fs_comet(in: CometOut) -> @location(0) vec4<f32> {
    let seg = in.tail - in.head;
    let l2 = dot(seg, seg);
    var t = 0.0;
    if l2 > 1e-12 {
        t = clamp(dot(in.p - in.head, seg) / l2, 0.0, 1.0);
    }
    let d = distance(in.p, in.head + seg * t);
    let cover = clamp(0.5 + (in.shape.x - d) / u.misc.y, 0.0, 1.0);
    let head = clamp(0.5 + (in.shape.x - distance(in.p, in.head)) / u.misc.y, 0.0, 1.0);
    let k = max(head, cover * TAIL_GAIN * pow(1.0 - t, TAIL_EXPONENT)) * in.shape.z;
    return vec4<f32>(depth_colour(in.shape.y) * k, k);
}

fn ink_at(c: vec2<i32>) -> u32 {
    if c.x < 0 || c.x >= 320 || c.y < u.text.x || c.y >= 200 {
        return 0u;
    }
    return textureLoad(text_tex, c, 0).r;
}

// The 50% panel over the window, its vertical edges feathered out over
// `FEATHER` units past columns 0 and 320 (a hard edge would cut through the
// stars beside it), and the sharp-bilinear ink over the 320 columns (spec
// §4.5), premultiplied.
const FEATHER: f32 = 16.0;

@fragment
fn fs_text(in: FullOut) -> @location(0) vec4<f32> {
    let r = reference(in.pos);
    let a = u.misc.z;
    let fade = u.misc.w;
    let top = 0.6 * (303.0 - 2.0 * a);
    if fade <= 0.0 || r.x < -FEATHER || r.x >= 320.0 + FEATHER || r.y < top || r.y >= 176.4 {
        return vec4<f32>(0.0);
    }
    // The source position, texel centres at half units.
    let m = (r.y / 0.6 - (303.0 - 2.0 * a)) / 2.0;
    let sp = vec2<f32>(r.x, f32(u.text.x) + m) - 0.5;
    let base = vec2<i32>(floor(sp));
    let w = sp - floor(sp);
    var ink = 0.0;
    var col = vec3<f32>(0.0);
    // The bilinear ink's gradient, in source columns and rows.
    var grad = vec2<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        let o = vec2<i32>(k & 1, k >> 1u);
        let v = ink_at(base + o);
        let wx = select(1.0 - w.x, w.x, o.x == 1);
        let wy = select(1.0 - w.y, w.y, o.y == 1);
        let weight = wx * wy * select(0.0, 1.0, v != 0u);
        ink += weight;
        col += weight * colour(4 + i32(v));
        let on = select(0.0, 1.0, v != 0u);
        grad.x += select(-1.0, 1.0, o.x == 1) * wy * on;
        grad.y += select(-1.0, 1.0, o.y == 1) * wx * on;
    }
    if ink > 0.0 {
        col /= ink;
    }
    // One output pixel in source units: `px` columns across, `px / 1.2`
    // rows down (a source row is 1.2 units); the AA width weights them by
    // the direction the ink changes in.
    let px = u.misc.y;
    let g = abs(grad);
    var aa = px;
    if g.x + g.y > 1e-6 {
        aa = dot(g, vec2<f32>(px, px / 1.2)) / (g.x + g.y);
    }
    let inside = select(0.0, 1.0, r.x >= 0.0 && r.x < 320.0);
    let alpha = smoothstep(0.5 - aa, 0.5 + aa, ink) * fade * inside;
    let edge = smoothstep(-FEATHER, 0.0, r.x) * (1.0 - smoothstep(320.0, 320.0 + FEATHER, r.x));
    let panel = 0.5 * fade * edge;
    return vec4<f32>(col * alpha, 1.0 - (1.0 - panel) * (1.0 - alpha));
}
