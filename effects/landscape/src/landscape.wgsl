// The landscape's sampling module (spec §4.2, §4.9), shared by ALKU and U2A:
// `landscape::WGSL`. `landscape::shader` prepends it to a part's shader, after
// `srr_gpu::srgb`'s transfer functions and `srr_picture::WGSL`; bind
// `LandscapeGpu::bind_group()` at group 1.
//
// Coordinates: X is a panorama column position and Y a band row position, so column c
// spans [c, c + 1) with its centre at c + 0.5, and band row r spans [r, r + 1). The band
// is rows 0-149; the canvas holds it at rows EXTEND..EXTEND + 150 (in 1× rows: the
// texture is the 1× canvas, or the 2× one with replacement art, sampled in normalised
// coordinates). Needs `srr_picture::WGSL` prepended (`picture_sample`): build a part's
// shader with `landscape::shader`.

@group(1) @binding(0) var landscape_panorama: texture_2d<u32>;
@group(1) @binding(1) var<uniform> landscape_pal: array<vec4<u32>, 64>;
@group(1) @binding(2) var landscape_canvas: texture_2d<f32>;
@group(1) @binding(3) var landscape_canvas_sampler: sampler;
@group(1) @binding(4) var landscape_linear_clamp: sampler;
// Smooth's stars (`landscape::stars`): the near map over the canvas's sky grid (640 x 550, each
// texel's first near entry << LANDSCAPE_NEAR_COUNT_BITS | their count), the stars, the landscape
// clock (x, ticks), and the near entries (a star's index, with a flag for a mirrored image).
@group(1) @binding(5) var landscape_star_map: texture_2d<u32>;
struct LandscapeStar {
    // Centre (1x canvas column and row positions), size, 1 with a glint.
    a: vec4<f32>,
    // The peak's colour (linear), the twinkle's depth.
    b: vec4<f32>,
    // The twinkle's rate (cycles a tick), its phase (cycles), -, -.
    c: vec4<f32>,
};
@group(1) @binding(6) var<storage, read> landscape_stars: array<LandscapeStar>;
@group(1) @binding(7) var<uniform> landscape_clock: vec4<f32>;
@group(1) @binding(8) var<storage, read> landscape_star_near: array<u32>;
// `stars::NEAR_COUNT_BITS`, `NEAR_LEFT` (the image at -x), `NEAR_RIGHT` (at 1280 - x).
const LANDSCAPE_NEAR_COUNT_BITS: u32 = 6u;
const LANDSCAPE_NEAR_LEFT: u32 = 0x80000000u;
const LANDSCAPE_NEAR_RIGHT: u32 = 0x40000000u;
const LANDSCAPE_NEAR_INDEX: u32 = 0x3fffffffu;

const LANDSCAPE_WIDTH: i32 = 640;
const LANDSCAPE_ROWS: i32 = 150;
const LANDSCAPE_EXTEND: f32 = 400.0;
// The canvas's rows at 1×: sky, band, ground (`canvas::HEIGHT`).
const LANDSCAPE_CANVAS_ROWS: f32 = 950.0;
// The index classic shows off the band: entry 0, which is black.
const LANDSCAPE_BLACK: u32 = 0u;

// Classic: the panorama's index at column `col` (clamped to 0-639, so the edge column
// repeats past the ends) and band row `row`; LANDSCAPE_BLACK off the band.
fn landscape_classic_index(col: i32, row: i32) -> u32 {
    if (row < 0 || row >= LANDSCAPE_ROWS) {
        return LANDSCAPE_BLACK;
    }
    let c = clamp(col, 0, LANDSCAPE_WIDTH - 1);
    return textureLoad(landscape_panorama, vec2<i32>(c, row), 0).r;
}

// Some output pixel centres land exactly on a cell boundary (180×320 is 16/9 units a
// pixel), where f32 rounding would pick the cell differently per GPU. Classic nudges
// its cell lookups off such ties; on the original grid every centre is at least ¼ of a
// cell from an edge, so the nudge never moves one there. ALKU and U2A share it so the
// hand-over between them breaks ties the same way.
const LANDSCAPE_TIE_BIAS: f32 = 1.0 / 256.0;

// Classic's band row at view position v (reference units, 1.2 a row).
fn landscape_classic_row(v: f32) -> i32 {
    return i32(floor(v / 1.2 + LANDSCAPE_TIE_BIAS));
}

// Classic at view position (u, v) panned by `o` whole columns: the panorama's index at
// column ⌊u⌋ + o (clamped) and row ⌊v/1.2⌋, both nudged by LANDSCAPE_TIE_BIAS;
// LANDSCAPE_BLACK off the band.
fn landscape_classic_at(u: f32, v: f32, o: i32) -> u32 {
    let x = i32(floor(u + LANDSCAPE_TIE_BIAS));
    return landscape_classic_index(x + o, landscape_classic_row(v));
}

