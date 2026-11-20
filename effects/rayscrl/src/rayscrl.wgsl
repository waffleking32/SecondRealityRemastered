// RAYSCRL's full-screen passes (spec §4.8): `fs_classic` draws the reference
// grid (§4.2, §4.3, §4.6); `fs_smooth` ray-traces the 1993 scene with the
// strip as a textured plane (§4.4, §4.7). `pass.rs` writes both uniform
// blocks; their slot order is `Frame`'s and `Scene`'s.
//
// Coordinates: `frame.view` maps an output pixel position (pixels, y down) to
// reference units (x, 1.2·row); a reference cell is (x, row) of the original
// 320×200 screen, and cell k covers [k, k + 1).

struct Frame {
    // Output pixel to reference units: ref = p · view.xy + view.zw.
    view: vec4<f32>,
    // x, y: the output's size in pixels.
    size: vec4<f32>,
    // Smooth: t (ticks), N_s, 1 when N_s exists, φ (wavelengths).
    time: vec4<f32>,
    // Smooth's fade, 6-bit units: displayed = max(0, min(C, limit) − sub).
    fade_limit: vec4<f32>,
    fade_sub: vec4<f32>,
    // Classic: the whole tick T, the grid's origin (x0, y0).
    classic: vec4<i32>,
    // Classic: the grid's width and height in cells.
    grid: vec4<i32>,
};

struct Material {
    // pigment rgb, ambient
    a: vec4<f32>,
    // diffuse, phong, reflection
    b: vec4<f32>,
};

struct Scene {
    cam_l: vec4<f32>,
    cam_d: vec4<f32>,
    cam_r: vec4<f32>,
    cam_u: vec4<f32>,
    // The box face: origin, unit normal, and the dual vectors that give
    // (a, b) of a point p as (dot(p − O, da), dot(p − O, db)).
    box_o: vec4<f32>,
    box_n: vec4<f32>,
    box_da: vec4<f32>,
    box_db: vec4<f32>,
    // The fit's 9 coefficients each, col⁺ then row, padded to 12.
    col: array<vec4<f32>, 3>,
    row: array<vec4<f32>, 3>,
    // centre xyz, radius
    spheres: array<vec4<f32>, 2>,
    light: vec4<f32>,
    sphere_mat: Material,
    water_mat: Material,
    sky_mat: Material,
    // water y, |x| bound, |z| bound, sky y
    planes: vec4<f32>,
    // ripple amount, ripple frequency, fog distance, phong size
    ripple: vec4<f32>,
    // strip shift (0.5), strip a max (100), box |a| max, box |b| max
    strip: vec4<f32>,
    // x: 1 when the water reflects the strip.
    flags: vec4<f32>,
};

struct Palettes {
    // Classic: the tick's faded palette, linear.
    classic: array<vec4<f32>, 256>,
    // Smooth: the strip's palette, linear rgb; alpha 1 for a non-zero index.
    strip: array<vec4<f32>, 256>,
};

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<uniform> scene: Scene;
@group(0) @binding(2) var<storage, read> palettes: Palettes;
@group(0) @binding(3) var font: texture_2d<u32>;
@group(0) @binding(4) var grid_texel: texture_2d<u32>;
@group(0) @binding(5) var grid_bg: texture_2d<u32>;
// Smooth's strip: linear colour premultiplied by the mask (index ≠ 0), alpha
// the mask, 400×34 with mips, or the `sword` replacement art (premultiplied,
// a whole multiple of 400×34, review round 4); and its linear clamping
// sampler.
@group(0) @binding(6) var strip_tex: texture_2d<f32>;
@group(0) @binding(7) var strip_sampler: sampler;

const TAU: f32 = 6.283185307179586;
// Some output pixel centres land exactly on a cell boundary (180×320 is
// 40/27 rows a pixel), where f32 rounding would pick the cell differently per
// GPU. Classic nudges its cell lookups off such ties, as TECHNO's.
const TIE_BIAS: f32 = 1.0 / 256.0;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// Output pixel position to reference cell space (x, row).
fn to_cell(p: vec2<f32>) -> vec2<f32> {
    let r = p * frame.view.xy + frame.view.zw;
    return vec2<f32>(r.x, r.y / 1.2);
}

// ---------------------------------------------------------------- classic

