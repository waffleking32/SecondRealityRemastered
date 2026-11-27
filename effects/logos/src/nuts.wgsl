// The `endlogo-3d` experiment (review round 4): ENDLOGO's two chamfered hex nuts ray-marched as
// a signed-distance scene at the pose fitted to the painting (`nuts.rs` holds the CPU model and
// the constants; `nuts_pass.rs` writes `U` and the letters' table).
//
// Three passes. The camera never moves, so the first two run only when the output size changes:
// `fs_geometry` marches one ray through each pixel's centre and stores its surface (normal,
// ambient occlusion, nut, material, distance) in a float target; `cs_edges` marks the pixels
// whose 3×3 neighbourhood shows an edge (silhouette, material, depth or normal step) and
// stores four more surfaces inside each. `fs_shade` runs every frame: it lights the stored
// surfaces (the key light sweeps, so only its soft shadow is marched per frame) and averages an
// edge pixel's five.
//
// World: camera at the origin looking down −Z, units of the CREW nut's apothem. A nut's object
// point q maps to p = scale·R·q + t. Colours are linear light; the part's fade is applied to the
// display value (`fade::art_fade`), as the picture's.

const PI: f32 = 3.14159265358979;
const TAU: f32 = 6.28318530717959;
const SQRT3: f32 = 1.7320508;
// The nut's bounding sphere in apothems: the hex corner (1/cos 30°) and the half height.
const BOUND: f32 = 1.2133;
// The materials.
const BODY: f32 = 0.0;
const LETTER: f32 = 1.0;
const THREAD: f32 = 2.0;
// Fillets (apothems): the hex's vertical corners, the chamfer's edges, the letters' rims and
// floors, the bore's rim. A blend `smax(a, b, k)` of two planes whose normals are φ apart rounds
// a band k / sin(φ/2) wide. Review round 5: every band at most one of the painting's pixels on
// the CREW nut (0.0101 apothems), as its edges are painted (`nuts.rs`,
// `the_fillets_are_the_paintings`); round 4's were up to 0.046 (R_CORNER 0.02, R_CHAMFER 0.012,
// R_BORE 0.008).
const R_CORNER: f32 = 0.004;
const R_CHAMFER: f32 = 0.0025;
const R_LETTER: f32 = 0.006;
const R_BORE: f32 = 0.003;

struct Nut {
    // Columns of R (object axes in the world), as rows: q = (Rᵀ (p − t)) / scale.
    c0: vec4<f32>,
    c1: vec4<f32>,
    c2: vec4<f32>,
    // xyz: t; w: scale.
    t: vec4<f32>,
};

struct U {
    // [kx, ky, cx, cy]: screen units = pixel·k + c (`pass::transform`, ENDLOGO).
    view: vec4<f32>,
    // focal length (units), half height, end-face radius, chamfer slope (tan 60°).
    cam: vec4<f32>,
    // countersink rim radius, thread root radius, thread depth, pitch.
    bore: vec4<f32>,
    // x: engraving depth; y: radians per output pixel; zw: unused.
    misc: vec4<f32>,
    // xyz: toward the key light (unit); w: unused.
    key: vec4<f32>,
    // xy: the fade (k, t), display = mix(k, shaded, t); zw: the output size in pixels.
    fade: vec4<f32>,
    nuts: array<Nut, 2>,
    // Per lamp (`nuts::LAMPS`, `nuts::Lamp::frame`): its axis (xyz) and the lobe's σ along
    // the streak (w, radians); the streak's direction (xyz) and the σ across it (w); its colour
    // times its peak.
    lamps: array<vec4<f32>, 24>,
};

// The studio's lamps (`nuts::LAMPS`).
const N_LAMPS: i32 = 8;

@group(0) @binding(0) var<uniform> u: U;
// [0, 12): per nut and face (nut·6 + face) its letters' pieces (first, count, 0, 0); then 5
// entries a piece: the ring (cx, cz, r, w; w < 0: none) and four half-planes (a, b, c, 0).
@group(0) @binding(1) var<storage, read> table: array<vec4<f32>>;
@group(1) @binding(0) var gbuf: texture_2d<f32>;
// The edge pass's output (`cs_edges`, written once per size): how many edge pixels, each
// pixel's edge index (NONE: not an edge, or past the capacity), and four subsample surfaces an
// edge pixel, encoded as the geometry buffer.
@group(2) @binding(0) var<storage, read_write> edge_count: atomic<u32>;
@group(2) @binding(1) var<storage, read_write> edge_index_rw: array<u32>;
@group(2) @binding(2) var<storage, read_write> edge_subs_rw: array<vec4<f32>>;
@group(3) @binding(0) var<storage, read> edge_index: array<u32>;
@group(3) @binding(1) var<storage, read> edge_subs: array<vec4<f32>>;
const NONE: u32 = 0xffffffffu;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn smax(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return max(a, b) + h * h * k * 0.25;
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return min(a, b) - h * h * k * 0.25;
}