// The palette entry `v` (0-63), 6-bit per channel.
fn landscape_palette(v: u32) -> vec3<u32> {
    return landscape_pal[min(v, 63u)].rgb;
}

// log2 of `canvas`'s scale over the panorama's 640 columns: 0 (the original pixels) or 1
// (replacement art, 2×). The bound canvas, or a part's own (PAM binds its graded canvas without
// art too, for under the explosion).
fn landscape_canvas_bias_of(canvas: texture_2d<f32>) -> f32 {
    return log2(f32(textureDimensions(canvas, 0).x) / f32(LANDSCAPE_WIDTH));
}

// The canvas at canvas position `pos` (1× pixels: the band is rows 400-549) at `lod` (the
// canvas's own levels): `picture_sample`'s de-ringed Catmull-Rom of the two nearest levels, at
// every magnification, for the 1× canvas and the 2× one of replacement art alike. The user
// reversed sharp pixels for the landscape (review round 3, 2026-11-18: "Landscape background is
// too blocky."). The sampler mirrors past the panorama's ends and clamps above the sky and below
// the ground.
fn landscape_canvas_at(canvas: texture_2d<f32>, pos: vec2<f32>, lod: f32) -> vec3<f32> {
    let size = vec2<f32>(f32(LANDSCAPE_WIDTH), LANDSCAPE_CANVAS_ROWS);
    return picture_sample(canvas, landscape_canvas_sampler, pos / size, lod).rgb;
}

// The ground below the band (ruling AK-M2). The canvas holds the painted ice rows below
// the band, mirror-repeating, at the band's last row's brightness. Below the band's
// edge the ground comes toward the viewer: s band rows below the edge, the texture is
// magnified by 1/rho, rho = 1/(1 + s/D), the same across and down, about the view's
// centre column. Down, that is canvas ground row g = D·ln(1 + s/D) (dg/ds = rho).
// rho is 1 at the edge, so the band runs on into the ground with no line.
const LANDSCAPE_GROUND_DEPTH: f32 = 60.0;
// As the ground is magnified it is drawn from coarser mips, log2(1/rho) levels at most
// (when the view's own footprint asks for less), so near ground softens, not blocks. The
// floor counts the canvas's own levels.
const LANDSCAPE_GROUND_BLUR: f32 = 1.0;

// Smooth's stars (review round 3, `landscape::stars`): the picture's stars are out of the
// canvas and drawn here, each a small round point at its source position, in its source
// colour lifted toward white (`GpuStar::new`), twinkling on the landscape clock.
//
// A star is a core Gaussian and a faint, tight halo (a second Gaussian, `LANDSCAPE_HALO` of the
// core's peak, `LANDSCAPE_HALO_WIDTH` times as wide as the core's unclamped size), each
// integrated over the output pixel's box (so its light is the same at every sub-pixel position
// and a pan does not make it shimmer). The core's full width at half maximum is
// `landscape_star_diameter` output pixels times the star's size (`Star::size`, 0.85-1.45):
// `LANDSCAPE_STAR_D` of a source pixel (a reference unit), within 1.8-6 px: 4.6 px at
// 3840 x 2160, 2.6 at 2160 x 3840 and 2.3 at 1920 x 1080. The first batch drew them 2.8 px
// across in their source colour, and at viewing distance the sky was nearly empty (a 12 x 14 px
// block star kept about 5% of its light; review round 3, "After review: a rich star field").
const LANDSCAPE_STAR_D: f32 = 0.38;
const LANDSCAPE_STAR_MIN_D: f32 = 1.8;
const LANDSCAPE_STAR_MAX_D: f32 = 6.0;
// No star narrower than this (px), whatever its size.
const LANDSCAPE_STAR_FLOOR_D: f32 = 1.6;
// The halo: its peak over the core's, and its width over the core's.
const LANDSCAPE_HALO: f32 = 0.10;
const LANDSCAPE_HALO_WIDTH: f32 = 2.2;
// How far a star's light reaches, in core diameters of a size-1 star (past 3 halo deviations of
// the largest star, size 1.45), and at most this many reference units (`stars::NEAR_ACROSS`).
const LANDSCAPE_STAR_REACH: f32 = 4.2;
const LANDSCAPE_STAR_MAX_REACH: f32 = 3.0;
// The glint (the brightest few): two arms across the star, 0.45 px thin, falling off over 0.8
// diameters, at 25% of the peak, ending with the halo.
const LANDSCAPE_GLINT: f32 = 0.25;
const LANDSCAPE_GLINT_THIN: f32 = 0.45;
const LANDSCAPE_GLINT_LENGTH: f32 = 0.8;
// The sky grid's rows and the canvas's mirror period (columns).
const LANDSCAPE_STAR_ROWS: i32 = 550;
const LANDSCAPE_MIRROR: i32 = 1280;