const NO_LIST: u32 = 0xFFFFu;
const MAP_STRIDE: u32 = 8192u;
const WINDOW_COLUMNS: i32 = 158;
const SCROLL_TICK: i32 = 654;
const BLIT_TICK: i32 = 7;
const SCP_MAX: i32 = 390;

@fragment
fn fs_classic(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let t = frame.classic.x;
    if (t < BLIT_TICK) {
        return vec4<f32>(palettes.classic[0].rgb, 1.0);
    }
    let c = vec2<i32>(floor(to_cell(pos.xy) + TIE_BIAS));
    // Outside the grid (beyond the 1:4..4:1 clamp) the edge cells repeat.
    let g = clamp(c - frame.classic.yz, vec2<i32>(0), frame.grid.xy - 1);
    var index = textureLoad(grid_bg, g, 0).r;
    let p = textureLoad(grid_texel, g, 0).r;
    if (p != NO_LIST) {
        let m = i32(p / MAP_STRIDE);
        let i = i32(p % MAP_STRIDE);
        let since = t - SCROLL_TICK - m;
        if (since >= 0) {
            // N_m = ⌊(T − 654 − m)/3⌋, non-negative here.
            let n = since / 3;
            let j = n - (WINDOW_COLUMNS + 1) + i % WINDOW_COLUMNS;
            if (j >= 0) {
                let v = textureLoad(font, vec2<i32>(min(j, SCP_MAX), i / WINDOW_COLUMNS), 0).r;
                if (v != 0u) {
                    index = v;
                }
            }
        }
    }
    return vec4<f32>(palettes.classic[index].rgb, 1.0);
}

// ---------------------------------------------------------------- smooth

// A hit counts beyond this; reflection and shadow rays start 10⁻² off the
// surface (f32, world units up to ~10³).
const HIT_EPS: f32 = 1e-4;
const NORMAL_OFFSET: f32 = 1e-2;
// The camera segment plus at most 5 reflections.
const LEVELS: u32 = 6u;
// SMOOTH_SAMPLES in `pass.rs`.
const SAMPLES: u32 = 4u;
// The samples' extent in output pixels (−3/8..3/8).
const SAMPLE_EXTENT: f32 = 0.75;
// One sample's share of the pixel's footprint, per axis: the four samples sit
// a quarter pixel apart on each axis (−3/8, −1/8, 1/8, 3/8), so four boxes a
// quarter pixel wide add up to the one-output-pixel box of the sharp rule
// (sharp-pixels spec §2.1) along either axis.
const SAMPLE_FOOTPRINT: f32 = 0.25;
const STRIP_SIZE: vec2<f32> = vec2<f32>(400.0, 34.0);

const NONE: u32 = 0u;
const SPHERE0: u32 = 1u;
const SPHERE1: u32 = 2u;
const WATER: u32 = 3u;
const SKY: u32 = 4u;

struct Hit {
    t: f32,
    surface: u32,
};

// §4.1: the camera ray at reference position r (cell space, continuous).
fn camera_ray(r: vec2<f32>) -> vec3<f32> {
    let x0 = r.x / 320.0 - 0.5;
    let y0 = 0.5 - r.y / 200.0;
    return normalize(scene.cam_d.xyz + x0 * scene.cam_r.xyz + y0 * scene.cam_u.xyz);
}

// The nearer root, if beyond HIT_EPS; a miss is −1. The stable form: the
// distance² of the chord's midpoint from the centre.
fn sphere_hit(o: vec3<f32>, d: vec3<f32>, s: vec4<f32>) -> f32 {
    let oc = o - s.xyz;
    let b = dot(oc, d);
    let q = oc - b * d;
    let h = s.w * s.w - dot(q, q);
    if (h < 0.0) {
        return -1.0;
    }
    let t = -b - sqrt(h);
    return select(-1.0, t, t > HIT_EPS);
}

fn water_hit(o: vec3<f32>, d: vec3<f32>) -> f32 {
    if (d.y >= 0.0) {
        return -1.0;
    }
    let t = (scene.planes.x - o.y) / d.y;
    if (t <= HIT_EPS) {
        return -1.0;
    }
    let p = o + d * t;
    if (abs(p.x) > scene.planes.y || abs(p.z) > scene.planes.z) {
        return -1.0;
    }
    return t;
}

fn sky_hit(o: vec3<f32>, d: vec3<f32>) -> f32 {
    if (d.y == 0.0) {
        return -1.0;
    }
    let t = (scene.planes.w - o.y) / d.y;
    return select(-1.0, t, t > HIT_EPS);
}

