// BEGLOGO's, JPLOGO's and ENDLOGO's full-screen pass (spec §4.1–§4.6).
// `pass.rs` writes the uniform block; its slot order is `U`'s.
//
// Coordinates: `view` maps an output pixel position to units (x, 0.6·row)
// of the 320×400 screen. Every colour is a 6-bit display value, faded in
// 6-bit units, then decoded to linear (`srgb_decode(v/63)`).

// `pass.rs` prepends the constants it shares with this shader: ROW_UNITS (one
// 320×400 row in units); the jelly's row table, ROWS rows from ROW_MIN; the
// strip's rest width REST_WIDTH and its STRIP_WIDTH (= STRIP_BYTES) by
// STRIP_HEIGHT bytes; PICTURE_SIZE, the smooth picture (its own pixels, or
// replacement art at a multiple), of which JPLOGO's strip is the columns from
// STRIP_LEFT.

// A pixel centre exactly on a cell edge goes to the same cell on every GPU
// (as `effects/techno/src/pass.rs`'s TIE_BIAS).
const TIE_BIAS: f32 = 1.0 / 256.0;
// The strip at rest is centred on x 160.5.
const CENTRE_X: f32 = 160.5;
const PI: f32 = 3.14159265358979;

struct U {
    // [kx, ky, cx, cy]: units = p·k + c.
    view: vec4<f32>,
    // x: mode (0 picture, 1 jelly); y: 1 = classic; z: the background
    // index; w: jelly classic's phase (0 entry, 1 row table).
    misc: vec4<f32>,
    // rgb: the (faded) background index in linear light, shown outside the picture;
    // w: the smooth picture's level of detail (in its texture's levels).
    fade: vec4<f32>,
    // Jelly. Classic entry: z = ⌊s·k⌋. Smooth: x, y = the jelly's top and
    // bottom rows on screen (y1 − s·k, y2 − s·k); w = xsc.
    jelly: vec4<f32>,
    // xy: the output's width and height in pixels; zw: the replacement-art fade
    // (k, t), applied to the display value as the palette's fade is:
    // display = mix(k, picture, t); (0, 1) for everything else.
    size: vec4<f32>,
    // The linear colour of JPLOGO's strip border (palette entry 65, whitened with the picture).
    border: vec4<f32>,
    // U2E's fade-in over JPLOGO's picture (`pass.rs`, `draw_whitened`): x, what replacement art
    // adds to its display value, min(1, v + x) (0: nothing); y, the backdrop's share (1: all).
    whiten: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var<storage, read> pal: array<vec4<u32>, 256>;
@group(0) @binding(2) var<storage, read> rows: array<vec2<i32>, ROWS>;
@group(0) @binding(3) var pic: texture_2d<u32>;
@group(0) @binding(4) var backdrop_tex: texture_2d<f32>;
@group(0) @binding(5) var backdrop_sampler: sampler;
@group(0) @binding(6) var picture_tex: texture_2d<f32>;
@group(0) @binding(7) var picture_sampler: sampler;

// An index's colour in linear light. Classic's fade is already in the DAC
// the pass writes.
fn colour(index: u32) -> vec3<f32> {
    return srgb_decode(vec3<f32>(pal[index].rgb) / 63.0);
}

fn units(p: vec2<f32>) -> vec2<f32> {
    return p * u.view.xy + u.view.zw;
}

// Whether the smooth picture is replacement art (a texture larger than the picture).
fn is_art() -> bool {
    return any(vec2<f32>(textureDimensions(picture_tex, 0)) != PICTURE_SIZE);
}

// ---- Texels ----

// The picture's index at texel t; outside it the background, as the original's screen.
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

// ---- Picture mode (BEGLOGO, ENDLOGO) ----

fn picture_mode(p: vec2<f32>) -> vec3<f32> {
    let r = units(p);
    let s = vec2<f32>(r.x, r.y / ROW_UNITS);
    if (u.misc.y > 0.5) {
        return colour(picture_index(vec2<i32>(floor(s + TIE_BIAS))));
    }
    if (any(s < vec2<f32>(0.0)) || any(s >= PICTURE_SIZE)) {
        return u.fade.rgb;
    }
    // Sharp pixels (sharp-pixels spec §4.1): the view is affine, so an output
    // pixel's footprint in picture pixels is known.
    let fw = vec2<f32>(u.view.x, u.view.y / ROW_UNITS);
    let c = picture_pixels(picture_tex, picture_sampler, s / PICTURE_SIZE, fw, u.fade.w, PICTURE_SIZE).rgb;
    if (all(u.size.zw == vec2<f32>(0.0, 1.0))) {
        return c;
    }
    return srgb_decode(mix(vec3<f32>(u.size.z), srgb_encode(c), u.size.w));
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
    return strip_index(vec2<i32>(((x - le) * STRIP_WIDTH + c / 2) / c, b));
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

// The jelly's width at source row v (spec §4.5).
fn jelly_width(v: f32) -> f32 {
    return 184.0 + 256.0 * sin(2.0 * PI * v * 32.0 / 25.0 / 1024.0) * u.jelly.w / 64.0;
}

// The strip position (column, row) the jelly shows at output position p
// (sharp-pixels spec §4.2). Defined for every p, so its screen derivative is
// too; the caller tests the silhouette. The two floors only keep it finite
// on the rows outside the jelly and in an extreme squash: inside the
// silhouette y2 > y1 and a + 1 > 0 by far.
fn jelly_coord(p: vec2<f32>) -> vec2<f32> {
    let r = units(p);
    let v = (r.y / ROW_UNITS - u.jelly.x) * 400.0 / max(u.jelly.y - u.jelly.x, 1e-3);
    let a = jelly_width(v);
    return vec2<f32>((r.x - CENTRE_X) * STRIP_BYTES / max(a + 1.0, 1e-3) + 0.5 * STRIP_BYTES, v);
}

// One smooth jelly sample at output position p (spec §4.5):
// rgb, and a = 1 where it falls inside the silhouette (0: the stage). `fw`
// is the sample's footprint in strip pixels and `lod` its level of detail.
fn jelly_sample(p: vec2<f32>, fw: vec2<f32>, lod: f32) -> vec4<f32> {
    let r = units(p);
    let row = r.y / ROW_UNITS;
    let y1 = u.jelly.x;
    let y2 = u.jelly.y;
    if (row < y1 || row >= y2) {
        return vec4<f32>(0.0);
    }
    let at = jelly_coord(p);
    let col = at.x;
    let v = at.y;
    let half = (jelly_width(v) + 1.0) / 2.0;
    if (abs(r.x - CENTRE_X) >= half) {
        return vec4<f32>(0.0);
    }
    if (col >= STRIP_BYTES - 1.0) {
        return vec4<f32>(u.border.rgb, 1.0);
    }
    // The strip's own pixels, sharp, or the art filtered. The position (not the
    // footprint) stays half a footprint inside the strip's left edge, so the
    // sample's box never reaches whole-picture column 69, left of the strip; for
    // art, also half a texel of the coarsest level read, so the filter's
    // interpolating taps never reach it either (its negative outer tap is
    // de-ringed away).
    let texel = exp2(ceil(lod)) / picture_art_scale(picture_tex, PICTURE_SIZE).x;
    let inside = max(0.5 * min(fw.x, 1.0), select(0.0, 0.5 * texel, is_art()));
    let c = picture_pixels(
        picture_tex,
        picture_sampler,
        vec2<f32>(STRIP_LEFT + max(col, inside), v) / PICTURE_SIZE,
        fw,
        lod,
        PICTURE_SIZE,
    );
    if (u.whiten.x > 0.0) {
        return vec4<f32>(srgb_decode(min(srgb_encode(c.rgb) + u.whiten.x, vec3<f32>(1.0))), 1.0);
    }
    return vec4<f32>(c.rgb, 1.0);
}

// The ambient backdrop at output position p (`backdrop.rs`): the stage
// (`picture_stage`) of the jelly's current box, rows y1..y2 about yc and
// half-width (a(v) + 1)/2 about 160.5, where v is the strip row the pixel's
// row maps to vertically. During the entry it is scaled by the square root
// of the share of the falling (rest-height) picture already on screen: 0 at
// tick 0, up quickly, 1 from the landing.
fn backdrop(p: vec2<f32>) -> vec3<f32> {
    let r = units(p);
    let row = r.y / ROW_UNITS;
    let top = u.view.w / ROW_UNITS;
    let bottom = (u.view.w + u.size.y * u.view.y) / ROW_UNITS;
    let left = u.view.z;
    let right = u.view.z + u.size.x * u.view.x;
    let yc = 0.5 * (u.jelly.x + u.jelly.y);
    let hh = 0.5 * (u.jelly.y - u.jelly.x);
    let zy = max(1.0, max(yc - top, bottom - yc) / hh);
    let v = STRIP_HEIGHT * 0.5 + (row - yc) / hh * (STRIP_HEIGHT * 0.5) / zy;
    let hw = (jelly_width(clamp(v, 0.0, STRIP_HEIGHT)) + 1.0) * 0.5;
    let s = picture_stage(
        backdrop_tex,
        backdrop_sampler,
        vec2<f32>(r.x, row),
        vec2<f32>(CENTRE_X, yc),
        vec2<f32>(hw, hh),
        vec2<f32>(left, top),
        vec2<f32>(right, bottom),
        vec2<f32>(STRIP_BYTES, STRIP_HEIGHT),
    );
    let off = u.jelly.z;
    let shown = sqrt(clamp(((STRIP_HEIGHT - off) - max(-off, top)) / STRIP_HEIGHT, 0.0, 1.0));
    return srgb_decode(s * shown * u.whiten.y);
}

// 4× rotated-grid samples a pixel, averaged in linear light, over the
// backdrop.
//
// The jelly's map is curved, so the pixel's footprint is the hardware
// derivative of the strip position, taken here before any branch on the
// fragment (`fs` reaches this through conditions on uniforms only). Each
// sample takes a quarter of it (the grid's offsets are 0.25 apart on each
// axis, so the four quarter boxes tile the pixel); the level of detail rises
// where a squashed jelly minifies the strip.
fn jelly_smooth(p: vec2<f32>) -> vec3<f32> {
    let f = picture_footprint(jelly_coord(p));
    let fw = 0.25 * f;
    var lod = picture_pixels_lod(picture_tex, f, u.fade.w, PICTURE_SIZE);
    if (is_art()) {
        // Art keeps the view's level, which `picture_pixels_lod` leaves alone; where the
        // jelly's own map minifies the strip (a squash), the level rises to the
        // footprint's in the art's texels, as the pixels hand over to their mips.
        let k = picture_art_scale(picture_tex, PICTURE_SIZE);
        lod = max(lod, log2(max(max(f.x * k.x, f.y * k.y), 1e-6)));
    }
    var rgss = array<vec2<f32>, 4>(
        vec2<f32>(-0.125, -0.375),
        vec2<f32>(0.375, -0.125),
        vec2<f32>(0.125, 0.375),
        vec2<f32>(-0.375, 0.125),
    );
    var sum = vec3<f32>(0.0);
    var hits = 0.0;
    for (var i = 0; i < 4; i++) {
        let s = jelly_sample(p + rgss[i], fw, lod);
        sum += s.rgb;
        hits += s.a;
    }
    if (hits < 4.0) {
        sum += (4.0 - hits) * backdrop(p);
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