// ---- Geometry ----

// The letters on (nut, face) at face coordinates (s, z): a distance bound, negative inside.
fn letters(nut: i32, face: i32, p: vec2<f32>) -> f32 {
    let e = table[nut * 6 + face];
    let first = i32(e.x);
    let count = i32(e.y);
    var g = 1e9;
    for (var k = 0; k < count; k++) {
        let at = 12 + 5 * (first + k);
        let ring = table[at];
        var d = -1e9;
        if (ring.w >= 0.0) {
            d = abs(length(p - ring.xy) - ring.z) - ring.w;
        }
        for (var j = 1; j <= 4; j++) {
            let pl = table[at + j];
            d = max(d, dot(pl.xy, p) + pl.z);
        }
        g = min(g, d);
    }
    return g;
}

// One nut in its object frame: (distance in apothems, material).
// `threaded` false: the bore a plain cylinder at the thread's root radius (the soft shadows'
// scene, see `soft_shadow`).
fn nut_map(q: vec3<f32>, nut: i32, threaded: bool) -> vec2<f32> {
    let half = u.cam.y;
    let ang = atan2(q.y, q.x);
    let sector = round(ang / (PI / 3.0));
    let a0 = sector * (PI / 3.0);
    let n0 = vec2<f32>(cos(a0), sin(a0));
    let n1 = vec2<f32>(cos(a0 + PI / 3.0), sin(a0 + PI / 3.0));
    let n2 = vec2<f32>(cos(a0 - PI / 3.0), sin(a0 - PI / 3.0));
    let d0 = dot(q.xy, n0) - 1.0;
    let hex = smax(d0, max(dot(q.xy, n1), dot(q.xy, n2)) - 1.0, R_CORNER);
    let r = length(q.xy);
    let az = abs(q.z);
    let cone = (r - u.cam.z - (half - az) * u.cam.w) * 0.5;
    var d = smax(smax(hex, cone, R_CHAMFER), az - half, R_CHAMFER);
    var mat = BODY;

    // The bore: a 60° internal thread (flanks at tan 60° radial per axial), its root and crest
    // flats, under a 45° countersink from the rim. The helix: the phase advances one pitch a
    // turn. Distance scaled by 1/2 for the flanks' slope.
    let rim = u.bore.x;
    if (r < rim + 0.05) {
        let pitch = u.bore.w;
        let ph = fract(q.z / pitch - ang / TAU);
        let e = abs(ph - 0.5) * pitch;
        var rs = u.bore.y;
        if (threaded) {
            rs -= clamp((e - pitch / 16.0) * SQRT3, 0.0, u.bore.z);
        }
        rs = max(rs, rim - (half - az));
        let hole = (rs - r) * 0.5;
        if (hole > d) {
            mat = THREAD;
        }
        d = smax(d, hole, R_BORE);
    }

    // The engraved letters on this face.
    let face = (i32(sector) + 6) % 6;
    if (table[nut * 6 + face].y > 0.0 && d0 > -0.08 && d0 < 0.1) {
        let fp = vec2<f32>(dot(q.xy, vec2<f32>(-n0.y, n0.x)), q.z);
        let g = letters(nut, face, fp);
        let carve = smin(-g, d0 + u.misc.x, R_LETTER);
        if (g < 0.0 && d0 < -0.002) {
            mat = LETTER;
        }
        d = smax(d, carve, R_LETTER);
    }
    return vec2<f32>(d, mat);
}

fn to_object(p: vec3<f32>, n: Nut) -> vec3<f32> {
    let v = p - n.t.xyz;
    return vec3<f32>(dot(n.c0.xyz, v), dot(n.c1.xyz, v), dot(n.c2.xyz, v)) / n.t.w;
}

// The scene: (distance, material, nut).
fn map_scene(p: vec3<f32>, threaded: bool) -> vec3<f32> {
    var best = vec3<f32>(1e9, BODY, 0.0);
    for (var i = 0; i < 2; i++) {
        let n = u.nuts[i];
        let far = length(p - n.t.xyz) - BOUND * n.t.w;
        if (far > 0.05) {
            if (far < best.x) {
                best = vec3<f32>(far, BODY, f32(i));
            }
            continue;
        }
        let h = nut_map(to_object(p, n), i, threaded);
        let d = h.x * n.t.w;
        if (d < best.x) {
            best = vec3<f32>(d, h.y, f32(i));
        }
    }
    return best;
}

