// PANICEND's full-screen pass (spec §4.2–§4.4). `pass.rs` writes the
// uniform block; its slot order is `U`'s.
//
// Coordinates: `view` is `techno::pass::troll_transform` (smooth) or
// `pass::classic_transform` (classic): an output pixel position to the
// troll's units (x, 0.6·row) of its 320×400 picture. "Rows"
// below are troll rows. Every colour is a 6-bit display value, decoded to
// linear here.

// The analytic CRT glow (ruling PE5): `colour·k·exp(−(d/σ)²)` outside each
// shape, d in units. The band's and line's k is BAND_GLOW_K·f/60, and fades
// out with the line's last GLOW_FADE_L of ℓ, so it does not pop off at 59.5.
const BAND_GLOW_K: f32 = 0.5;
const GLOW_FADE_L: f32 = 0.1;
const BAND_GLOW_SIGMA: f32 = 3.0;
const DOT_GLOW_K: f32 = 0.8;
const DOT_GLOW_SIGMA: f32 = 1.5;

// The dot: a disc of radius 0.6 units at pixel (160, 100)'s centre.
const DOT_CENTRE: vec2<f32> = vec2<f32>(160.5, 120.6);
const DOT_RADIUS: f32 = 0.6;
// The squeeze's source centre row.
const MIDDLE: f32 = 200.0;
// One troll row in units.
const ROW_UNITS: f32 = 0.6;
// TECHNO's tie nudge for classic's cell lookups (`techno.wgsl`).
const TIE_BIAS: f32 = 1.0 / 256.0;

struct U {
    // The troll transform: [kx, ky, cx, cy], units = p·k + c.
    view: vec4<f32>,
    // x: 1 = classic; y: R; z: H; w: c (rows).
    misc: vec4<f32>,
    // x: f (fade, 0–60); y: w (flash); z: ℓ (line fraction); w: m (box mix).
    curves: vec4<f32>,
    // x: the phase (0 band or line, 1 black, 2 dot); y: the dot's 6-bit
    // brightness.
    phase: vec4<f32>,
    // rgb: the troll's mean 6-bit colour (the band's glow colour, unfaded).
    mean: vec4<f32>,
    // xy: the output's width and height in pixels; zw: its left and right
    // edges in units.
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> palette: array<vec4<i32>, 256>;
@group(0) @binding(2) var<storage, read> dac: array<vec4<i32>, 256>;
@group(0) @binding(3) var troll_pic: texture_2d<u32>;
@group(0) @binding(4) var sums: texture_2d<f32>;
@group(0) @binding(5) var frame_pic: texture_2d<u32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

fn decode6(c: vec3<f32>) -> vec3<f32> {
    return srgb_decode(clamp(c, vec3<f32>(0.0), vec3<f32>(63.0)) / 63.0);
}

fn grey(v: f32) -> vec3<f32> {
    return decode6(vec3<f32>(v));
}

// ---- Classic (spec §4.2) ----

fn classic(p: vec2<f32>) -> vec3<f32> {
    let r = p * u.view.xy + u.view.zw;
    let cell = floor(vec2<f32>(r.x, r.y / ROW_UNITS) + TIE_BIAS);
    let c = clamp(vec2<i32>(cell), vec2<i32>(0, 0), vec2<i32>(319, 399));
    let index = textureLoad(frame_pic, c, 0).r;
    return decode6(vec3<f32>(dac[index].rgb));
}

// ---- Smooth (spec §4.3) ----

// The faded, flashed 6-bit colour of a texel: index 0 shows the flash.
fn faded(index: u32) -> vec3<f32> {
    let f = u.curves.x;
    if (index == 0u) {
        return vec3<f32>(u.curves.y * 63.0);
    }
    let v = vec3<f32>(palette[index].rgb);
    return (f * 63.0 + v * (64.0 - f)) / 64.0;
}

// TECHNO's rest frame: rows clamp to the picture (TC4), columns to the
// painted 44–276 (TC6 at full weight).
fn texel(t: vec2<i32>) -> vec3<f32> {
    let c = vec2<i32>(clamp(t.x, 44, 276), clamp(t.y, 0, 399));
    return decode6(faded(textureLoad(troll_pic, c, 0).r));
}

// Catmull-Rom weights for taps −1, 0, 1, 2 at fraction t. Copied from
// `effects/techno/src/techno.wgsl`'s `catmull_rom` (TECHNO's shader exposes
// no module to share).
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

// TECHNO's smooth troll at source (x, row), as `techno.wgsl`'s `troll`.
fn bicubic(s: vec2<f32>) -> vec3<f32> {
    let q = s - 0.5;
    let base = floor(q);
    let wx = catmull_rom(q.x - base.x);
    let wy = catmull_rom(q.y - base.y);
    let b = vec2<i32>(base);
    var sum = vec3<f32>(0.0);
    for (var j = 0; j < 4; j++) {
        var row = vec3<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            row += wx[i] * texel(b + vec2<i32>(i - 1, j - 1));
        }
        sum += wy[j] * row;
    }
    return clamp(sum, vec3<f32>(0.0), vec3<f32>(1.0));
}