fn nearest(o: vec3<f32>, d: vec3<f32>) -> Hit {
    var best = Hit(3.4e38, NONE);
    let t0 = sphere_hit(o, d, scene.spheres[0]);
    if (t0 > 0.0 && t0 < best.t) {
        best = Hit(t0, SPHERE0);
    }
    let t1 = sphere_hit(o, d, scene.spheres[1]);
    if (t1 > 0.0 && t1 < best.t) {
        best = Hit(t1, SPHERE1);
    }
    let tw = water_hit(o, d);
    if (tw > 0.0 && tw < best.t) {
        best = Hit(tw, WATER);
    }
    let ts = sky_hit(o, d);
    if (ts > 0.0 && ts < best.t) {
        best = Hit(ts, SKY);
    }
    return best;
}

fn in_shadow(p: vec3<f32>) -> bool {
    let to = scene.light.xyz - p;
    let dist = length(to);
    let d = to / dist;
    for (var i = 0u; i < 2u; i++) {
        let t = sphere_hit(p, d, scene.spheres[i]);
        if (t > 0.0 && t < dist) {
            return true;
        }
    }
    return false;
}

// §4.4: one wave source at the origin, phase φ in wavelengths.
fn ripple_normal(p: vec3<f32>, phase: f32) -> vec3<f32> {
    var l = length(p);
    if (l == 0.0) {
        l = 1.0;
    }
    let k = scene.ripple.x * sin(TAU * fract(scene.ripple.y * l - phase)) / l;
    return normalize(vec3<f32>(0.0, 1.0, 0.0) + p * k);
}

fn normal_at(p: vec3<f32>, d: vec3<f32>, surface: u32) -> vec3<f32> {
    switch surface {
        case SPHERE0: {
            return normalize(p - scene.spheres[0].xyz);
        }
        case SPHERE1: {
            return normalize(p - scene.spheres[1].xyz);
        }
        case WATER: {
            return ripple_normal(p, frame.time.w);
        }
        default: {
            return vec3<f32>(0.0, -sign(d.y), 0.0);
        }
    }
}

fn material(surface: u32) -> Material {
    switch surface {
        case SPHERE0, SPHERE1: {
            return scene.sphere_mat;
        }
        case WATER: {
            return scene.water_mat;
        }
        default: {
            return scene.sky_mat;
        }
    }
}

// The face's hit (t, a, b) with a ≤ the strip's limit, or t < 0.
fn strip_box_hit(o: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    let n = scene.box_n.xyz;
    let dn = dot(d, n);
    if (abs(dn) < 1e-8) {
        return vec3<f32>(-1.0, 0.0, 0.0);
    }
    let t = dot(scene.box_o.xyz - o, n) / dn;
    if (t <= HIT_EPS) {
        return vec3<f32>(-1.0, 0.0, 0.0);
    }
    let p = o + d * t - scene.box_o.xyz;
    let a = dot(p, scene.box_da.xyz);
    let b = dot(p, scene.box_db.xyz);
    if (abs(a) > scene.strip.z || abs(b) > scene.strip.w || a > scene.strip.y) {
        return vec3<f32>(-1.0, 0.0, 0.0);
    }
    return vec3<f32>(t, a, b);
}

// The fit's polynomial with coefficients c0..c2 (§4.5). The callers pass the
// uniform's vec4s, not the array: copying a uniform array into a function
// argument is a function-scope array, which Dozen handles badly.
fn fit(c0: vec4<f32>, c1: vec4<f32>, c2: vec4<f32>, a: f32, b: f32) -> f32 {
    let x = a / 100.0;
    let y = b / 32.0;
    let x2 = x * x;
    return c0.x + c0.y * x + c0.z * x2 + c0.w * x2 * x + c1.x * x2 * x2 + c1.y * y + c1.z * x * y
        + c1.w * x2 * y + c2.x * y * y;
}

fn fit_col(a: f32, b: f32) -> f32 {
    return fit(scene.col[0], scene.col[1], scene.col[2], a, b);
}

fn fit_row(a: f32, b: f32) -> f32 {
    return fit(scene.row[0], scene.row[1], scene.row[2], a, b);
}