fn map(p: vec3<f32>) -> vec3<f32> {
    return map_scene(p, true);
}

fn dist(p: vec3<f32>) -> f32 {
    return map(p).x;
}

// The ray's span over the two bounding spheres: (enter, leave); leave < 0: misses both.
fn span(o: vec3<f32>, d: vec3<f32>) -> vec2<f32> {
    var s = vec2<f32>(1e9, -1.0);
    for (var i = 0; i < 2; i++) {
        let n = u.nuts[i];
        let c = n.t.xyz - o;
        let b = dot(d, c);
        let r = BOUND * n.t.w + 0.01;
        let h = b * b - dot(c, c) + r * r;
        if (h > 0.0) {
            let sq = sqrt(h);
            s = vec2<f32>(min(s.x, b - sq), max(s.y, b + sq));
        }
    }
    s.x = max(s.x, 0.0);
    return s;
}

fn ray_dir(px: vec2<f32>) -> vec3<f32> {
    let s = px * u.view.xy + u.view.zw;
    let f = u.cam.x;
    return normalize(vec3<f32>((s.x - 160.0) / f, (120.0 - s.y) / f, -1.0));
}

struct Hit {
    t: f32,
    mat: f32,
    hit: bool,
};

// Marches `d` over [t0, t1] (clipped to the bounding spheres).
fn march_in(d: vec3<f32>, t0: f32, t1: f32) -> Hit {
    var out = Hit(0.0, BODY, false);
    let s = span(vec3<f32>(0.0), d);
    let end = min(s.y, t1);
    if (end < 0.0) {
        return out;
    }
    let pix = u.misc.y;
    var t = max(s.x, t0);
    for (var i = 0; i < 192; i++) {
        let h = map(d * t);
        if (h.x < 0.25 * pix * t) {
            out = Hit(t, h.y, true);
            break;
        }
        t += h.x;
        if (t > end) {
            break;
        }
    }
    return out;
}

fn march(d: vec3<f32>) -> Hit {
    return march_in(d, 0.0, 1e9);
}

fn normal_at(p: vec3<f32>, t: f32) -> vec3<f32> {
    let e = max(1.0 * u.misc.y * t, 8e-4);
    let k = vec2<f32>(1.0, -1.0);
    return normalize(
        k.xyy * dist(p + k.xyy * e) + k.yyx * dist(p + k.yyx * e) + k.yxy * dist(p + k.yxy * e)
            + k.xxx * dist(p + k.xxx * e),
    );
}

fn occlusion(p: vec3<f32>, n: vec3<f32>) -> f32 {
    var occ = 0.0;
    var w = 1.0;
    for (var i = 1; i <= 5; i++) {
        let h = 0.012 + 0.035 * f32(i);
        occ += (h - dist(p + n * h)) * w;
        w *= 0.7;
    }
    return clamp(1.0 - 2.2 * occ, 0.0, 1.0);
}

fn soft_shadow(p: vec3<f32>, l: vec3<f32>) -> f32 {
    let s = span(p, l);
    if (s.y < 0.0) {
        return 1.0;
    }
    // Marched through the scene without the thread's crests (a plain bore at the root radius;
    // the bore's own surfaces are lit by `bore_light`). The penumbra comes from the ray's
    // closest approach between two steps (Aaltonen's estimate), not just at the steps, so it
    // does not band where the steps fall. The steps are at least 0.004 apothems (about five
    // pixels on the CREW nut at 4K; review round 5's lower key grazes C R and the lower faces,
    // where finer steps crept along the surface at 1.2 ms a frame more).
    var res = 1.0;
    var t = 0.01;
    var ph = 1e10;
    for (var i = 0; i < 96; i++) {
        let h = map_scene(p + l * t, false).x;
        let y = h * h / (2.0 * ph);
        let d = sqrt(max(h * h - y * y, 0.0));
        res = min(res, 6.0 * d / max(t - y, 1e-4));
        ph = h;
        t += clamp(h, 0.004, 0.12);
        if (t > s.y || res < 0.002) {
            break;
        }
    }
    let r = clamp(res, 0.0, 1.0);
    return r * r * (3.0 - 2.0 * r);
}

// ---- Octahedral normals (the geometry buffer) ----

fn oct_wrap(v: vec2<f32>) -> vec2<f32> {
    return (1.0 - abs(v.yx)) * select(vec2<f32>(-1.0), vec2<f32>(1.0), v >= vec2<f32>(0.0));
}

