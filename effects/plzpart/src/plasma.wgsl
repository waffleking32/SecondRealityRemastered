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

// θ = 2πa/4096, with `a` reduced first so f32 keeps its precision.
fn theta(a: f32) -> f32 {
    return TAU * (a - 4096.0 * floor(a / 4096.0)) / 4096.0;
}

fn psini(a: f32) -> f32 {
    let t = theta(a);
    return 55.0 * sin(t) + 5.0 * sin(6.0 * t) + 4.0 * sin(21.0 * t) + 64.0;
}

fn lsini4(a: f32) -> f32 {
    let t = theta(a);
    return (55.0 * sin(t) + 8.0 * sin(5.0 * t) + 2.0 * sin(15.0 * t) + 64.0) * 8.0;
}

fn lsini16(a: f32) -> f32 {
    let t = theta(a);
    return (55.0 * sin(t) + 5.0 * sin(4.0 * t) + 3.0 * sin(17.0 * t) + 64.0) * 16.0;
}

// `plzline`'s value for byte column `r` of line `y` with parameters `c`, mod 256.
fn value(r: f32, y: f32, c: vec4<f32>) -> f32 {
    let b = lsini16(c.y + 320.0 - 4.0 * r + y);
    let d = lsini4(c.w + 16.0 * r + y);
    let v = psini(c.x + 8.0 * r + b) + psini(c.z + 320.0 - 4.0 * r + d + 2.0 * y);
    return v - 256.0 * floor(v / 256.0);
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
        let i = u32(floor(value(r, y, c))) & 255u;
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