// §4.7: the strip coordinates (u, v, w) at face point (a, b).
fn strip_uvw(a: f32, b: f32) -> vec3<f32> {
    let s = scene.strip.x;
    let w = fit_col(a + s, b) - 1.0;
    let u = frame.time.y + w - 158.5;
    let v = 33.5 - fit_row(a + s, b);
    return vec3<f32>(u, v, w);
}

// The strip at strip position (u, v) as sharp pixels (review round 3; the
// sharp-pixels spec §2): premultiplied linear rgb and coverage. `fw` is the
// whole output pixel's footprint in strip texels per axis; each sample takes
// its quarter of it, and the pixel's own footprint sets the hand-over to the
// filtered mips. Replacement art is the filtered picture (de-ringed
// Catmull-Rom, `picture_sample`) at the view's level in its own texels, so
// a 4x file magnified shows smooth edges and minified uses its mips (review
// round 4). Nothing past the strip's 400 × 34 is sampled: its edges are the
// coverage of the footprint inside it.
fn strip_pixels(uv: vec2<f32>, fw: vec2<f32>) -> vec4<f32> {
    // The level in the texture's own texels: the strip's footprint times
    // the art's multiple (1 for the decoded strip; review round 4).
    let scale = picture_art_scale(strip_tex, STRIP_SIZE);
    let lod = picture_pixels_lod(strip_tex, fw * scale, 0.0, STRIP_SIZE * scale);
    let c = picture_pixels(strip_tex, strip_sampler, uv / STRIP_SIZE, fw * SAMPLE_FOOTPRINT, lod, STRIP_SIZE);
    let k = fw * SAMPLE_FOOTPRINT;
    let rect = picture_cover(uv.x, max(k.x, PICTURE_MIN_FOOTPRINT), 0.0, STRIP_SIZE.x)
        * picture_cover(uv.y, max(k.y, PICTURE_MIN_FOOTPRINT), 0.0, STRIP_SIZE.y);
    return c * rect;
}

// One segment's shading is a map of the colour beyond it, per channel:
// x ↦ min(hk, ak + bk·x) (§4.4's clamped level, then §4.7's strip over it).
// Such maps compose into the same form, so `fs_smooth` folds a path front to
// back exactly as the recursion folds back to front, with no per-level stack:
// F = (hi, a, b), F ∘ (hk, ak, bk) = (min(hi, a + b·hk), a + b·ak, b·bk).