fn oct_encode(n: vec3<f32>) -> vec2<f32> {
    let m = n / (abs(n.x) + abs(n.y) + abs(n.z));
    if (m.z >= 0.0) {
        return m.xy;
    }
    return oct_wrap(m.xy);
}

fn oct_decode(e: vec2<f32>) -> vec3<f32> {
    var n = vec3<f32>(e, 1.0 - abs(e.x) - abs(e.y));
    if (n.z < 0.0) {
        n = vec3<f32>(oct_wrap(n.xy), n.z);
    }
    return normalize(n);
}

// ---- Shading ----

fn hash3(p: vec3<f32>) -> f32 {
    let q = fract(p * vec3<f32>(0.1031, 0.1030, 0.0973));
    let r = q + dot(q, q.yxz + 33.33);
    return fract((r.x + r.y) * r.z);
}

fn noise3(p: vec3<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let w = f * f * (3.0 - 2.0 * f);
    let a = mix(hash3(i), hash3(i + vec3<f32>(1.0, 0.0, 0.0)), w.x);
    let b = mix(hash3(i + vec3<f32>(0.0, 1.0, 0.0)), hash3(i + vec3<f32>(1.0, 1.0, 0.0)), w.x);
    let c = mix(hash3(i + vec3<f32>(0.0, 0.0, 1.0)), hash3(i + vec3<f32>(1.0, 0.0, 1.0)), w.x);
    let d = mix(hash3(i + vec3<f32>(0.0, 1.0, 1.0)), hash3(i + vec3<f32>(1.0, 1.0, 1.0)), w.x);
    return mix(mix(a, b, w.y), mix(c, d, w.y), w.z);
}

// The letters' floors: dark blue-grey polished metal, as painted (review round 5, ruling
// R5-E1, which took out round 4's marbled veins). A soft gradient over the face, noise a
// letter's stroke or two across in the nut's frame `q`, and faint brushed lines along the
// strokes: the iso-lines of the letters' distance `g`, so they follow each stroke's edges.
// `blur`: how far `g` moves across one pixel; where that nears a line's spacing the lines give
// way to their mean, as a filtered texture.
fn floor_tone(q: vec3<f32>, g: f32, blur: f32) -> vec3<f32> {
    let soft = 0.15 + 1.6 * noise3(q * 6.0 + vec3<f32>(1.7, 4.1, 2.3));
    let x = g * BRUSH_FREQ;
    let line = noise3(vec3<f32>(x, q.z * 3.0, 0.5)) * 2.0 - 1.0;
    let brush = 1.0 + BRUSH * line * (1.0 - smoothstep(0.25, 0.75, blur * BRUSH_FREQ));
    return FLOOR * soft * brush;
}

// The floors' mean tone (linear): the painted letters' violet-grey, (44, 47, 63) on average.
const FLOOR: vec3<f32> = vec3<f32>(0.023, 0.024, 0.042);
// How much of the body's satin light the letters' walls take over their dark tone, and the
// polished walls' reflection of the fill light, a broad sheen: the painting's thin light rims
// along the strokes' upper edges, on the unlit faces too.
const WALL: f32 = 0.55;
const RIM: vec3<f32> = vec3<f32>(0.08, 0.08, 0.09);
// The brushed lines: about this many a unit of the letters' distance (a stroke's half-width,
// 0.047 apothems, holds 14), at most this much lighter or darker.
const BRUSH_FREQ: f32 = 300.0;
const BRUSH: f32 = 0.08;

// The lamps the letters' floors reflect (review round 5: the painting's highlights in the
// text), in the reflected direction `r`. Each is a long narrow lobe, so a flat floor reflects
// it as a streak along its stroke (`nuts::Lamp::frame`), with a softer glow around the core.
// Both are widened on each axis by `blur`, the angle the reflection sweeps across the pixel,
// with their energy kept: on a flat floor that is the pixel's own angle, far under a lobe; on
// a fillet, whose normal turns within a pixel, a lobe spreads to a faint band instead of
// lighting the pixels whose one sample caught it.
fn lamps(r: vec3<f32>, blur: f32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    let b2 = blur * blur;
    for (var i = 0; i < N_LAMPS; i++) {
        let a = u.lamps[3 * i];
        let t = u.lamps[3 * i + 1];
        if (dot(r, a.xyz) <= 0.0) {
            continue;
        }
        let x = dot(r, t.xyz);
        let y = dot(r, cross(a.xyz, t.xyz));
        let sa = a.w * a.w;
        let sc = t.w * t.w;
        let ga = GLOW_SCALE * GLOW_SCALE * sa;
        let gc = GLOW_SCALE * GLOW_SCALE * sc;
        let k = x * x / (sa + b2) + y * y / (sc + b2);
        let core = sqrt(sa * sc / ((sa + b2) * (sc + b2))) * exp(-0.5 * pow(k, 1.5));
        let glow = sqrt(ga * gc / ((ga + b2) * (gc + b2)))
            * exp(-0.5 * (x * x / (ga + b2) + y * y / (gc + b2)));
        c += u.lamps[3 * i + 2].rgb * (core + GLOW * glow);
    }
    return c;
}

