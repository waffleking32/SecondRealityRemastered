// BEGLOGO's, JPLOGO's and ENDLOGO's full-screen pass (spec §4.1–§4.6).
// `pass.rs` writes the uniform block; its slot order is `U`'s.
//
// Coordinates: `view` maps an output pixel position to units (x, 0.6·row)
// of the 320×400 screen. Every colour is a 6-bit display value, faded in
// 6-bit units, then decoded to linear (`srgb_decode(v/63)`).

// One 320×400 row in units.
const ROW_UNITS: f32 = 0.6;
// TECHNO's tie nudge for classic's cell lookups (`techno.wgsl`).
const TIE_BIAS: f32 = 1.0 / 256.0;
// The jelly's row table starts at row −160 (`jelly::ROW_MIN`), 560 rows.
const ROW_MIN: i32 = -160;
const ROWS: i32 = 560;
// The strip at rest: width 184, centred on x 160.5, 185 bytes.
const REST_WIDTH: i32 = 184;
const STRIP_BYTES: f32 = 185.0;
const CENTRE_X: f32 = 160.5;
const PI: f32 = 3.14159265358979;

struct U {
    // [kx, ky, cx, cy]: units = p·k + c.
    view: vec4<f32>,
    // x: mode (0 picture, 1 jelly); y: 1 = classic; z: the background
    // index; w: jelly classic's phase (0 entry, 1 row table).
    misc: vec4<f32>,
    // x: the fade kind (0 white, 1 in, 2 held, 3 out, 4 black); y: c.
    fade: vec4<f32>,
    // Jelly. Classic entry: z = ⌊s·k⌋. Smooth: x, y = the jelly's top and
    // bottom rows on screen (y1 − s·k, y2 − s·k); w = xsc.
    jelly: vec4<f32>,
    // xy: the output's width and height in pixels.
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> pal: array<vec4<u32>, 256>;
@group(0) @binding(2) var<storage, read> rows: array<vec2<i32>, 560>;
@group(0) @binding(3) var pic: texture_2d<u32>;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let uv = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
}

// The fade over one 6-bit colour (`fade::apply`).
fn fade6(v: vec3<f32>) -> vec3<f32> {
    let c = u.fade.y;
    switch (i32(u.fade.x)) {
        case 0: {
            return vec3<f32>(63.0);
        }
        case 1: {
            return ((128.0 - c) * 63.0 + v * c) / 128.0;
        }
        case 2: {
            return v;
        }
        case 3: {
            return v * c / 64.0;
        }
        default: {
            return vec3<f32>(0.0);
        }
    }
}

// An index's colour, faded and decoded to linear.
fn colour(index: u32) -> vec3<f32> {
    let six = fade6(vec3<f32>(pal[index].rgb));
    return srgb_decode(clamp(six, vec3<f32>(0.0), vec3<f32>(63.0)) / 63.0);
}

fn units(p: vec2<f32>) -> vec2<f32> {
    return p * u.view.xy + u.view.zw;
}

// ---- Texels ----

// The picture's index at texel t; outside it the background (ruling BL3).
fn picture_index(t: vec2<i32>) -> u32 {
    let d = vec2<i32>(textureDimensions(pic));
    if (any(t < vec2<i32>(0)) || any(t >= d)) {
        return u32(u.misc.z);
    }
    return textureLoad(pic, t, 0).r;
}

// The strip's index at texel t, clamped to its edge.
fn strip_index(t: vec2<i32>) -> u32 {
    let d = vec2<i32>(textureDimensions(pic));
    return textureLoad(pic, clamp(t, vec2<i32>(0), d - 1), 0).r;
}

fn tap(t: vec2<i32>, strip: bool) -> vec3<f32> {
    if (strip) {
        return colour(strip_index(t));
    }
    return colour(picture_index(t));
}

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

