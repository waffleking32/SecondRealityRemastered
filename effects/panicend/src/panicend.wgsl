// PANICEND's full-screen pass (spec §4.2–§4.4). `pass.rs` writes the
// uniform block; its slot order is `U`'s.
//
// Coordinates: `view` is `techno::pass::troll_transform` (smooth) or
// `pass::classic_transform` (classic): an output pixel position to the
// troll's units (x, 0.6·row) of its 320×400 picture. "Rows"
// below are troll rows. Every colour is a 6-bit display value, decoded to
// linear here.
//
// Smooth collapses the screen TECHNO leaves (`techno.wgsl`'s `troll_smooth`
// at rest): the painting, columns 44–276 of every row, on its stage.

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
// The painting in the troll's picture, as `techno.wgsl` has it: its columns
// and rows, and its box in units.
const PAINTED_LO: vec2<f32> = vec2<f32>(44.0, 0.0);
const PAINTED_HI: vec2<f32> = vec2<f32>(277.0, 400.0);
const PAINTED_SIZE: vec2<f32> = vec2<f32>(233.0, 400.0);
const PAINTED_CENTRE: vec2<f32> = vec2<f32>(160.5, 120.0);
const PAINTED_HALF: vec2<f32> = vec2<f32>(116.5, 120.0);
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
    // brightness; z: the smooth troll's base level (log2, unclamped);
    // w: 1 = the troll is replacement art.
    phase: vec4<f32>,
    // rgb: the troll's mean 6-bit colour (the band's glow colour, unfaded);
    // w: the prefix sums' texels per picture pixel (1, or the art's
    // multiple: with replacement art the sums are the art's own texels).
    mean: vec4<f32>,
    // xy: the output's width and height in pixels; zw: its left and right
    // edges in units.
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(2) var<storage, read> dac: array<vec4<i32>, 256>;
@group(0) @binding(4) var sums: texture_2d<f32>;
@group(0) @binding(5) var frame_pic: texture_2d<u32>;
// The troll through `srr-picture`, already faded and flashed by the palette
// it was run with (`pass.rs`); the hand-off frame equals TECHNO's.
@group(0) @binding(6) var troll_tex: texture_2d<f32>;
@group(0) @binding(7) var troll_sampler: sampler;
// TECHNO's stage of the troll (`techno::troll::stage`) and its sampler.
@group(0) @binding(8) var stage_tex: texture_2d<f32>;
@group(0) @binding(9) var stage_sampler: sampler;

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

// Catmull-Rom weights for taps −1, 0, 1, 2 at fraction t. Only the squeeze's
// `boxed` uses it, for minified columns.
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