// Around each streak's core a softer glow, this many times as wide, at this fraction of its
// peak. The core falls off faster than a Gaussian (`exp(−k^1.5 / 2)` for `k` the squared
// distance in σ), so it reads as a crisp streak in its glow.
const GLOW_SCALE: f32 = 2.2;
const GLOW: f32 = 0.08;

// The studio the metal reflects: dark below and behind, a soft light in front, the sky
// overhead, as (base, front, sky) colours (review round 5, ruling R5-E1, fitted to the
// painting's faces: `the_faces_take_the_paintings_tones`). The satin body takes a deep blue
// sky and no front light, so the faces turned up (the CREW nut's end face, the chamfers) read
// dark navy as painted; the bore's polished steel takes a pale grey sky and reads bright.
fn studio(r: vec3<f32>, base: vec3<f32>, front: vec3<f32>, sky: vec3<f32>) -> vec3<f32> {
    let f = smoothstep(0.1, 0.9, r.z) * (0.55 + 0.45 * clamp(r.y + 0.3, 0.0, 1.0));
    return base + f * front + smoothstep(-0.1, 0.8, r.y) * sky;
}
const BODY_BASE: vec3<f32> = vec3<f32>(0.0, 0.0, 0.034);
const BODY_FRONT: vec3<f32> = vec3<f32>(0.0, 0.0, 0.0);
const BODY_SKY: vec3<f32> = vec3<f32>(0.102, 0.269, 0.51);
const BORE_BASE: vec3<f32> = vec3<f32>(0.04, 0.095, 0.19);
const BORE_FRONT: vec3<f32> = vec3<f32>(0.047, 0.0, 0.003);
const BORE_SKY: vec3<f32> = vec3<f32>(0.7, 0.57, 0.42);

// The lights (review round 5: fitted with the studio to the painting's faces). The key
// (`nuts::KEY`, from the right, a little in front and below) lights E W, R E and T U and the
// lower chamfers and only grazes the CREW nut's end face; the fill, a blue sky light from the
// upper left and front, unshadowed (occlusion only), is all that lights C R, F U and the end
// face; the bounce comes up from below onto the lower chamfers.
const KEY: vec3<f32> = vec3<f32>(0.338, 0.367, 0.377);
const FILL_DIR: vec3<f32> = vec3<f32>(-0.55, 0.62, 0.56);
const FILL: vec3<f32> = vec3<f32>(0.0, 0.043, 0.081);
const BOUNCE_DIR: vec3<f32> = vec3<f32>(0.0, -1.0, 0.15);
const BOUNCE: vec3<f32> = vec3<f32>(0.036, 0.1, 0.17);
// The satin's diffuse darkens toward a grazing view (Minnaert, `n·v` to this power): the
// painting's R E face, seen edge on, is darker than E W under the same light.
const MINNAERT: f32 = 0.3;
const BODY_ALBEDO: vec3<f32> = vec3<f32>(0.55, 0.58, 0.64);

// The key light's visibility at a surface point: its soft shadow, faded out as the light grazes.
// Light reaching a point in the bore (object frame `q`) along the object-frame direction `lo`:
// the light must leave through the end face without crossing the bore's wall (the root
// cylinder, widened by the countersink). Sixteen points at fixed fractions of the way to the end
// face give the narrowest margin to the wall, as a penumbra: a smooth function of the point, so
// it does not band as a marched shadow does on the concave wall. Other occluders are ignored.
fn bore_light(q: vec3<f32>, lo: vec3<f32>) -> f32 {
    let half = u.cam.y;
    if (abs(lo.z) < 1e-4) {
        return 0.0;
    }
    let tp = (sign(lo.z) * half - q.z) / lo.z;
    var res = 1.0;
    for (var i = 1; i <= 16; i++) {
        let t = tp * f32(i) / 16.0;
        let x = q + lo * t;
        let allowed = max(u.bore.y, u.bore.x - (half - abs(x.z)));
        res = min(res, 6.0 * (allowed - length(x.xy)) / (t + 0.01));
    }
    let r = clamp(res, 0.0, 1.0);
    return r * r * (3.0 - 2.0 * r);
}

