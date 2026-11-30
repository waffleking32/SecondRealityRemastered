// Smooth ENDLOGO (review round 4's `endlogo-3d` experiment; smooth's ENDLOGO since ruling
// R7-E1): the two chamfered hex nuts ray-marched as
// a signed-distance scene at the pose fitted to the painting (`nuts.rs` holds the CPU model and
// the constants; `nuts_pass.rs` writes `U` and the letters' table).
//
// Every frame (review round 6, ruling R6-E1: the camera moves, so each frame has its own
// geometry): `fs_geometry` marches one ray through each pixel's centre, within the nuts'
// prisms only, and stores its surface (normal, ambient occlusion, nut, material, distance) in a
// float target; `cs_edges` lists the pixels whose 3×3 neighbourhood shows an edge (silhouette,
// material, depth or normal step); `cs_edge_rays` marches four more samples inside each and
// `cs_edge_shade` lights and blends them, one invocation a sample and a pixel, so the work is
// dense; `fs_shade` lights every other pixel's centre (the key light's soft shadow marched) and
// applies the fade.
//
// World: units of the CREW nut's apothem, the fitted camera at the origin looking down −Z; the
// moving camera (`nuts::Camera::at`) is `u.eye` and its axes. A nut's object point q maps to
// p = scale·R·q + t. Colours are linear light; the part's fade is applied to the display value
// (`fade::art_fade`), as the picture's.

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
    // The camera at this frame (`nuts::Camera::at`): its eye (xyz) and its axes in the world
    // (right, up, backward).
    eye: vec4<f32>,
    cam_x: vec4<f32>,
    cam_y: vec4<f32>,
    cam_z: vec4<f32>,
    // Per lamp (`nuts::LAMPS`, `nuts::Lamp::frame`): its axis (xyz) and the lobe's σ along
    // the streak (w, radians); the streak's direction (xyz) and the σ across it (w); its colour
    // times its peak (rgb) and its face (w: nut·6 + side); its position in the world (xyz).
    lamps: array<vec4<f32>, 32>,
};

// The studio's lamps (`nuts::LAMPS`).
const N_LAMPS: i32 = 8;