// erf (Abramowitz and Stegun 7.1.26, |error| < 1.5e-7).
fn landscape_erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.3275911 * abs(x));
    let poly = t * (0.254829592 + t * (-0.284496736 + t * (1.421413741 + t * (-1.453152027 + t * 1.061405429))));
    return sign(x) * (1.0 - poly * exp(-x * x));
}

// The share of a unit Gaussian of deviation `sigma` (px) in the unit pixel box centred `d` px
// from its centre, on one axis.
fn landscape_box(d: f32, sigma: f32) -> f32 {
    let k = 0.70710678 / sigma;
    return 0.5 * (landscape_erf((d + 0.5) * k) - landscape_erf((d - 0.5) * k));
}

// The frame's star diameter in output pixels for `px` reference units an output pixel.
fn landscape_star_diameter(px: f32) -> f32 {
    return clamp(LANDSCAPE_STAR_D / px, LANDSCAPE_STAR_MIN_D, LANDSCAPE_STAR_MAX_D);
}

// One star's light (linear) `dx`, `dy` output pixels from its centre, `px` reference units an
// output pixel, for the frame's star diameter `d` and reach `reach_px` (output pixels), at the
// landscape clock's twinkle.
fn landscape_star_light(
    s: LandscapeStar,
    dx: f32,
    dy: f32,
    px: f32,
    d: f32,
    reach_px: f32,
) -> vec3<f32> {
    let r2 = dx * dx + dy * dy;
    if (r2 >= reach_px * reach_px) {
        return vec3<f32>(0.0);
    }
    let ds = max(d * s.a.z, LANDSCAPE_STAR_FLOOR_D);
    let sigma = ds / 2.3548;
    // The halo's width follows the core's unclamped size (a share of a source pixel), so at
    // small windows, where the core is held at its floor, it stays inside the star's texel.
    let halo = LANDSCAPE_HALO_WIDTH * LANDSCAPE_STAR_D * s.a.z / (2.3548 * px);
    // The halo and the glint end smoothly at 3 halo deviations.
    let end = max(1.0 - r2 / (9.0 * halo * halo), 0.0);
    let window = end * end;
    var v = 6.2831853 * (sigma * sigma * landscape_box(dx, sigma) * landscape_box(dy, sigma)
        + LANDSCAPE_HALO * halo * halo * landscape_box(dx, halo) * landscape_box(dy, halo) * window);
    if (s.a.w > 0.5) {
        let l = LANDSCAPE_GLINT_LENGTH * ds;
        let n = LANDSCAPE_GLINT / landscape_box(0.0, LANDSCAPE_GLINT_THIN);
        v += window * n * (landscape_box(dy, LANDSCAPE_GLINT_THIN) * exp(-abs(dx) / l)
            + landscape_box(dx, LANDSCAPE_GLINT_THIN) * exp(-abs(dy) / l));
    }
    // A guard: fade the light out toward the reach, round, so it never ends in a step (it
    // bites only at small windows, where the reach is capped).
    v *= clamp((1.0 - sqrt(r2) / reach_px) / 0.3, 0.0, 1.0);
    // About 1, by the depth: as bright on average as without the twinkle.
    let twinkle = 1.0 - 0.5 * s.b.w * sin(6.2831853 * fract(s.c.x * landscape_clock.x + s.c.y));
    return s.b.rgb * (v * twinkle);
}