fn key_shadow(p: vec3<f32>, n: vec3<f32>, t: f32, mat: f32, nut: i32) -> f32 {
    let l = u.key.xyz;
    let ndl = dot(n, l);
    if (ndl <= 0.0) {
        return 0.0;
    }
    let fade = smoothstep(0.0, 0.08, ndl);
    if (mat > 1.5) {
        let nn = u.nuts[nut];
        let lo = vec3<f32>(dot(nn.c0.xyz, l), dot(nn.c1.xyz, l), dot(nn.c2.xyz, l));
        return bore_light(to_object(p, nn), lo) * fade;
    }
    // Off the surface by the hit tolerance and then some, so the march never shadows the
    // surface it starts on (acne at the grazing key light).
    return soft_shadow(p + n * (0.004 + 2.0 * u.misc.y * t), l) * fade;
}

// Shades a surface; `sh` is its key-light visibility (`key_shadow`); `nl` the length of its
// pixel's mean normal (`normal_spread`).
fn shade(
    px_dir: vec3<f32>,
    t: f32,
    mat: f32,
    n: vec3<f32>,
    ao: f32,
    nut: i32,
    sh: f32,
    nl: f32,
) -> vec3<f32> {
    let p = px_dir * t;
    let v = -px_dir;
    let l = u.key.xyz;
    let ndl = max(dot(n, l), 0.0);
    let fill_l = normalize(FILL_DIR);
    let fill = FILL * (0.35 + 0.65 * max(dot(n, fill_l), 0.0)) * ao;
    let h = normalize(l + v);
    let ndh = max(dot(n, h), 0.0);
    let fres = 0.04 + 0.96 * pow(1.0 - max(dot(n, v), 0.0), 5.0);
    // Blue-grey satin metal, a little of the studio in it; the machined thread polished,
    // mostly reflection, so the bore reads bright as in the painting and the thread's flanks
    // band light and dark.
    let r = reflect(px_dir, n);
    let nn = u.nuts[nut];
    let q = to_object(p, nn);
    let bl = normalize(BOUNCE_DIR);
    var ks = 0.12;
    var ex = 36.0;
    var kd = 1.0;
    var limb = pow(max(dot(n, v), 0.05), MINNAERT);
    var env = (0.08 + 0.25 * fres) * studio(r, BODY_BASE, BODY_FRONT, BODY_SKY) * ao;
    var bounce = BOUNCE * max(dot(n, bl), 0.0) * ao;
    if (mat > 1.5) {
        ks = 0.3;
        ex = 60.0;
        kd = 0.6;
        limb = 1.0;
        // In the bore, light and reflections reach only along the ways out through either end
        // (`bore_light`): the far wall seen from above reflects the sky, a bore seen from below
        // reflects its own wall and stays dark.
        let ro = vec3<f32>(dot(nn.c0.xyz, r), dot(nn.c1.xyz, r), dot(nn.c2.xyz, r));
        // Where the thread's normal turns within the pixel (a crest's edge, `nl` < 1) its sharp
        // reflection gives way, or the crests' edges glint as dotted lines.
        env = studio(r, BORE_BASE, BORE_FRONT, BORE_SKY) * bore_light(q, ro) * pow(nl, 32.0);
        let bo = vec3<f32>(dot(nn.c0.xyz, bl), dot(nn.c1.xyz, bl), dot(nn.c2.xyz, bl));
        bounce = BOUNCE * max(dot(n, bl), 0.0) * bore_light(q, bo);
    }
    let satin = BODY_ALBEDO * kd * limb * (KEY * ndl * sh + fill + bounce)
        + (ks + 0.3 * fres) * pow(ndh, ex) * (ex + 8.0) / 40.0 * KEY * sh + env;
    if (mat < 0.5 || mat > 1.5) {
        return satin;
    }
    // The letters: dark polished floors, bare walls. The floors reflect the studio's lamps
    // (the painting's streaks) over their own dark tone; the streaks fade out over the last
    // 0.025 apothems to the walls (`g`, the letters' distance), where the floor's fillet turns
    // the reflection and the lamps' blur would leave a seam of single bright pixels.
    // The lookup's move across the pixel: its footprint on the surface (the side of a square of
    // its area, stretched where the surface is seen edge on), and the reflected ray's turn,
    // twice the normals' spread.
    let foot = u.misc.y * t / sqrt(max(abs(dot(n, v)), 0.0025));
    let spread = sqrt(max(2.0 * (1.0 - nl), 0.0));
    let sector = round(atan2(q.y, q.x) / (PI / 3.0));
    let a0 = sector * (PI / 3.0);
    let face = (i32(sector) + 6) % 6;
    let g = letters(nut, face, vec2<f32>(dot(q.xy, vec2<f32>(-sin(a0), cos(a0))), q.z));
    let tone = floor_tone(q, g, foot / nn.t.w) * (0.4 + 0.6 * ao);
    // No highlight of the key light itself: the key now lies almost where E W's floor reflects
    // (review round 5), and the painting's highlights are the lamps'.
    let chrome = vec3<f32>(0.02, 0.02, 0.03) * (KEY * ndl * sh + fill) + tone
        + lamps(r, u.misc.y + 2.0 * spread) * (0.4 + 0.6 * ao) * smoothstep(0.008, 0.025, -g);
    // The walls are the same dark metal with the body's satin light on it, so the wall that
    // faces a light reads as a thin bright rim along the letter, as painted, and the one turned
    // away stays dark: by how far the normal (in the nut's frame) turns from the face's toward
    // the wall's.
    let no = vec3<f32>(dot(nn.c0.xyz, n), dot(nn.c1.xyz, n), dot(nn.c2.xyz, n));
    let wall = 1.0 - smoothstep(0.35, 0.85, dot(no, vec3<f32>(cos(a0), sin(a0), 0.0)));
    let rim = RIM * pow(max(dot(r, fill_l), 0.0), 2.0) * ao;
    return mix(chrome, tone + WALL * satin + rim, wall);
}