// The running sums (S.rgb, N) of painted column `col` (0–232) at row
// boundary z, continuous: linear between boundaries, and extending the edge
// rows beyond 0–400 (TC4).
fn prefix(col: i32, z: f32) -> vec4<f32> {
    if (z <= 0.0) {
        return z * textureLoad(sums, vec2<i32>(col, 1), 0);
    }
    if (z >= 400.0) {
        let s400 = textureLoad(sums, vec2<i32>(col, 400), 0);
        let s399 = textureLoad(sums, vec2<i32>(col, 399), 0);
        return s400 + (z - 400.0) * (s400 - s399);
    }
    let j = floor(z);
    let a = textureLoad(sums, vec2<i32>(col, i32(j)), 0);
    let b = textureLoad(sums, vec2<i32>(col, i32(j) + 1), 0);
    return mix(a, b, z - j);
}

// The box average of source rows [a, b] (b − a ≥ 1) at column x, faded,
// flashed and decoded.
fn box_column(x: i32, a: f32, b: f32) -> vec3<f32> {
    let col = clamp(x, 44, 276) - 44;
    let avg = (prefix(col, b) - prefix(col, a)) / (b - a);
    let f = u.curves.x;
    let six = (avg.w * f * 63.0 + avg.rgb * (64.0 - f)) / 64.0
        + (1.0 - avg.w) * u.curves.y * 63.0;
    return decode6(six);
}

// Four Catmull-Rom columns of box averages over source rows [a, b].
fn boxed(x: f32, a: f32, b: f32) -> vec3<f32> {
    let q = x - 0.5;
    let base = floor(q);
    let wx = catmull_rom(q - base);
    let bx = i32(base);
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        sum += wx[i] * box_column(bx + i - 1, a, b);
    }
    return clamp(sum, vec3<f32>(0.0), vec3<f32>(1.0));
}

// The distance from p to the rectangle [lo, hi].
fn rect_distance(p: vec2<f32>, lo: vec2<f32>, hi: vec2<f32>) -> f32 {
    let d = max(max(lo - p, p - hi), vec2<f32>(0.0));
    return length(d);
}

fn glow(d: f32, k: f32, sigma: f32) -> f32 {
    let x = d / sigma;
    return k * exp(-x * x);
}

// The band, or (from 13) the line: the squeezed rest frame between rows
// c ± H, from unit x xl to xr, over the flash, with its glow.
fn band(p: vec2<f32>) -> vec3<f32> {
    let r = p * u.view.xy + u.view.zw;
    let y = r.y / ROW_UNITS;
    let dy = u.view.y / ROW_UNITS;
    let dx = u.view.x;
    let rr = u.misc.y;
    let h = u.misc.z;
    let c = u.misc.w;
    let l = u.curves.z;
    let m = u.curves.w;
    let xl = 160.5 - l * (160.5 - u.size.z);
    let xr = 160.5 + l * (u.size.w - 160.5);

    // Coverage: the pixel's overlap with the band, over one output pixel.
    let top = max(y - 0.5 * dy, c - h);
    let bottom = min(y + 0.5 * dy, c + h);
    let cov_y = clamp((bottom - top) / dy, 0.0, 1.0);
    let left = max(r.x - 0.5 * dx, xl);
    let right = min(r.x + 0.5 * dx, xr);
    let cov_x = clamp((right - left) / dx, 0.0, 1.0);
    let cov = cov_y * cov_x;

    let outside = grey(u.curves.y * 63.0);
    var inside = vec3<f32>(0.0);
    if (cov > 0.0) {
        let scale = rr / h;
        var cr = vec3<f32>(0.0);
        var bx = vec3<f32>(0.0);
        if (m < 1.0) {
            let s = MIDDLE + (clamp(y, c - h, c + h) - c) * scale;
            cr = bicubic(vec2<f32>(r.x, s));
        }
        if (m > 0.0) {
            var a = MIDDLE + (top - c) * scale;
            var b = MIDDLE + (bottom - c) * scale;
            let mid = 0.5 * (a + b);
            let half_rows = max(0.5 * (b - a), 0.5);
            a = mid - half_rows;
            b = mid + half_rows;
            bx = boxed(r.x, a, b);
        }
        inside = mix(cr, bx, m);
    }
    var col = mix(outside, inside, cov);

    // The glow, outside the shape only.
    let f = u.curves.x;
    let k = BAND_GLOW_K * f / 60.0 * clamp(l / GLOW_FADE_L, 0.0, 1.0);
    if (k > 0.0 && cov < 1.0) {
        let lo = vec2<f32>(xl, (c - h) * ROW_UNITS);
        let hi = vec2<f32>(xr, (c + h) * ROW_UNITS);
        let d = rect_distance(r, lo, hi);
        let mean = decode6((f * 63.0 + u.mean.rgb * (64.0 - f)) / 64.0);
        col += (1.0 - cov) * mean * glow(d, k, BAND_GLOW_SIGMA);
    }
    return col;
}

// The dot from 61: a round spot, its edge over one output pixel, with its
// glow.
fn spot(p: vec2<f32>) -> vec3<f32> {
    let r = p * u.view.xy + u.view.zw;
    let d = length(r - DOT_CENTRE);
    let cov = clamp((DOT_RADIUS - d) / u.view.x + 0.5, 0.0, 1.0);
    let c = grey(u.phase.y);
    let halo = c * glow(max(d - DOT_RADIUS, 0.0), DOT_GLOW_K, DOT_GLOW_SIGMA);
    return cov * c + (1.0 - cov) * halo;
}

@fragment
fn fs(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
    let p = frag.xy;
    var c = vec3<f32>(0.0);
    if (u.misc.x > 0.5) {
        c = classic(p);
    } else {
        let phase = u32(u.phase.x);
        if (phase == 0u) {
            c = band(p);
        } else if (phase == 2u) {
            c = spot(p);
        }
    }
    return vec4<f32>(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0);
}
