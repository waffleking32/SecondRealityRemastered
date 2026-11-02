// The PLZPART plasma (spec §4 "The plasma"), evaluated per output pixel.
//
// `plasma.rs` maps output pixels to the original's coordinates: `x_orig` in
// pixels of the 320-wide screen and `line` in plasma lines (line 0 is the
// plasma's first line). Rows above `edge_px` are black (a drop).

struct Params {
    k: vec4<f32>,
    l: vec4<f32>,
    // x_orig = map.x + frag.x * map.y; line = map.z + frag.y * map.w
    map: vec4<f32>,
    // x: the drop edge in output pixel rows; y: swap_phase; z: 1 = classic
    misc: vec4<f32>,
};

@group(0) @binding(0) var<uniform> params: Params;
// 256 linear RGB colours (w unused).
@group(0) @binding(1) var<storage, read> palette: array<vec4<f32>, 256>;

const TAU: f32 = 6.283185307179586;
// The output → original map is rational (portrait 180×320 is 80/27 lines a
// row), so some pixel centres land exactly on a cell boundary, where f32
// rounding would pick the cell differently per GPU. Classic nudges its cell
// lookup off such ties.
const TIE_BIAS: f32 = 1.0 / 256.0;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // One triangle covering the viewport.
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// Table address `a` reduced to [0, 4096).
fn reduce(a: f32) -> f32 {
    return a - 4096.0 * floor(a / 4096.0);
}

// sin(n·θ) with θ = 2πa/4096 and `a` already reduced: the turn is taken mod 1
// before `sin`, so backends with a poor large-argument `sin` stay accurate.
fn harmonic(a: f32, n: f32) -> f32 {
    return sin(TAU * fract(n * a / 4096.0));
}

fn psini(address: f32) -> f32 {
    let a = reduce(address);
    return 55.0 * harmonic(a, 1.0) + 5.0 * harmonic(a, 6.0) + 4.0 * harmonic(a, 21.0) + 64.0;
}

fn lsini4(address: f32) -> f32 {
    let a = reduce(address);
    return (55.0 * harmonic(a, 1.0) + 8.0 * harmonic(a, 5.0) + 2.0 * harmonic(a, 15.0) + 64.0)
        * 8.0;
}

fn lsini16(address: f32) -> f32 {
    let a = reduce(address);
    return (55.0 * harmonic(a, 1.0) + 5.0 * harmonic(a, 4.0) + 3.0 * harmonic(a, 17.0) + 64.0)
        * 16.0;
}

fn wrap256(v: f32) -> f32 {
    return v - 256.0 * floor(v / 256.0);
}

// `plzline`'s value for byte column `r` of line `y` with parameters `c`, mod
// 256, continuous (Smooth).
fn value(r: f32, y: f32, c: vec4<f32>) -> f32 {
    let b = lsini16(c.y + 320.0 - 4.0 * r + y);
    let d = lsini4(c.w + 16.0 * r + y);
    return wrap256(psini(c.x + 8.0 * r + b) + psini(c.z + 320.0 - 4.0 * r + d + 2.0 * y));
}

// The same with every lookup truncated to an integer, as the original's
// integer tables are (Classic). All the tables are positive, so floor is
// truncation toward zero.
fn value_int(r: f32, y: f32, c: vec4<f32>) -> u32 {
    let b = floor(lsini16(c.y + 320.0 - 4.0 * r + y));
    let d = floor(lsini4(c.w + 16.0 * r + y));
    let px = floor(psini(c.x + 8.0 * r + b));
    let py = floor(psini(c.z + 320.0 - 4.0 * r + d + 2.0 * y));
    return u32(px + py) & 255u;
}

fn smooth_colour(v: f32) -> vec3<f32> {
    let i = u32(floor(v)) & 255u;
    let f = fract(v);
    return mix(palette[i].rgb, palette[(i + 1u) & 255u].rgb, f);
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    if (frag.y < params.misc.x) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let x_orig = params.map.x + frag.x * params.map.y;
    let line = params.map.z + frag.y * params.map.w;
    if (params.misc.z > 0.5) {
        // Classic: one value per byte (4 pixels) and line, the nearest entry,
        // and k/l checkerboarded per original pixel, swapping every tick.
        let cx = i32(floor(x_orig + TIE_BIAS));
        let cy = i32(floor(line + TIE_BIAS));
        let r = f32(cx >> 2u);
        let y = f32(cy);
        let use_k = ((cx + cy + i32(params.misc.y)) & 1) == 1;
        let c = select(params.l, params.k, use_k);
        let i = value_int(r, y, c);
        return vec4<f32>(palette[i].rgb, 1.0);
    }
    // Smooth: continuous coordinates, aligned so a byte's centre (pixel
    // 4r + 2) and a line's centre (y + 0.5) land on the classic r and y; the
    // palette interpolated and k and l blended 50/50.
    let r = (x_orig - 2.0) / 4.0;
    let y = line - 0.5;
    let ck = smooth_colour(value(r, y, params.k));
    let cl = smooth_colour(value(r, y, params.l));
    return vec4<f32>(0.5 * (ck + cl), 1.0);
}