// One ray's surface, encoded as the geometry buffer: (oct normal xy, occlusion, code), code −1
// for a miss, else nut·64 + material·16 + t. `t0`, `t1` bound the march.
fn encode_ray(px: vec2<f32>, t0: f32, t1: f32) -> vec4<f32> {
    let d = ray_dir(px);
    let hit = march_in(d, t0, t1);
    if (!hit.hit) {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }
    let p = d * hit.t;
    let n = normal_at(p, hit.t);
    let nut = map(p).z;
    return vec4<f32>(oct_encode(n), occlusion(p, n), nut * 64.0 + hit.mat * 16.0 + hit.t);
}

// ---- Pass 1: the geometry buffer ----

@fragment
fn fs_geometry(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return encode_ray(pos.xy, 0.0, 1e9);
}

// ---- Pass 2: shading ----

struct Surface {
    hit: bool,
    n: vec3<f32>,
    ao: f32,
    nut: f32,
    mat: f32,
    t: f32,
};

fn surface(px: vec2<i32>) -> Surface {
    let size = vec2<i32>(u.fade.zw);
    return decode_surface(textureLoad(gbuf, clamp(px, vec2<i32>(0), size - 1), 0));
}

fn decode_surface(g: vec4<f32>) -> Surface {
    if (g.w < 0.0) {
        return Surface(false, vec3<f32>(0.0), 0.0, 0.0, 0.0, 0.0);
    }
    let nut = floor(g.w / 64.0);
    let rest = g.w - nut * 64.0;
    let mat = floor(rest / 16.0);
    return Surface(true, oct_decode(g.xy), g.z, nut, mat, rest - mat * 16.0);
}

fn differs(a: Surface, b: Surface, pix_t: f32) -> bool {
    if (a.hit != b.hit) {
        return true;
    }
    if (!a.hit) {
        return false;
    }
    return a.nut != b.nut || a.mat != b.mat || abs(a.t - b.t) > 0.01 + 3.0 * pix_t
        || dot(a.n, b.n) < 0.9;
}

// Rotated-grid offsets inside the pixel, with the centre the fifth sample.
const SS: array<vec2<f32>, 4> = array<vec2<f32>, 4>(
    vec2<f32>(0.125, 0.375),
    vec2<f32>(-0.375, 0.125),
    vec2<f32>(-0.125, -0.375),
    vec2<f32>(0.375, -0.125),
);

// ---- Pass 2: the edges (once per size) ----