// The strip's colour (display units) and coverage at (u, v, w), the output
// pixel's footprint `fw` in strip texels per axis. The window's columns
// [−0.5, 157.5) are a hard edge as the strip's own.
fn strip_colour(uvw: vec3<f32>, fw: vec2<f32>) -> vec4<f32> {
    let window = picture_cover(uvw.z, max(fw.x * SAMPLE_FOOTPRINT, PICTURE_MIN_FOOTPRINT), -0.5, 157.5);
    let f = strip_pixels(uvw.xy, fw);
    if (window <= 0.0 || f.a <= 1e-4) {
        return vec4<f32>(0.0);
    }
    let lin = clamp(f.rgb / f.a, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(srgb_encode(lin), window * clamp(f.a, 0.0, 1.0));
}

// Sample s's offset in output pixels: (−1/8, −3/8) turned by s quarter
// turns, the rotated grid (±1/8, ±3/8), (±3/8, ∓1/8).
fn rgss(s: u32) -> vec2<f32> {
    var v = vec2<f32>(-0.125, -0.375);
    for (var i = 0u; i < s; i++) {
        v = vec2<f32>(-v.y, v.x);
    }
    return v;
}

// The strip coordinates (u, v) that the sample through reference position r
// sees at level k, if its path to that level is `want` and it crosses the
// strip there (z = 1), else z = 0: the geometry alone, no shading.
fn strip_seen_at(r: vec2<f32>, k: u32, want: u32) -> vec3<f32> {
    var o = scene.cam_l.xyz;
    var d = camera_ray(r);
    var id = 1u;
    var test = true;
    for (var level = 0u; level < LEVELS; level++) {
        let h = nearest(o, d);
        if (level == k) {
            if (id == want && test) {
                let sh = strip_box_hit(o, d);
                if (sh.x > 0.0 && sh.x < h.t) {
                    return vec3<f32>(strip_uvw(sh.y, sh.z).xy, 1.0);
                }
            }
            break;
        }
        if (h.surface == NONE || h.surface == SKY) {
            break;
        }
        let p = o + d * h.t;
        let n = normal_at(p, d, h.surface);
        id = id * 5u + h.surface;
        test = h.surface != WATER || scene.flags.x > 0.5;
        o = p + n * NORMAL_OFFSET;
        d = reflect(d, n);
    }
    return vec3<f32>(0.0);
}

// Sample s's colour, display units: §4.4 with the strip composited on every
// segment it crosses (§4.7), folded front to back.
//
// Each sample is traced alone with scalar state: per-sample arrays (a
// lockstep trace, a per-level stack) spill to local memory on Dozen and ran
// at 14.7 ms a 4K frame against 4 ms, and Dozen's compiler crashes on
// function-scope arrays of structs.
fn trace(pos: vec2<f32>, s: u32) -> vec3<f32> {
    let has_strip = frame.time.z > 0.5;
    var o = scene.cam_l.xyz;
    var d = camera_ray(to_cell(pos + rgss(s)));
    var id = 1u;
    var strip_test = true;
    // F = x ↦ min(f_hi, f_a + f_b·x), the identity to start.
    var f_hi = vec3<f32>(3.4e38);
    var f_a = vec3<f32>(0.0);
    var f_b = vec3<f32>(1.0);
    for (var k = 0u; k < LEVELS; k++) {
        let h = nearest(o, d);
        // The strip over this segment: coverage c, colour st.
        var st = vec4<f32>(0.0);
        if (has_strip && strip_test) {
            let sh = strip_box_hit(o, d);
            if (sh.x > 0.0 && sh.x < h.t) {
                let uvw = strip_uvw(sh.y, sh.z);
                // The pixel's footprint in strip texels: the spread of (u, v)
                // over its samples on the same path, per axis, over the
                // samples' extent (no screen-space derivatives: the path
                // branches per sample).
                var lo = uvw.xy;
                var hi = lo;
                for (var q = 0u; q < SAMPLES; q++) {
                    if (q == s) {
                        continue;
                    }
                    let other = strip_seen_at(to_cell(pos + rgss(q)), k, id);
                    if (other.z > 0.5) {
                        lo = min(lo, other.xy);
                        hi = max(hi, other.xy);
                    }
                }
                st = strip_colour(uvw, (hi - lo) / SAMPLE_EXTENT);
            }
        }
        let c = st.a;
        let over = c * st.rgb;
        if (h.surface == NONE) {
            // Nothing behind: black under the strip.
            return min(f_hi, f_a + f_b * over);
        }
        let p = o + d * h.t;
        let nrm = normal_at(p, d, h.surface);
        let m = material(h.surface);
        let l = normalize(scene.light.xyz - p);
        var nl = dot(nrm, l);
        if (h.surface == SKY) {
            // The light is below the sky.
            nl = abs(nl);
        }
        var local = m.a.rgb * m.a.w;
        let off = p + nrm * NORMAL_OFFSET;
        let rd = reflect(d, nrm);
        if (nl > 0.0 && !in_shadow(off)) {
            local += m.a.rgb * (m.b.x * nl);
            let rl = dot(rd, l);
            if (m.b.y > 0.0 && rl > 0.0) {
                local += vec3<f32>(m.b.y * pow(rl, scene.ripple.w));
            }
        }
        let fog = exp(-h.t / scene.ripple.z);
        // This level: c·S + (1 − c)·min(1, (local + r·x)·fog).
        let hk = over + vec3<f32>(1.0 - c);
        let ak = over + (1.0 - c) * fog * local;
        let bk = vec3<f32>((1.0 - c) * fog * m.b.z);
        f_hi = min(f_hi, f_a + f_b * hk);
        f_a = f_a + f_b * ak;
        f_b = f_b * bk;
        if (m.b.z <= 0.0) {
            break;
        }
        id = id * 5u + h.surface;
        strip_test = h.surface != WATER || scene.flags.x > 0.5;
        o = off;
        d = rd;
    }
    // Beyond the last level (5 reflections) the colour is black: F(0).
    return min(f_hi, f_a);
}

@fragment
fn fs_smooth(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    var sum = vec3<f32>(0.0);
    for (var s = 0u; s < SAMPLES; s++) {
        let c = trace(pos.xy, s);
        // The fade, 6-bit units, then the decode.
        let six = max(min(c * 63.0, frame.fade_limit.rgb) - frame.fade_sub.rgb, vec3<f32>(0.0));
        sum += srgb_decode(six / 63.0);
    }
    return vec4<f32>(sum / f32(SAMPLES), 1.0);
}