// Smooth's filter at texel position s (spec §4.2): Catmull-Rom over 4×4
// taps in linear light, clamped per channel to the min/max of the 2×2
// nearest taps (de-ringing, ruling SR1).
fn filtered(s: vec2<f32>, strip: bool) -> vec3<f32> {
    let q = s - 0.5;
    let base = floor(q);
    let wx = catmull_rom(q.x - base.x);
    let wy = catmull_rom(q.y - base.y);
    let b = vec2<i32>(base);
    var sum = vec3<f32>(0.0);
    var lo = vec3<f32>(1.0e9);
    var hi = vec3<f32>(-1.0e9);
    for (var j = 0; j < 4; j++) {
        var row = vec3<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            let c = tap(b + vec2<i32>(i - 1, j - 1), strip);
            row += wx[i] * c;
            if ((i == 1 || i == 2) && (j == 1 || j == 2)) {
                lo = min(lo, c);
                hi = max(hi, c);
            }
        }
        sum += wy[j] * row;
    }
    return clamp(sum, lo, hi);
}

// ---- Picture mode (BEGLOGO, ENDLOGO) ----

fn picture_mode(p: vec2<f32>) -> vec3<f32> {
    let r = units(p);
    let s = vec2<f32>(r.x, r.y / ROW_UNITS);
    if (u.misc.y > 0.5) {
        return colour(picture_index(vec2<i32>(floor(s + TIE_BIAS))));
    }
    return filtered(s, false);
}

// ---- Jelly mode (JPLOGO) ----

// `zoom_byte` (`DOL.C`'s `linezoom`): strip row b at width a, column x.
fn zoom_byte(b: i32, a: i32, x: i32) -> u32 {
    if (x < 32 || x >= 288) {
        return 0u;
    }
    let index = i32(min(bitcast<u32>(a) & 0xffffu, 318u) & ~1u);
    if (index == 0) {
        return 0u;
    }
    let w = clamp(index, 140, 244);
    let le = 160 - w / 2;
    let ri = 160 + w / 2;
    let c = ri - le + 1;
    if (x < le || x > ri) {
        return 0u;
    }
    return strip_index(vec2<i32>(((x - le) * 185 + c / 2) / c, b));
}

fn jelly_classic(p: vec2<f32>) -> vec3<f32> {
    let r = units(p);
    let cell = vec2<i32>(floor(vec2<f32>(r.x, r.y / ROW_UNITS) + TIE_BIAS));
    let x = cell.x;
    let y = cell.y;
    var index = 0u;
    if (u.misc.w < 0.5) {
        // The entry: memory row y + ⌊s·k⌋ at rest width, for any row.
        let m = y + i32(u.jelly.z);
        if (m >= 0 && m < 400) {
            index = zoom_byte(m, REST_WIDTH, x);
        }
    } else if (y >= ROW_MIN && y < ROW_MIN + ROWS) {
        let e = rows[y - ROW_MIN];
        if (e.x >= 0) {
            index = zoom_byte(e.x, e.y, x);
        }
    }
    return colour(index);
}

// One smooth jelly sample at output position p (spec §4.5, ruling JL5).
fn jelly_sample(p: vec2<f32>) -> vec3<f32> {
    let r = units(p);
    let row = r.y / ROW_UNITS;
    let y1 = u.jelly.x;
    let y2 = u.jelly.y;
    if (row < y1 || row >= y2) {
        return colour(0u);
    }
    let v = (row - y1) * 400.0 / (y2 - y1);
    let a = 184.0 + 256.0 * sin(2.0 * PI * v * 32.0 / 25.0 / 1024.0) * u.jelly.w / 64.0;
    let half = (a + 1.0) / 2.0;
    if (abs(r.x - CENTRE_X) >= half) {
        return colour(0u);
    }
    let col = (r.x - (CENTRE_X - half)) * STRIP_BYTES / (a + 1.0);
    return filtered(vec2<f32>(col, v), true);
}

// 4× rotated-grid samples a pixel, averaged in linear light.
fn jelly_smooth(p: vec2<f32>) -> vec3<f32> {
    var rgss = array<vec2<f32>, 4>(
        vec2<f32>(-0.125, -0.375),
        vec2<f32>(0.375, -0.125),
        vec2<f32>(0.125, 0.375),
        vec2<f32>(-0.375, 0.125),
    );
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        sum += jelly_sample(p + rgss[i]);
    }
    return sum * 0.25;
}

@fragment
fn fs(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let p = pos.xy;
    var c: vec3<f32>;
    if (u.misc.x < 0.5) {
        c = picture_mode(p);
    } else if (u.misc.y > 0.5) {
        c = jelly_classic(p);
    } else {
        c = jelly_smooth(p);
    }
    return vec4<f32>(c, 1.0);
}