// A pixel is an edge where its 3×3 neighbourhood differs (`differs`). An edge pixel takes the
// next slot, while there are slots, and its four rotated-grid samples are marched there. They
// search only around the neighbourhood's depths: no surface lies nearer than its nearest by
// more than the margin, and a ray that misses stops soon after its farthest instead of creeping
// along a silhouette.
@compute @workgroup_size(8, 8)
fn cs_edges(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<u32>(u.fade.zw);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let ip = vec2<i32>(id.xy);
    let at = id.y * size.x + id.x;
    let c = surface(ip);
    var edge = false;
    let pix_t = u.misc.y * c.t;
    var lo = 1e9;
    var hi = -1.0;
    if (c.hit) {
        lo = c.t;
        hi = c.t;
    }
    for (var j = -1; j <= 1; j++) {
        for (var i = -1; i <= 1; i++) {
            if (i != 0 || j != 0) {
                let o = surface(ip + vec2<i32>(i, j));
                edge = edge || differs(c, o, pix_t);
                if (o.hit) {
                    lo = min(lo, o.t);
                    hi = max(hi, o.t);
                }
            }
        }
    }
    edge_index_rw[at] = NONE;
    if (!edge) {
        return;
    }
    let slot = atomicAdd(&edge_count, 1u);
    if (4u * slot + 3u >= arrayLength(&edge_subs_rw)) {
        return;
    }
    edge_index_rw[at] = slot;
    let centre = vec2<f32>(id.xy) + 0.5;
    for (var k = 0u; k < 4u; k++) {
        edge_subs_rw[4u * slot + k] = encode_ray(centre + SS[k], lo - 0.08, hi + 0.15);
    }
}

// ---- Pass 3: shading (every frame) ----

fn shade_surface(d: vec3<f32>, s: Surface, c: Surface, c_sh: f32, nl: f32) -> vec3<f32> {
    if (!s.hit) {
        return vec3<f32>(0.0);
    }
    // On the centre's surface (same nut and material, within 0.03 in depth) a sample takes the
    // centre's shadow; elsewhere it marches its own.
    var sh = c_sh;
    if (!(c.hit && s.nut == c.nut && s.mat == c.mat && abs(s.t - c.t) < 0.03)) {
        sh = key_shadow(d * s.t, s.n, s.t, s.mat, i32(s.nut));
    }
    return shade(d, s.t, s.mat, s.n, s.ao, i32(s.nut), sh, nl);
}

// The length of the mean of the centre's normal and its four neighbours' on the same surface
// (same nut and material, within 0.03 in depth): 1 where the surface is flat across the pixel,
// less where it bends within a pixel or two.
fn normal_spread(ip: vec2<i32>, c: Surface) -> f32 {
    var sum = c.n;
    var count = 1.0;
    let near = array<vec2<i32>, 4>(
        vec2<i32>(1, 0),
        vec2<i32>(-1, 0),
        vec2<i32>(0, 1),
        vec2<i32>(0, -1),
    );
    for (var k = 0; k < 4; k++) {
        let o = surface(ip + near[k]);
        if (o.hit && o.nut == c.nut && o.mat == c.mat && abs(o.t - c.t) < 0.03) {
            sum += o.n;
            count += 1.0;
        }
    }
    return length(sum) / count;
}

@fragment
fn fs_shade(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let ip = vec2<i32>(pos.xy);
    let c = surface(ip);
    var col = vec3<f32>(0.0);
    let d = ray_dir(pos.xy);
    var c_sh = 0.0;
    var nl = 1.0;
    if (c.hit) {
        nl = normal_spread(ip, c);
        c_sh = key_shadow(d * c.t, c.n, c.t, c.mat, i32(c.nut));
        col = shade(d, c.t, c.mat, c.n, c.ao, i32(c.nut), c_sh, nl);
    }
    let size = vec2<u32>(u.fade.zw);
    let slot = edge_index[u32(ip.y) * size.x + u32(ip.x)];
    if (slot != NONE) {
        // The spread of the normals within the pixel, its five samples' on the centre's nut
        // too: a fillet or rim narrower than a pixel (its samples' normals far apart) then
        // blurs the floors' lamps and damps the bore's reflections as a curved surface does,
        // instead of one sample catching a lamp's core and glinting.
        var subs: array<Surface, 4>;
        var sum = c.n;
        var count = 1.0;
        for (var k = 0u; k < 4u; k++) {
            subs[k] = decode_surface(edge_subs[4u * slot + k]);
            if (c.hit && subs[k].hit && subs[k].nut == c.nut) {
                sum += subs[k].n;
                count += 1.0;
            }
        }
        let ne = min(nl, length(sum) / count);
        if (c.hit && ne < nl) {
            col = shade(d, c.t, c.mat, c.n, c.ao, i32(c.nut), c_sh, ne);
        }
        for (var k = 0u; k < 4u; k++) {
            col += shade_surface(ray_dir(pos.xy + SS[k]), subs[k], c, c_sh, ne);
        }
        col /= 5.0;
    }
    let shown = srgb_encode(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)));
    let faded = mix(vec3<f32>(u.fade.x), shown, u.fade.y);
    return vec4<f32>(srgb_decode(faded), 1.0);
}