// The stars' light (linear) at canvas position (X, R): X a panorama column position, R a
// canvas row position (0 the top, the band's row 0 at 400), `px` reference units an output
// pixel. X is folded into the panorama as the canvas mirrors past its ends; one near-map
// lookup gives the star images that can reach the texel there (`stars::near`), and only those
// within the frame's reach are drawn.
fn landscape_stars_at(X: f32, R: f32, px: f32) -> vec3<f32> {
    let d = landscape_star_diameter(px);
    let reach = min(LANDSCAPE_STAR_REACH * d * px, LANDSCAPE_STAR_MAX_REACH);
    let reach_px = reach / px;
    let period = f32(LANDSCAPE_MIRROR);
    var x = X - period * floor(X / period);
    if (x >= f32(LANDSCAPE_WIDTH)) {
        x = period - x;
    }
    let texel = vec2<i32>(
        clamp(i32(floor(x)), 0, LANDSCAPE_WIDTH - 1),
        clamp(i32(floor(R)), 0, LANDSCAPE_STAR_ROWS - 1),
    );
    let cell = textureLoad(landscape_star_map, texel, 0).r;
    let first = cell >> LANDSCAPE_NEAR_COUNT_BITS;
    let count = cell & ((1u << LANDSCAPE_NEAR_COUNT_BITS) - 1u);
    var sum = vec3<f32>(0.0);
    for (var k = 0u; k < count; k++) {
        let e = landscape_star_near[first + k];
        let s = landscape_stars[e & LANDSCAPE_NEAR_INDEX];
        var sx = s.a.x;
        if ((e & LANDSCAPE_NEAR_LEFT) != 0u) {
            sx = -sx;
        } else if ((e & LANDSCAPE_NEAR_RIGHT) != 0u) {
            sx = period - sx;
        }
        sum += landscape_star_light(s, (x - sx) / px, (R - s.a.y) * 1.2 / px, px, d, reach_px);
    }
    return sum;
}

// Smooth: the canvas at panorama position (X, Y), band row Y (negative above the band,
// 150 and more below). `lod` is `landscape::canvas_lod`'s: log2 of the reference units
// (1× canvas columns) an output pixel covers, not clamped. The sky and the band are the
// filtered canvas at the view's level (clamped at 0), with the stars on it
// (`landscape_stars_at`); the ground goes through the same
// call at its own, rising level, so it runs on from the band and hands over to its blur
// (ruling AK-M2). Linear RGB, 0-1. `centre` is the panorama column at the view's centre
// (u = 160, so 160 + the pan): below the band the ground is magnified about it.
fn landscape_smooth(X: f32, Y: f32, lod: f32, centre: f32) -> vec3<f32> {
    var c = landscape_smooth_canvas(X, Y, lod, centre);
    if (Y <= f32(LANDSCAPE_ROWS)) {
        c += landscape_stars_at(X, Y + LANDSCAPE_EXTEND, exp2(lod));
    }
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

// `landscape_smooth` without the stars: the filtered canvas (and the ground) alone.
fn landscape_smooth_canvas(X: f32, Y: f32, lod: f32, centre: f32) -> vec3<f32> {
    return landscape_smooth_canvas_of(landscape_canvas, X, Y, lod, centre);
}

// `landscape_smooth_canvas` on a given canvas (the bound one, or a part's own of the same
// layout, 1x or 2x, sampled with the bound canvas sampler).
fn landscape_smooth_canvas_of(
    canvas: texture_2d<f32>,
    X: f32,
    Y: f32,
    lod: f32,
    centre: f32,
) -> vec3<f32> {
    let edge = f32(LANDSCAPE_ROWS);
    // The level in the canvas's own levels.
    let own = max(lod + landscape_canvas_bias_of(canvas), 0.0);
    var c: vec3<f32>;
    if (Y <= edge) {
        c = landscape_canvas_at(canvas, vec2<f32>(X, Y + LANDSCAPE_EXTEND), own);
    } else {
        let s = Y - edge;
        let rho = 1.0 / (1.0 + s / LANDSCAPE_GROUND_DEPTH);
        let g = LANDSCAPE_GROUND_DEPTH * log(1.0 + s / LANDSCAPE_GROUND_DEPTH);
        let xs = centre + (X - centre) * rho;
        let magnified = -log2(rho);
        let l = max(own - magnified, LANDSCAPE_GROUND_BLUR * magnified);
        c = landscape_canvas_at(canvas, vec2<f32>(xs, edge + g + LANDSCAPE_EXTEND), l);
    }
    // De-ringed per level, so already within the texels' range; kept as a guard.
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Smooth at view position (u, v) panned by `o` columns: the canvas at panorama position
// (u + o, v/1.2), the ground magnified about the view's centre u = 160 (column 160 + o).
// `lod` is `landscape::canvas_lod`'s.
fn landscape_view(u: f32, v: f32, o: f32, lod: f32) -> vec3<f32> {
    return landscape_smooth(u + o, v / 1.2, lod, 160.0 + o);
}

// The stars alone at view position (u, v) panned by `o` columns: what `landscape_view` adds
// to the canvas there (0 below the band). For a part that draws over the sky with a coverage
// (PAM's explosion), to take them out where it covers them.
fn landscape_view_stars(u: f32, v: f32, o: f32, lod: f32) -> vec3<f32> {
    if (v / 1.2 > f32(LANDSCAPE_ROWS)) {
        return vec3<f32>(0.0);
    }
    return landscape_stars_at(u + o, v / 1.2 + LANDSCAPE_EXTEND, exp2(lod));
}