// TECHNO's painting at source (x, row), for an output pixel's footprint
// `fw` (source pixels) at level `lod`, as `techno.wgsl`'s `troll_smooth`:
// its own pixels, sharp (sharp-pixels spec §4.4). The position stays half a
// footprint inside the painting's columns; its rows clamp (the sampler).
// The caller draws the painting's edge. Replacement art has no palette to
// fade, so the palette's fade goes on the art's own 6-bit display value
// (`faded_palette`'s form; the painting has no index 0, so no flash).
fn troll_at(s: vec2<f32>, fw: vec2<f32>, lod: f32) -> vec3<f32> {
    let size = vec2<f32>(320.0, 400.0);
    let inset = 0.5 * min(fw.x, 1.0);
    let e = vec2<f32>(clamp(s.x, PAINTED_LO.x + inset, PAINTED_HI.x - inset), s.y) / size;
    var c = clamp(picture_pixels(troll_tex, troll_sampler, e, fw, lod, size).rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    if (u.phase.w > 0.5) {
        let f = u.curves.x;
        c = decode6((f * 63.0 + 63.0 * srgb_encode(c) * (64.0 - f)) / 64.0);
    }
    return c;
}

// TECHNO's stage at source (x, row) of the rest frame, under the fade and
// the flash. Its 6-bit display value fades toward white as a painted
// texel's does, so the band whitens across the whole width; and it takes
// the flash as the original's border does (index 0, white for a tick), so
// during the flash the band is the painting on white. The frame is the
// output's, in units: `size.zw` its left and right edges.
fn stage_at(s: vec2<f32>) -> vec3<f32> {
    let lo = vec2<f32>(u.size.z, u.view.w);
    let hi = vec2<f32>(u.size.w, u.size.y * u.view.y + u.view.w);
    let r = vec2<f32>(s.x, s.y * ROW_UNITS);
    let d = picture_stage(
        stage_tex,
        stage_sampler,
        r,
        PAINTED_CENTRE,
        PAINTED_HALF,
        lo,
        hi,
        PAINTED_SIZE,
    );
    let f = u.curves.x;
    return decode6((f * 63.0 + 63.0 * d * (64.0 - f)) / 64.0 + u.curves.y * 63.0);
}

// The running sums (S.rgb, N) of the sums' column `col` (a painted column,
// 0–232, or an art texel column of them) at boundary z (in the sums' rows),
// continuous: linear between boundaries. (Beyond the last boundary the edge
// rows extend; `band` keeps a box inside the painting's rows, give or take
// the half row its least height adds.)
fn prefix(col: i32, z: f32) -> vec4<f32> {
    let last = i32(textureDimensions(sums).y) - 1;
    if (z <= 0.0) {
        return z * textureLoad(sums, vec2<i32>(col, 1), 0);
    }
    if (z >= f32(last)) {
        let s_last = textureLoad(sums, vec2<i32>(col, last), 0);
        let s_before = textureLoad(sums, vec2<i32>(col, last - 1), 0);
        return s_last + (z - f32(last)) * (s_last - s_before);
    }
    let j = floor(z);
    let a = textureLoad(sums, vec2<i32>(col, i32(j)), 0);
    let b = textureLoad(sums, vec2<i32>(col, i32(j) + 1), 0);
    return mix(a, b, z - j);
}

// The box average of the sums' rows [a, b] (b − a ≥ 1) at the sums'
// picture column x (a picture column, or an art texel column: `mean.w` a
// picture column), faded, flashed and decoded.
fn box_column(x: i32, a: f32, b: f32) -> vec3<f32> {
    let k = i32(u.mean.w);
    let col = clamp(x, 44 * k, 277 * k - 1) - 44 * k;
    let avg = (prefix(col, b) - prefix(col, a)) / (b - a);
    let f = u.curves.x;
    let six = (avg.w * f * 63.0 + avg.rgb * (64.0 - f)) / 64.0
        + (1.0 - avg.w) * u.curves.y * 63.0;
    return decode6(six);
}

// The most art columns one output pixel's column box reads.
const ART_BOX_TAPS: i32 = 64;

// The box average of the art's columns [lo, hi] (art texel columns, a span
// of at least one) over the sums' rows [a, b]: each column weighted by its
// overlap with the span. A span wider than ART_BOX_TAPS columns is read at
// ART_BOX_TAPS evenly spaced columns, each standing for its share.
fn art_columns(lo: f32, hi: f32, a: f32, b: f32) -> vec3<f32> {
    let first = i32(floor(lo));
    let count = i32(ceil(hi)) - first;
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    if (count <= ART_BOX_TAPS) {
        for (var i = 0; i < count; i++) {
            let column = first + i;
            let wt = min(hi, f32(column + 1)) - max(lo, f32(column));
            if (wt > 0.0) {
                sum += wt * box_column(column, a, b);
                weight += wt;
            }
        }
    } else {
        let step = (hi - lo) / f32(ART_BOX_TAPS);
        for (var i = 0; i < ART_BOX_TAPS; i++) {
            sum += box_column(i32(floor(lo + (f32(i) + 0.5) * step)), a, b);
        }
        weight = f32(ART_BOX_TAPS);
    }
    return sum / max(weight, 1e-6);
}

// Box averages over source rows [a, b] at source column position x, for an
// output pixel `dx` columns wide. Columns: sharp while a column is at least
// an output pixel wide (and the troll is not replacement art), the sampler's
// rule on the one axis (ruling SP7); four Catmull-Rom columns when columns
// are minified. Replacement art's sums are its own texels (`mean.w` a
// picture pixel): its columns are filtered as the art is, Catmull-Rom while
// an art column is at least an output pixel wide, handing over to the
// box of the art columns under the pixel as they are minified.
fn boxed(x: f32, a: f32, b: f32, dx: f32) -> vec3<f32> {
    let n = u.mean.w;
    let xs = x * n;
    let ys_a = a * n;
    let ys_b = b * n;
    let ds = dx * n;
    let k = max(clamp(log2(ds), 0.0, 1.0), u.phase.w);
    var c = vec3<f32>(0.0);
    if (k < 1.0) {
        let e = picture_edge(xs, ds);
        c = mix(box_column(i32(e.x), ys_a, ys_b), box_column(i32(e.x) + 1, ys_a, ys_b), e.y);
    }
    if (k > 0.0) {
        let q = xs - 0.5;
        let base = floor(q);
        let wx = catmull_rom(q - base);
        let bx = i32(base);
        var soft = vec3<f32>(0.0);
        var taps: array<vec3<f32>, 4>;
        for (var i = 0; i < 4; i++) {
            taps[i] = box_column(bx + i - 1, ys_a, ys_b);
            soft += wx[i] * taps[i];
        }
        if (u.phase.w > 0.5) {
            // De-ringed as the art's own filter (`picture_catmull9`): within
            // the two columns it interpolates between.
            soft = clamp(soft, min(taps[1], taps[2]), max(taps[1], taps[2]));
        }
        let m = clamp(log2(ds), 0.0, 1.0);
        if (u.phase.w > 0.5 && m > 0.0) {
            soft = mix(soft, art_columns(xs - 0.5 * ds, xs + 0.5 * ds, ys_a, ys_b), m);
        }
        c = mix(c, soft, k);
    }
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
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
// c ± H, from unit x xl to xr, over the flash, with its glow. The rest
// frame is the painting on its stage: the painting's edges are edges in the
// band too, its columns where they were and its rows squeezed with the
// rest.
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
        let s = MIDDLE + (clamp(y, c - h, c + h) - c) * scale;
        inside = stage_at(vec2<f32>(r.x, s));
        // The source rows under the pixel's part of the band, and the
        // painting's share of them and of the pixel's columns.
        let s_top = MIDDLE + (top - c) * scale;
        let s_bottom = MIDDLE + (bottom - c) * scale;
        var a = max(s_top, PAINTED_LO.y);
        var b = min(s_bottom, PAINTED_HI.y);
        let painted = picture_cover(r.x, dx, PAINTED_LO.x, PAINTED_HI.x)
            * clamp((b - a) / max(s_bottom - s_top, 1e-6), 0.0, 1.0);
        if (painted > 0.0) {
            var cr = vec3<f32>(0.0);
            var bx = vec3<f32>(0.0);
            if (m < 1.0) {
                // Level: the base plus the squeeze's source rows per pixel.
                let lod = max(u.phase.z + log2(max(scale, 1.0)), 0.0);
                cr = troll_at(vec2<f32>(r.x, s), vec2<f32>(dx, dy * scale), lod);
            }
            if (m > 0.0) {
                let mid = 0.5 * (a + b);
                // At least one row of the sums' picture: a picture row, or
                // an art texel row.
                let half_rows = max(0.5 * (b - a), 0.5 / u.mean.w);
                a = mid - half_rows;
                b = mid + half_rows;
                bx = boxed(r.x, a, b, dx);
            }
            inside = mix(inside, mix(cr, bx, m), painted);
        }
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