@group(0) @binding(0) var<uniform> u: U;
// [0, 12): per nut and face (nut·6 + face): its first piece, its piece count, the first
// letter's piece count; [12, 36): two letter cells per face (centre, half extents); from 36,
// 5 entries a piece: the ring (cx, cz, r, w; w < 0: none) and four half-planes (a, b, c, 0).
@group(0) @binding(1) var<storage, read> table: array<vec4<f32>>;
// The metal's grain (`nuts::grain_texels`): a value noise that repeats every `GRAIN_CELLS`
// lattice cells, its value (2v − 1) and its gradient per cell over `GRAIN_GRAD`.
@group(0) @binding(2) var grain: texture_3d<f32>;
@group(0) @binding(3) var grain_sampler: sampler;
const GRAIN_CELLS: f32 = 32.0;
const GRAIN_GRAD: f32 = 3.0;
@group(1) @binding(0) var gbuf: texture_2d<f32>;
// The edge pass's output (`cs_edges`, written every frame): how many edge pixels, each
// pixel's edge slot (NONE: not an edge, or past the capacity), and four subsample surfaces an
// edge slot, encoded as the geometry buffer.
@group(2) @binding(0) var<storage, read_write> edge_count: atomic<u32>;
@group(2) @binding(1) var edge_index_rw: texture_storage_2d<r32uint, write>;
@group(2) @binding(2) var<storage, read_write> edge_subs_rw: array<vec4<f32>>;
// Per edge slot: its pixel (x, `edge_pixel`) and, as f32 bits, its soft edge weight (y,
// `cs_edge_shade`) and the depths its samples search (zw, `cs_edge_rays`); its colour, for
// `fs_shade` (`cs_edge_shade`, linear).
@group(2) @binding(3) var<storage, read_write> edge_list: array<vec4<u32>>;
@group(2) @binding(4) var<storage, read_write> edge_colour_rw: array<vec4<f32>>;
@group(3) @binding(0) var edge_index: texture_2d<u32>;
@group(3) @binding(1) var<storage, read> edge_colour: array<vec4<f32>>;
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
// A letter whose cell (`nuts_pass::letter_table`'s boxes) lies `cutoff` and `CELL_MARGIN` or
// more away is not evaluated; its cell's distance stands in for it. So wherever the result is
// under `cutoff` it is the letters' own bound (review round 6: the letters were most of the
// cost of a step near a lettered face). The margin covers the pieces' bound, which falls short
// of the true distance off a sharp corner.
fn letters(nut: i32, face: i32, p: vec2<f32>, cutoff: f32) -> f32 {
    let e = table[nut * 6 + face];
    let first = i32(e.x);
    let count = i32(e.y);
    let split = i32(e.z);
    var g = 1e9;
    for (var l = 0; l < 2; l++) {
        let cell = table[12 + 2 * (nut * 6 + face) + l];
        let out = abs(p - cell.xy) - cell.zw;
        let boxed = length(max(out, vec2<f32>(0.0))) + min(max(out.x, out.y), 0.0);
        if (boxed >= cutoff + CELL_MARGIN) {
            g = min(g, boxed);
            continue;
        }
        var k0 = 0;
        var k1 = split;
        if (l == 1) {
            k0 = split;
            k1 = count;
        }
        for (var k = k0; k < k1; k++) {
            let at = 36 + 5 * (first + k);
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
    }
    return g;
}

const CELL_MARGIN: f32 = 0.02;

// The six side faces' outward normals, face i at 60°·i.
const FACE_N: array<vec2<f32>, 6> = array<vec2<f32>, 6>(
    vec2<f32>(1.0, 0.0),
    vec2<f32>(0.5, 0.8660254),
    vec2<f32>(-0.5, 0.8660254),
    vec2<f32>(-1.0, 0.0),
    vec2<f32>(-0.5, -0.8660254),
    vec2<f32>(0.5, -0.8660254),
);

// The side face whose plane `xy` is farthest out of (0–5): the sector it lies in.
fn sector_of(xy: vec2<f32>) -> i32 {
    let a = dot(xy, FACE_N[0]);
    let b = dot(xy, FACE_N[1]);
    let c = dot(xy, FACE_N[2]);
    var i = select(3, 0, a >= 0.0);
    var best = abs(a);
    if (abs(b) > best) {
        best = abs(b);
        i = select(4, 1, b >= 0.0);
    }
    if (abs(c) > best) {
        i = select(5, 2, c >= 0.0);
    }
    return i;
}

// One nut in its object frame: (distance in apothems, material).
// `threaded` false: the bore a plain cylinder at the thread's root radius (the soft shadows'
// scene, see `soft_shadow`).
fn nut_map(q: vec3<f32>, nut: i32, threaded: bool) -> vec2<f32> {
    let half = u.cam.y;
    let face = sector_of(q.xy);
    let n0 = FACE_N[face];
    let n1 = FACE_N[(face + 1) % 6];
    let n2 = FACE_N[(face + 5) % 6];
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
        var rs = u.bore.y;
        if (threaded) {
            let ph = fract(q.z / pitch - atan2(q.y, q.x) / TAU);
            let e = abs(ph - 0.5) * pitch;
            rs -= clamp((e - pitch / 16.0) * SQRT3, 0.0, u.bore.z);
        }
        rs = max(rs, rim - (half - az));
        let hole = (rs - r) * 0.5;
        if (hole > d) {
            mat = THREAD;
        }
        d = smax(d, hole, R_BORE);
    }

    // The engraved letters on this face. The carve changes nothing (`smax` leaves `d`) where
    // the letters are `R_LETTER − d` or more away, so they need not be closer than that.
    if (table[nut * 6 + face].y > 0.0 && d0 > -0.08 && d0 < 0.1) {
        let fp = vec2<f32>(dot(q.xy, vec2<f32>(-n0.y, n0.x)), q.z);
        let g = letters(nut, face, fp, R_LETTER - d);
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

// The ray through output pixel position `px`, in the world (from the eye, `u.eye`).
fn ray_dir(px: vec2<f32>) -> vec3<f32> {
    let s = px * u.view.xy + u.view.zw;
    let f = u.cam.x;
    let c = normalize(vec3<f32>((s.x - 160.0) / f, (120.0 - s.y) / f, -1.0));
    return c.x * u.cam_x.xyz + c.y * u.cam_y.xyz + c.z * u.cam_z.xyz;
}

fn to_object_dir(v: vec3<f32>, n: Nut) -> vec3<f32> {
    return vec3<f32>(dot(n.c0.xyz, v), dot(n.c1.xyz, v), dot(n.c2.xyz, v)) / n.t.w;
}

// The span (enter, leave) of the ray `o + d·t` over nut `i`'s hex prism (its three pairs of
// side faces and its end faces) widened by `m` apothems; leave < enter where it misses. Every
// surface of the nut lies inside the prism: the fillets, the chamfer, the bore and the letters
// only take material away.
fn prism(o: vec3<f32>, d: vec3<f32>, i: i32, m: f32) -> vec2<f32> {
    let n = u.nuts[i];
    let q = to_object(o, n);
    let v = to_object_dir(d, n);
    let axes = array<vec3<f32>, 4>(
        vec3<f32>(1.0, 0.0, 0.0),
        vec3<f32>(0.5, 0.8660254, 0.0),
        vec3<f32>(-0.5, 0.8660254, 0.0),
        vec3<f32>(0.0, 0.0, 1.0),
    );
    var lo = -1e9;
    var hi = 1e9;
    for (var k = 0; k < 4; k++) {
        let lim = select(1.0, u.cam.y, k == 3) + m;
        let qo = dot(q, axes[k]);
        let vd = dot(v, axes[k]);
        if (abs(vd) < 1e-9) {
            if (abs(qo) > lim) {
                return vec2<f32>(1e9, -1e9);
            }
            continue;
        }
        let t0 = (-lim - qo) / vd;
        let t1 = (lim - qo) / vd;
        lo = max(lo, min(t0, t1));
        hi = min(hi, max(t0, t1));
    }
    return vec2<f32>(lo, hi);
}

// The primary rays' over-relaxation (`march_in`).
const OMEGA: f32 = 1.4;

// How far the primary rays' prisms are widened: under the hit tolerance (a quarter pixel,
// 3·10⁻⁴ apothems at 4K), so a ray that meets a flat face starts on it. Sphere tracing toward a
// plane seen at a grazing angle closes in by only `1 − cos` a step: started a hundredth out,
// the CREW nut's end face took twenty steps.
const PRISM_MARGIN: f32 = 1e-4;

struct Hit {
    t: f32,
    mat: f32,
    hit: bool,
    nut: i32,
};

// Marches the ray from the eye along `d` over [t0, t1], every frame (review round 6: the
// camera moves). Only within the two nuts' prisms (`prism`, found exactly): a ray that misses
// both costs nothing, one that meets a side face starts on it, and the sphere tracing is left
// to where the detail is (the chamfer, the fillets, the letters, the bore). In a prism only that
// nut is evaluated, and a step never passes where the other's prism begins.
fn march_in(d: vec3<f32>, t0: f32, t1: f32) -> Hit {
    var out = Hit(0.0, BODY, false, 0);
    let o = u.eye.xyz;
    let a = prism(o, d, 0, PRISM_MARGIN);
    let b = prism(o, d, 1, PRISM_MARGIN);
    let has_a = a.x <= a.y && a.y > 0.0;
    let has_b = b.x <= b.y && b.y > 0.0;
    var end = -1.0;
    var start = 1e9;
    if (has_a) {
        end = a.y;
        start = a.x;
    }
    if (has_b) {
        end = max(end, b.y);
        start = min(start, b.x);
    }
    end = min(end, t1);
    var t = max(max(start, t0), 0.0);
    if (t > end) {
        return out;
    }
    let pix = u.misc.y;
    // Over-relaxed (Keinert et al. 2014): steps of `OMEGA` times the distance, and where the
    // spheres before and after a step do not overlap (it may have passed a surface), back to a
    // plain step from the previous point.
    var omega = OMEGA;
    var prev_h = 0.0;
    var step = 0.0;
    for (var i = 0; i < 192; i++) {
        let in_a = has_a && t >= a.x && t <= a.y;
        let in_b = has_b && t >= b.x && t <= b.y;
        if (!in_a && !in_b) {
            // Between the prisms: on to the next one ahead.
            var next = 1e9;
            if (has_a && a.x > t) {
                next = a.x;
            }
            if (has_b && b.x > t) {
                next = min(next, b.x);
            }
            if (next > end) {
                break;
            }
            t = next;
            prev_h = 0.0;
            step = 0.0;
            continue;
        }
        let p = o + d * t;
        var h = vec2<f32>(1e9, BODY);
        var which = 0;
        var relax = omega;
        if (in_a) {
            let q = to_object(p, u.nuts[0]);
            let r = nut_map(q, 0, true);
            h = vec2<f32>(r.x * u.nuts[0].t.w, r.y);
            relax = select(1.0, relax, length(q.xy) > u.bore.x + 0.1);
        }
        if (in_b) {
            let q = to_object(p, u.nuts[1]);
            relax = select(1.0, relax, length(q.xy) > u.bore.x + 0.1);
            let r = nut_map(q, 1, true);
            if (r.x * u.nuts[1].t.w < h.x) {
                h = vec2<f32>(r.x * u.nuts[1].t.w, r.y);
                which = 1;
            }
        }
        let fail = omega > 1.0 && h.x + prev_h < step;
        if (fail) {
            t -= step;
            step = prev_h;
            omega = 1.0;
        } else {
            if (h.x < 0.25 * pix * t) {
                out = Hit(t, h.y, true, which);
                break;
            }
            // Plain steps where the two prisms overlap (near the contact the rays pass close to
            // both nuts) and in the bores (the thread's distance is a looser bound): there the
            // relaxed steps' hits flickered as the camera moved.
            step = h.x * select(1.0, relax, in_a != in_b);
            prev_h = h.x;
        }
        if (!in_b && has_b && b.x > t) {
            step = min(step, b.x - t);
        }
        if (!in_a && has_a && a.x > t) {
            step = min(step, a.x - t);
        }
        t += step;
        if (t > end) {
            break;
        }
    }
    return out;
}

// The normal of nut `nut`'s surface at `p` (the tetrahedron of differences, a pixel wide).
fn normal_at(p: vec3<f32>, t: f32, nut: i32) -> vec3<f32> {
    let e = max(1.0 * u.misc.y * t, 8e-4);
    let k = vec2<f32>(1.0, -1.0);
    let n = u.nuts[nut];
    let f = vec4<f32>(
        nut_map(to_object(p + k.xyy * e, n), nut, true).x,
        nut_map(to_object(p + k.yyx * e, n), nut, true).x,
        nut_map(to_object(p + k.yxy * e, n), nut, true).x,
        nut_map(to_object(p + k.xxx * e, n), nut, true).x,
    );
    return normalize(k.xyy * f.x + k.yyx * f.y + k.yxy * f.z + k.xxx * f.w);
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

// A nut's solid (the hex prism, the end slab and the chamfer cones; no fillets, bore or
// letters) in its object frame: a distance bound, cheap (review round 6).
fn solid(q: vec3<f32>) -> f32 {
    let a = abs(q.xy);
    let hex = max(a.x, dot(a, vec2<f32>(0.5, 0.8660254))) - 1.0;
    let az = abs(q.z);
    let cone = (length(q.xy) - u.cam.z - (u.cam.y - az) * u.cam.w) * 0.5;
    return max(max(hex, az - u.cam.y), cone);
}

// How far the shadow rays' prisms are widened: a ray passing this close to the other nut
// still darkens in its penumbra.
const SHADOW_MARGIN: f32 = 0.3;

// The key light's soft shadow at `p` on nut `nut` (`letter`: on a letter's floor or wall). The
// penumbra is the least of `6 h / t` along the ray (h the distance to the scene at t). Review
// round 6 (every frame has its own geometry now, so the shadows had to get cheaper; before, one
// march crept through the whole scene at steps of at least 0.004):
// - Its own nut is convex but for its letters and its bore, so the ray leaves it at once: the
//   nut (`nut_map` unthreaded) is sampled at five distances out to where the ray leaves the
//   nuts' bounding spheres, as far as the old march went. From a letter's floor or wall the ray
//   is first followed out of the engraving in the face's plane (below). (Skipping the samples
//   where the plane the ray leaves alone keeps `6 h / t` at 1 or more was exact for the true
//   distance, but the distance bound falls short of it near the edges, which the old march
//   darkened; the skip's threshold flickered as the camera turned.)
// - The other nut is marched, as its solid, only within its prism widened by `SHADOW_MARGIN`,
//   the penumbra from the ray's closest approach between two steps (Aaltonen's estimate), so it
//   does not band where the steps fall.
// The bore's own surfaces are lit by `bore_light` instead.
fn soft_shadow(p: vec3<f32>, l: vec3<f32>, nut: i32, letter: bool) -> f32 {
    let no = u.nuts[nut];
    let nf = u.nuts[1 - nut];
    var res = 1.0;
    var t_out = 0.0;
    if (letter) {
        // Out of the engraving: until the ray is past the face's plane by two fillets. In the
        // face's plane, along the light's direction there, the steps are the way to the
        // letter's outline (`letters`), not to the floor the ray leaves, so they are few; the
        // distance to the material at each step is to the walls while the ray is below the
        // face, to the outline's top edge above it.
        let q = to_object(p, no);
        let face = sector_of(q.xy);
        let n0 = FACE_N[face];
        let tn = vec2<f32>(-n0.y, n0.x);
        let lo = to_object_dir(l, no) * no.t.w;
        let nl = dot(lo.xy, n0);
        if (nl <= 0.0) {
            return 0.0;
        }
        let below = 1.0 - dot(q.xy, n0);
        let along = vec2<f32>(dot(lo.xy, tn), lo.z);
        let fp = vec2<f32>(dot(q.xy, tn), q.z);
        let end = min(below + 2.0 * R_LETTER, 0.6 * nl / no.t.w) / nl;
        t_out = end * no.t.w;
        var t = 0.01 / no.t.w;
        for (var i = 0; i < 24; i++) {
            let a = -letters(nut, face, fp + along * t, 0.05);
            let z = t * nl - below;
            var h = a;
            if (z > 0.0) {
                h = select(z, length(vec2<f32>(a, z)), a > 0.0);
            }
            res = min(res, 6.0 * h / t);
            t += clamp(h, 0.004, 0.12);
            if (t > end || res < 0.002) {
                break;
            }
        }
        // The floor the ray rose from: its penumbra `6 (h₀ + t·nl) / t` is least at the end.
        res = min(res, 6.0 * (max(u.misc.x - below, 0.0) + end * nl) / end);
    }
    let far = span(p, l).y;
    for (var k = 0; k < 5; k++) {
        var t = 0.02 * pow(3.0, f32(k));
        if (k == 4) {
            t = far;
        }
        if (t > t_out && t <= far) {
            let h = nut_map(to_object(p + l * t, no), nut, false).x * no.t.w;
            res = min(res, 6.0 * h / t);
        }
    }
    let other = prism(p, l, 1 - nut, SHADOW_MARGIN);
    if (other.x <= other.y && other.y > 0.0 && res > 0.002) {
        var t = max(other.x, 0.01);
        var ph = 1e10;
        for (var i = 0; i < 48; i++) {
            let h = solid(to_object(p + l * t, nf)) * nf.t.w;
            let y = h * h / (2.0 * ph);
            let e = sqrt(max(h * h - y * y, 0.0));
            res = min(res, 6.0 * e / max(t - y, 1e-4));
            ph = h;
            t += clamp(h, 0.004, 0.12);
            if (t > other.y || res < 0.002) {
                break;
            }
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

// The grain's value noise at `p` (in lattice cells): (value in [0, 1], its gradient per
// cell), one filtered fetch (review round 6: the same noise hashed here cost 0.4 ms at 4K).
fn grain_at(p: vec3<f32>) -> vec4<f32> {
    let s = textureSampleLevel(grain, grain_sampler, p / GRAIN_CELLS, 0.0);
    return vec4<f32>(0.5 + 0.5 * s.x, s.yzw * GRAIN_GRAD);
}

// ---- The metal's surface (review round 6, ruling R6-E1, task "texture") ----
//
// The owner: "the nuts are very smooth. I think some rough texture could help." The painting's
// bodies are cast or sand-blasted steel: an isotropic speckle about one of its pixels across
// (0.01 apothems), a few levels of luma (rms 3–4 on the lit E W face, 3 on C R, 1.5 on the
// CREW end face), no direction, on every face alike; the bore is smoother, banded along its
// axis. So the bodies take a micro-relief fixed in the nut's own frame: four octaves of value
// noise from `GRAIN_WAVE` up, each turned against the last so no lattice shows, that tilt the
// shading normal (`GRAIN_SLOPE`) and shade the tone a little (`GRAIN_TONE`); a broad unevenness
// (`UNEVEN_WAVE`) that tilts the big faces a little and varies their tone and their roughness;
// and on the end faces and chamfers faint turning marks, rings about the axis (`TURN_WAVE`).
// Band-limited: each octave fades out as the pixel's footprint on the surface nears half its
// wavelength, its slopes going into the highlight's roughness (Toksvig), so far away the
// grain is the satin it averages to and never sparkles or crawls.

struct Relief {
    // The surface's slope (object frame): the normal tilts against it.
    g: vec3<f32>,
    // The tone, a factor about 1 (its mean is 1).
    tone: f32,
    // The slopes' variance that has faded out (into the roughness), all of their variance,
    // and the roughness's factor (about 1).
    v: f32,
    va: f32,
    rough: f32,
};

// The octaves turn by this rotation, one after another (orthonormal).
const TURN3: mat3x3<f32> = mat3x3<f32>(
    vec3<f32>(0.0, 0.8, 0.6),
    vec3<f32>(-0.8, 0.36, -0.48),
    vec3<f32>(-0.6, -0.48, 0.64),
);
// The finest octave's wavelength (apothems, the noise's lattice), each next one twice it.
const GRAIN_WAVE: f32 = 0.0035;
// The octaves' slopes (times the noise's gradient) and the tone they carry.
const GRAIN_SLOPE: vec4<f32> = vec4<f32>(0.16, 0.13, 0.065, 0.03);
const GRAIN_TONE: vec4<f32> = vec4<f32>(0.08, 0.10, 0.06, 0.03);
// The noise's mean squared gradient along a surface (two components), for the faded slopes'
// variance.
const NOISE_SLOPE2: f32 = 0.135;
// The broad unevenness: its wavelength, its slope, its tone and the roughness it varies.
const UNEVEN_WAVE: f32 = 0.35;
const UNEVEN_SLOPE: f32 = 0.012;
const UNEVEN_TONE: f32 = 0.08;
const UNEVEN_ROUGH: f32 = 0.3;
// Turning marks on the end faces and chamfers: rings about the axis this far apart, at this
// slope.
const TURN_WAVE: f32 = 0.006;
const TURN_SLOPE: f32 = 0.014;
// The bore's polished steel takes this much of the grain's slope and of its tone: its
// reflection's sharp bands would fray with more.
const THREAD_GRAIN: vec2<f32> = vec2<f32>(0.04, 0.3);

// How much of a detail of wavelength `wave` a footprint `foot` keeps: all of it down to four
// footprints a wavelength, none at two.
fn keep(foot: f32, wave: f32) -> f32 {
    return 1.0 - smoothstep(0.25, 0.5, foot / wave);
}

// The micro-relief at the object point `q` for a pixel footprint `foot` (object units): its
// grain's slopes at `k.x` of full strength and its tone at `k.y`, its turning marks at `marks`.
fn relief(q: vec3<f32>, foot: f32, k: vec2<f32>, marks: f32) -> Relief {
    var out = Relief(vec3<f32>(0.0), 1.0, 0.0, 0.0, 1.0);
    var m = mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0));
    var wave = GRAIN_WAVE;
    for (var i = 0; i < 4; i++) {
        let w = keep(foot, wave);
        let s = GRAIN_SLOPE[i] * k.x;
        if (w > 0.0) {
            let nd = grain_at(m * q / wave + vec3<f32>(f32(i) * 17.3));
            // The gradient back in the object frame (m is orthonormal).
            out.g += s * w * (transpose(m) * nd.yzw);
            out.tone += GRAIN_TONE[i] * k.y * w * (nd.x - 0.5);
        }
        out.v += (1.0 - w * w) * s * s * NOISE_SLOPE2;
        out.va += s * s * NOISE_SLOPE2;
        m = TURN3 * m;
        wave *= 2.0;
    }
    let un = grain_at(q / UNEVEN_WAVE + vec3<f32>(5.1, 2.7, 8.3));
    out.g += UNEVEN_SLOPE * k.x * un.yzw;
    out.tone += UNEVEN_TONE * k.y * (un.x - 0.5);
    out.rough = 1.0 + UNEVEN_ROUGH * (un.x - 0.5);
    if (marks > 0.0) {
        let r = length(q.xy);
        let w = keep(foot, TURN_WAVE);
        let phase = TAU * (r / TURN_WAVE + 0.8 * un.x);
        let s = TURN_SLOPE * marks;
        out.g += s * w * cos(phase) * vec3<f32>(q.xy / max(r, 1e-4), 0.0);
        out.v += (1.0 - w * w) * s * s * 0.5;
        out.va += s * s * 0.5;
    }
    return out;
}

// The letters' floors: dark blue-grey polished metal, as painted (review round 5, ruling
// R5-E1, which took out round 4's marbled veins). A soft gradient over the face, noise a
// letter's stroke or two across in the nut's frame `q`, and faint brushed lines along the
// strokes: the iso-lines of the letters' distance `g`, so they follow each stroke's edges.
// `blur`: how far `g` moves across one pixel; where that nears a line's spacing the lines give
// way to their mean, as a filtered texture. Review round 6 (ruling R6-E1, the owner: "bring
// back just a little bit of the texture in the letters"): faint lighter veins again (`marble`),
// a fraction of round 4's, their mean taken out so the floors keep their tone.
fn floor_tone(q: vec3<f32>, g: f32, blur: f32) -> vec3<f32> {
    let soft = 0.15 + 1.6 * noise3(q * 6.0 + vec3<f32>(1.7, 4.1, 2.3));
    let x = g * BRUSH_FREQ;
    let line = noise3(vec3<f32>(x, q.z * 3.0, 0.5)) * 2.0 - 1.0;
    let brush = 1.0 + BRUSH * line * (1.0 - smoothstep(0.25, 0.75, blur * BRUSH_FREQ));
    let veins = MARBLE * (marble(q, blur) - MARBLE_MEAN);
    return max(FLOOR * soft * brush + veins, vec3<f32>(0.0));
}

// The veins: round 4's marbling (three octaves of noise in the nut's frame; a vein where they
// cross their middle), fixed to the letters (round 4 looked them up by the reflected ray too, so
// they swam), with softer edges. `blur`: the pixel's footprint (object units); where it nears a
// vein's width the veins give way to their mean.
fn marble(q: vec3<f32>, blur: f32) -> f32 {
    let x = q * MARBLE_FREQ;
    let v = noise3(x) * 0.55 + noise3(x * 2.1 + 7.0) * 0.3 + noise3(x * 4.7 + 3.0) * 0.15;
    let vein = 1.0 - abs(2.0 * v - 1.0);
    let s = smoothstep(0.88, 0.985, vein) * (0.5 + 0.5 * noise3(x * 0.5 + 11.0));
    return mix(s, MARBLE_MEAN, smoothstep(0.04, 0.12, blur * MARBLE_FREQ));
}

// The veins' scale (noise lattices an apothem, round 4's), their colour at full strength
// (linear: a light violet-grey, as the painting's; round 4's mint was (0.10, 0.14, 0.125)), and
// their mean over the noise (a CPU copy of it, 60,000 random points).
const MARBLE_FREQ: f32 = 11.0;
const MARBLE: vec3<f32> = vec3<f32>(0.027, 0.029, 0.036);
const MARBLE_MEAN: f32 = 0.158;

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
// text) at the floor point `p` with normal `n`. Each is a long narrow lobe, so a flat floor
// reflects it as a streak along its stroke (`nuts::Lamp::frame`), with a softer glow around the
// core. Review round 6: the lamps stand still in the world, close to their faces, and the camera
// moves; a lamp's lobe is measured as the eye sees it, between the direction to `p` and the
// direction to the lamp's mirror image in the surface's plane (`nuts::mirror_offset`), so the
// streak glides over its floor as a reflection does. Both the core and the glow are widened on
// each axis by the pixel's own angle, with their energy kept. (Review round 6, task "stability":
// they were also widened by the image's swing where the pixel's normals turned, `spread`, so that
// on a fillet a lobe spread to a faint band. But the lamps are faded out over the fillets
// (`shade`, 0.008 apothems from the walls and more), and the spread was the whole edge pixel's,
// its wall samples' included: its floor samples took a lobe widened by it, brighter in the tail,
// and a pixel by a letter's outline spiked by 10 levels for one frame as the outline crossed
// it.) Each lamp lights only the letters of its own
// face (`face`: nut·6 + side), as `nuts::Lamp` places it; the others' floors see it four of its
// σ and more away (`each_lamp_lights_its_own_face`).
fn lamps(p: vec3<f32>, n: vec3<f32>, face: i32) -> vec3<f32> {
    var c = vec3<f32>(0.0);
    let to_p = normalize(p - u.eye.xyz);
    for (var i = 0; i < N_LAMPS; i++) {
        if (i32(u.lamps[4 * i + 2].w) != face) {
            continue;
        }
        let a = u.lamps[4 * i];
        let t = u.lamps[4 * i + 1];
        let pos = u.lamps[4 * i + 3].xyz;
        let h = dot(pos - p, n);
        if (h <= 0.0) {
            continue;
        }
        let w = pos - 2.0 * h * n - u.eye.xyz;
        let off = to_p - normalize(w);
        let x = dot(off, t.xyz);
        let y = dot(off, cross(a.xyz, t.xyz));
        let blur = u.misc.y;
        let b2 = blur * blur;
        let sa = a.w * a.w;
        let sc = t.w * t.w;
        let ga = GLOW_SCALE * GLOW_SCALE * sa;
        let gc = GLOW_SCALE * GLOW_SCALE * sc;
        let k = x * x / (sa + b2) + y * y / (sc + b2);
        let core = sqrt(sa * sc / ((sa + b2) * (sc + b2))) * exp(-0.5 * pow(k, 1.5));
        let glow = sqrt(ga * gc / ((ga + b2) * (gc + b2)))
            * exp(-0.5 * (x * x / (ga + b2) + y * y / (gc + b2)));
        c += u.lamps[4 * i + 2].rgb * (core + GLOW * glow);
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
    return bore_light_soft(q, lo, 6.0);
}

// The same with the penumbra's steepness `k` (6 in `bore_light`): a smaller `k` widens the
// penumbra about the same half-way margin, so the light through the way out spreads over a wider
// cone and keeps about its total (review round 6, task "stability": the thread's glints).
fn bore_light_soft(q: vec3<f32>, lo: vec3<f32>, k: f32) -> f32 {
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
        res = min(res, 0.5 + k * ((allowed - length(x.xy)) / (t + 0.01) - 1.0 / 12.0));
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
    return soft_shadow(p + n * (0.004 + 2.0 * u.misc.y * t), l, nut, mat > 0.5) * fade;
}

// How much of its polished reflection a point of the bore keeps on the countersink's lip, the
// rounding (`R_BORE`) between the end face and the countersink. Review round 6, task "fix": the
// lip's reflection of the sky through the bore's way out (`bore_light`) is a line still thinner
// than the lip, and where the lip is narrower than a pixel (seen almost edge on at the CREW
// bore's tips, and all around it at 1920 × 1080) one of an edge pixel's five samples caught it
// in one frame and none in the next: a point twinkling at the end of the bright lip, 15 to 20
// levels from frame to frame, as the camera moved. The crests' damping by the normals' spread
// (`normal_spread`) barely touched it, the lip's samples' normals lying within 30° of each
// other; 16 more samples in the pixel halved it, 64 settled it at twice the frame's cost. So on
// the lip the reflection fades out as the pixel's footprint grows from a quarter of the
// rounding's radius to half of it (`keep`), as the thread's crests give theirs up (`nl`). (Its
// mean over the rounding instead, evaluated across the lip's normals, lit lip pixels that the
// supersampled picture has dark.) 1 off the lip.
// The world normal `n` tilted against the relief's slope `g` (nut `nn`'s object frame).
fn tilt(n: vec3<f32>, g: vec3<f32>, nn: Nut) -> vec3<f32> {
    let gw = nn.c0.xyz * g.x + nn.c1.xyz * g.y + nn.c2.xyz * g.z;
    return normalize(n - (gw - n * dot(gw, n)));
}

fn lip_keep(q: vec3<f32>, d: vec3<f32>, t: f32, n_geo: vec3<f32>, nn: Nut) -> f32 {
    let half = u.cam.y;
    let az = abs(q.z);
    // The two surfaces `nut_map` rounds into each other, the end face and the countersink: on
    // the rounding they are within `R_BORE` of each other.
    let face = az - half;
    let hole = (u.bore.x - (half - az) - length(q.xy)) * 0.5;
    let lip = 1.0 - smoothstep(R_BORE, 1.5 * R_BORE, abs(face - hole));
    let foot = u.misc.y * t / nn.t.w / sqrt(max(abs(dot(n_geo, d)), 0.0025));
    return mix(1.0, keep(foot, R_BORE), lip);
}

// The thread's profile (review round 6, task "stability", see `shade`): whether the bore's point
// `q` (object frame) lies on the thread rather than the countersink, and the thread's own normal
// there, of the profile `nut_map` cuts (60° flanks between root and crest flats; the helix's lean
// left out, a few degrees), pointing into the bore. Its corners are rounded `THREAD_ROUND` pixel
// footprints wide (along the axis), at most `THREAD_ROUND_MAX` apothems: less than the root flat.
const THREAD_ROUND: f32 = 5.0;
const THREAD_ROUND_MAX: f32 = 0.012;

fn on_thread(q: vec3<f32>) -> bool {
    return length(q.xy) > u.bore.x - (u.cam.y - abs(q.z)) + 0.002;
}

// `w`: how wide each corner's rounding is along the axis (object units). Returns the normal
// (xyz) and how near a rounding the point is (w): 1 on it, easing to 0 on the flats from half a
// rounding's width beyond it.
fn thread_normal(q: vec3<f32>, w: f32) -> vec4<f32> {
    let pitch = u.bore.w;
    let inward = -q.xy / max(length(q.xy), 1e-4);
    let ph = fract(q.z / pitch - atan2(q.y, q.x) / TAU);
    let e = abs(ph - 0.5) * pitch;
    let e1 = pitch / 16.0;
    let e2 = e1 + u.bore.z / SQRT3;
    let a = clamp((e - e1) / w + 0.5, 0.0, 1.0);
    let b = clamp((e - e2) / w + 0.5, 0.0, 1.0);
    let turn = (PI / 3.0) * (a - b);
    let mid = 1.0 - smoothstep(0.5, 0.8, min(abs(e - e1), abs(e - e2)) / w);
    return vec4<f32>(cos(turn) * inward, -sin(turn) * sign(ph - 0.5), mid);
}

// Shades a surface; `sh` is its key-light visibility (`key_shadow`); `nl` the length of its
// pixel's mean normal (`normal_spread`).
fn shade(
    px_dir: vec3<f32>,
    t: f32,
    mat: f32,
    n_geo: vec3<f32>,
    ao: f32,
    nut: i32,
    sh: f32,
    nl: f32,
) -> vec3<f32> {
    let p = u.eye.xyz + px_dir * t;
    let v = -px_dir;
    let l = u.key.xyz;
    let nn = u.nuts[nut];
    let q = to_object(p, nn);
    // The metal's micro-relief (`relief`) on the bodies and, at `THREAD_GRAIN`, the polished
    // bore; the letters keep their polished floors. The footprint: the pixel's on the surface
    // in the nut's units, stretched where the surface is seen edge on.
    var n = n_geo;
    var rel = Relief(vec3<f32>(0.0), 1.0, 0.0, 0.0, 1.0);
    if (mat < 0.5 || mat > 1.5) {
        let foot = u.misc.y * t / nn.t.w / sqrt(max(abs(dot(n_geo, v)), 0.0025));
        let no = to_object_dir(n_geo, nn) * nn.t.w;
        let marks = smoothstep(0.5, 0.8, abs(no.z)) * select(1.0, 0.0, mat > 1.5);
        rel = relief(q, foot, select(vec2<f32>(1.0), THREAD_GRAIN, mat > 1.5), marks);
        n = tilt(n_geo, rel.g, nn);
    }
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
        // On the countersink, where its normal turns within the pixel (`nl` < 1), the sharp
        // reflection gives way; on its lip, narrower than the pixel, too (`lip_keep`).
        // On the thread, the reflection is pre-filtered. Review round 6, task "stability": the
        // normal's finite differences (`normal_at`, a pixel wide) rounded each corner of the
        // profile by about one pixel at any size, and where that rounding turned the normal
        // through the bore's narrow way out to the sky it drew a glint along the crest, never
        // wider than a pixel, caught by a sample in one frame and missed in the next: 2,600
        // bounces a second in the FUTURE bore at 4K. Now the profile's normal is analytic
        // (`thread_normal`, with the grain's tilt), its corners rounded `THREAD_ROUND` footprints
        // wide along the axis (`fa`, the pixel's footprint there, stretched as the wall turns
        // edge on; at most `THREAD_ROUND_MAX`), and about each rounding the glint keeps the
        // energy the one-pixel rounding gave it (`w_old / w`), its way out to the sky softened
        // (`bore_light_soft`) so that it spreads over the rounding instead of a line within it.
        // A glint is so a soft band a few pixels wide, of the mean it had, and the bore keeps its
        // tone at any size (`the_faces_take_the_paintings_tones`); the flats band as before.
        var nr = n;
        var damp = pow(nl, 32.0);
        var soft = 6.0;
        if (on_thread(q)) {
            let foot0 = u.misc.y * t / nn.t.w;
            let inward = -q.xy / max(length(q.xy), 1e-4);
            let iw = nn.c0.xyz * inward.x + nn.c1.xyz * inward.y;
            let fa = foot0 / max(abs(dot(iw, v)), 0.05);
            let w_old = 2.0 * max(foot0, 8e-4 / nn.t.w);
            let w = min(max(THREAD_ROUND * fa, w_old), THREAD_ROUND_MAX);
            let tn = thread_normal(q, w);
            nr = tilt(nn.c0.xyz * tn.x + nn.c1.xyz * tn.y + nn.c2.xyz * tn.z, rel.g, nn);
            damp = mix(1.0, min(w_old / w, 1.0), tn.w);
            soft = mix(6.0, clamp(w / (8.0 * fa), 1.0, 6.0), tn.w);
        }
        let rb = reflect(px_dir, nr);
        let ro = vec3<f32>(dot(nn.c0.xyz, rb), dot(nn.c1.xyz, rb), dot(nn.c2.xyz, rb));
        let lk = lip_keep(q, px_dir, t, n_geo, nn);
        env = vec3<f32>(0.0);
        if (lk > 0.0) {
            env = studio(rb, BORE_BASE, BORE_FRONT, BORE_SKY) * bore_light_soft(q, ro, soft) * damp
                * lk;
        }
        let bo = vec3<f32>(dot(nn.c0.xyz, bl), dot(nn.c1.xyz, bl), dot(nn.c2.xyz, bl));
        bounce = BOUNCE * max(dot(n, bl), 0.0) * bore_light(q, bo);
    }
    // The grain's roughness. The satin's own lobe is the grain's slopes (`rel.va`) and a
    // sharper lobe under them, so where the grain is drawn its tilts spread the highlight as
    // they do, and where it has faded out (`rel.v`) the lobe widens by the same (Toksvig): a face
    // keeps its tone at any size. The broad unevenness varies it a little.
    ex *= rel.rough;
    let ex0 = 1.0 / max(1.0 / ex - rel.va, 0.25 / ex);
    ex = ex0 / (1.0 + ex0 * rel.v);
    let satin = BODY_ALBEDO * rel.tone * kd * limb * (KEY * ndl * sh + fill + bounce)
        + (ks + 0.3 * fres) * pow(ndh, ex) * (ex + 8.0) / 40.0 * KEY * sh + env;
    if (mat > 1.5) {
        return satin;
    }
    // The face this point is on, its outward normal and how far the geometric normal (in the
    // nut's frame) has turned from it toward a letter's wall.
    let face = sector_of(q.xy);
    let fo = vec3<f32>(FACE_N[face], 0.0);
    let turn = dot(to_object_dir(n_geo, nn) * nn.t.w, fo);
    let wall = 1.0 - smoothstep(0.35, 0.85, turn);
    let fs = vec2<f32>(dot(q.xy, vec2<f32>(-fo.y, fo.x)), q.z);
    let rim = RIM * pow(max(dot(r, fill_l), 0.0), 2.0) * ao;
    // The engraving's top fillet, where the face turns down into a letter's wall: its upper part
    // is the body's material, its lower part the letter's (`nut_map`). Review round 6, task
    // "stability": shaded as the body down to the switch and as the letter's wall below it, the
    // fillet changed tone there, and where the wall is turned from the key the body's part, past
    // the key's terminator, drew a dark line two pixels wide between the lit face and the wall's
    // lighter rim, which crawled along the outlines of E W as the camera moved (2,700 bounces a
    // second in one 500 × 250 window at 4K). Now the body's part takes the wall's shading by the
    // same turn of the normal, so the fillet's tone is one smooth function across the switch.
    // (One path for both, so the letters and their tone are evaluated in one place: two call
    // sites cost the whole frame 0.3 ms at 4K.)
    let body = mat < 0.5;
    if (body && !(wall > 0.0 && table[nut * 6 + face].y > 0.0 && dot(q.xy, fo.xy) > 0.99)) {
        return satin;
    }
    let g = letters(nut, face, fs, 0.05);
    if (body && g >= R_LETTER) {
        return satin;
    }
    // The letters: dark polished floors, bare walls. The floors reflect the studio's lamps
    // (the painting's streaks) over their own dark tone; the streaks fade out over the last
    // 0.025 apothems to the walls (`g`, the letters' distance), where the floor's fillet turns
    // the reflection and the lamps' blur would leave a seam of single bright pixels.
    // The lookup's move across the pixel: its footprint on the surface (the side of a square of
    // its area, stretched where the surface is seen edge on).
    let foot = u.misc.y * t / sqrt(max(abs(dot(n, v)), 0.0025));
    let tone = floor_tone(q, g, foot / nn.t.w) * (0.4 + 0.6 * ao);
    // The walls are the same dark metal with the body's satin light on it, so the wall that
    // faces a light reads as a thin bright rim along the letter, as painted, and the one turned
    // away stays dark: by how far the normal (in the nut's frame) turns from the face's toward
    // the wall's (`wall`, above).
    let walls = tone + WALL * satin + rim;
    if (body) {
        return mix(satin, walls, wall);
    }
    // No highlight of the key light itself: the key now lies almost where E W's floor reflects
    // (review round 5), and the painting's highlights are the lamps'.
    let chrome = vec3<f32>(0.02, 0.02, 0.03) * (KEY * ndl * sh + fill) + tone
        + lamps(p, n, nut * 6 + face) * (0.4 + 0.6 * ao) * smoothstep(0.008, 0.025, -g);
    return mix(chrome, walls, wall);
}

// One ray's surface, encoded as the geometry buffer: (oct normal xy, occlusion, code), code −1
// for a miss, else nut·64 + material·16 + t. `t0`, `t1` bound the march.
// `c`: the pixel's centre for an edge sample (whose occlusion the sample takes where it lies on
// the same surface, within 0.03 in depth: the occlusion is smooth across a pixel), else a miss.
fn encode_ray(px: vec2<f32>, t0: f32, t1: f32, c: Surface) -> vec4<f32> {
    let d = ray_dir(px);
    let hit = march_in(d, t0, t1);
    if (!hit.hit) {
        return vec4<f32>(0.0, 0.0, 0.0, -1.0);
    }
    let p = u.eye.xyz + d * hit.t;
    let n = normal_at(p, hit.t, hit.nut);
    let nut = f32(hit.nut);
    var ao = c.ao;
    if (!(c.hit && c.nut == nut && c.mat == hit.mat && abs(c.t - hit.t) < 0.03)) {
        ao = occlusion(p, n);
    }
    return vec4<f32>(oct_encode(n), ao, nut * 64.0 + hit.mat * 16.0 + hit.t);
}

// No surface.
fn no_surface() -> Surface {
    return Surface(false, vec3<f32>(0.0), 0.0, 0.0, 0.0, 0.0);
}

// ---- Pass 1: the geometry buffer ----

@fragment
fn fs_geometry(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return encode_ray(pos.xy, 0.0, 1e9, no_surface());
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

// How much of an edge two neighbouring surfaces make: 1 across a silhouette or a change of nut
// or material, and toward a step in depth (0.01 + 3 pixels' footprint) or a turn of the normal
// (cos 0.9, 26°). Review round 6: it was all or nothing at the step and the turn, and with
// the camera moving a pixel beside a crease or a fillet flipped between its centre's colour
// and its five samples' mean; now it eases in from 0.9 of the step and from cos `EDGE_SOFT`
// (22°), and the pixel's colour eases from the one to the other (`cs_edge_shade`).
fn edge_weight(a: Surface, b: Surface, pix_t: f32) -> f32 {
    if (a.hit != b.hit) {
        return 1.0;
    }
    if (!a.hit) {
        return 0.0;
    }
    if (a.nut != b.nut || a.mat != b.mat) {
        return 1.0;
    }
    let step = 0.01 + 3.0 * pix_t;
    let depth = smoothstep(0.9 * step, step, abs(a.t - b.t));
    let turn = 1.0 - smoothstep(0.9, EDGE_SOFT, dot(a.n, b.n));
    return max(depth, turn);
}
const EDGE_SOFT: f32 = 0.93;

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
    let c = surface(ip);
    var w = 0.0;
    var soft = 0.0;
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
                let ew = edge_weight(c, o, pix_t);
                w = max(w, ew);
                if (o.hit && c.hit && o.nut == c.nut && o.mat == c.mat) {
                    soft = max(soft, ew);
                }
                if (o.hit) {
                    lo = min(lo, o.t);
                    hi = max(hi, o.t);
                }
            }
        }
    }
    var index = NONE;
    if (w > 0.0) {
        let slot = atomicAdd(&edge_count, 1u);
        if (4u * slot + 3u < arrayLength(&edge_subs_rw)) {
            index = slot;
            edge_list[slot] = vec4<u32>(
                id.x | (id.y << 16u),
                bitcast<u32>(soft),
                bitcast<u32>(lo - 0.08),
                bitcast<u32>(hi + 0.15),
            );
        }
    }
    textureStore(edge_index_rw, ip, vec4<u32>(index));
}

// An edge slot's pixel (`edge_list`'s x: its column and row, 16 bits each).
fn edge_pixel(e: vec4<u32>) -> vec2<i32> {
    return vec2<i32>(i32(e.x & 0xffffu), i32(e.x >> 16u));
}

// An invocation's index in a 1D dispatch laid out over two dimensions (`nuts_pass`'s
// `dispatch_linear`: at most 65,535 workgroups of 64 a row).
fn linear_id(id: vec3<u32>, groups: vec3<u32>) -> u32 {
    return id.x + id.y * groups.x * 64u;
}

// The edge pixels' samples, one invocation a sample. Review round 6: every frame marches its
// edges now, and marched in `cs_edges`, or shaded in `fs_shade`, the few edge pixels of a
// workgroup or a warp held up the rest while they did four samples' work; packed by the edge
// list, the work is dense.
@compute @workgroup_size(64)
fn cs_edge_rays(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let id = linear_id(gid, groups);
    let slot = id / 4u;
    let k = id % 4u;
    if (slot >= atomicLoad(&edge_count) || 4u * slot + 3u >= arrayLength(&edge_subs_rw)) {
        return;
    }
    let e = edge_list[slot];
    let ip = edge_pixel(e);
    edge_subs_rw[4u * slot + k] =
        encode_ray(vec2<f32>(ip) + 0.5 + SS[k], bitcast<f32>(e.z), bitcast<f32>(e.w), surface(ip));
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
        sh = key_shadow(u.eye.xyz + d * s.t, s.n, s.t, s.mat, i32(s.nut));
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

// A pixel's centre surface, lit: its colour (linear), its key-light visibility and its
// normals' spread (`normal_spread`).
struct Centre {
    s: Surface,
    col: vec3<f32>,
    sh: f32,
    nl: f32,
};

fn shade_centre(ip: vec2<i32>) -> Centre {
    let c = surface(ip);
    var out = Centre(c, vec3<f32>(0.0), 0.0, 1.0);
    if (c.hit) {
        let d = ray_dir(vec2<f32>(ip) + 0.5);
        out.nl = normal_spread(ip, c);
        out.sh = key_shadow(u.eye.xyz + d * c.t, c.n, c.t, c.mat, i32(c.nut));
        out.col = shade(d, c.t, c.mat, c.n, c.ao, i32(c.nut), out.sh, out.nl);
    }
    return out;
}

// An edge pixel's colour (linear), its centre and its four samples averaged, one invocation an
// edge pixel (see `cs_edge_rays`). The spread of the normals within the pixel, its five
// samples' on the centre's nut too: a fillet or rim narrower than a pixel (its samples' normals
// far apart) then blurs the floors' lamps and damps the bore's reflections as a curved surface
// does, instead of one sample catching a lamp's core and glinting.
@compute @workgroup_size(64)
fn cs_edge_shade(
    @builtin(global_invocation_id) gid: vec3<u32>,
    @builtin(num_workgroups) groups: vec3<u32>,
) {
    let slot = linear_id(gid, groups);
    if (slot >= atomicLoad(&edge_count) || 4u * slot + 3u >= arrayLength(&edge_subs_rw)) {
        return;
    }
    let e = edge_list[slot];
    let ip = edge_pixel(e);
    let cen = shade_centre(ip);
    let c = cen.s;
    let pos = vec2<f32>(ip) + 0.5;
    var col = cen.col;
    var subs: array<Surface, 4>;
    var sum = c.n;
    var count = 1.0;
    var inside = false;
    for (var k = 0u; k < 4u; k++) {
        subs[k] = decode_surface(edge_subs_rw[4u * slot + k]);
        inside = inside || subs[k].hit != c.hit
            || (c.hit && (subs[k].nut != c.nut || subs[k].mat != c.mat));
        if (c.hit && subs[k].hit && subs[k].nut == c.nut) {
            sum += subs[k].n;
            count += 1.0;
        }
    }
    let ne = min(cen.nl, length(sum) / count);
    if (c.hit && ne < cen.nl) {
        col = shade(ray_dir(pos), c.t, c.mat, c.n, c.ao, i32(c.nut), cen.sh, ne);
    }
    for (var k = 0u; k < 4u; k++) {
        col += shade_surface(ray_dir(pos + SS[k]), subs[k], c, cen.sh, ne);
    }
    // How much of the five samples' mean the pixel shows: all of it where a sample meets
    // another surface than the centre (a silhouette, the other nut, another material inside
    // the pixel); else the most its 3×3 neighbourhood makes of a step in depth or a turn of
    // the normal (`edge_weight`, `edge_list`'s y), so a pixel near such an edge eases in as the
    // edge comes and goes instead of flipping between its centre and the mean.
    let w = select(bitcast<f32>(e.y), 1.0, inside);
    edge_colour_rw[slot] = vec4<f32>(mix(cen.col, col / 5.0, w), 1.0);
}

@fragment
fn fs_shade(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let ip = vec2<i32>(pos.xy);
    let slot = textureLoad(edge_index, ip, 0).r;
    var col = vec3<f32>(0.0);
    if (slot != NONE) {
        col = edge_colour[slot].rgb;
    } else {
        col = shade_centre(ip).col;
    }
    let shown = srgb_encode(clamp(col, vec3<f32>(0.0), vec3<f32>(1.0)));
    let faded = mix(vec3<f32>(u.fade.x), shown, u.fade.y);
    return vec4<f32>(srgb_decode(faded), 1.0);
}
