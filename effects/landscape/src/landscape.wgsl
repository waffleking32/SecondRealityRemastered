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
// Smooth's stars (`landscape::stars`): the star map over the canvas's sky grid (640 x 550, a
// star's index + 1 at the texel under its centre), the stars, and the landscape clock (x, ticks).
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

// log2 of the canvas's scale over the panorama's 640 columns: 0 (the original pixels) or 1
// (replacement art, 2×).
fn landscape_canvas_bias() -> f32 {
    return log2(f32(textureDimensions(landscape_canvas, 0).x) / f32(LANDSCAPE_WIDTH));
}

// The canvas at canvas position `pos` (1× pixels: the band is rows 400-549) at `lod` (the
// canvas's own levels): `picture_sample`'s de-ringed Catmull-Rom of the two nearest levels, at
// every magnification, for the 1× canvas and the 2× one of replacement art alike. The user
// reversed sharp pixels for the landscape (review round 3, 2026-11-18: "Landscape background is
// too blocky."). The sampler mirrors past the panorama's ends and clamps above the sky and below
// the ground.
fn landscape_canvas_at(pos: vec2<f32>, lod: f32) -> vec3<f32> {
    let size = vec2<f32>(f32(LANDSCAPE_WIDTH), LANDSCAPE_CANVAS_ROWS);
    return picture_sample(landscape_canvas, landscape_canvas_sampler, pos / size, lod).rgb;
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
// colour, twinkling on the landscape clock.
//
// A star is a Gaussian, integrated over the output pixel's box (so its light is the same at
// every sub-pixel position and a pan does not make it shimmer), with a peak of about its
// colour: full width at half maximum `landscape_star_diameter` output pixels, times its size.
// The frame's diameter is 0.8·√(output pixels a reference unit), within 1.5-3.2 px: 2.8 px
// at 3840 x 2160, 2.1 at 2160 x 3840 and 2.0 at 1920 x 1080.
const LANDSCAPE_STAR_D: f32 = 0.8;
const LANDSCAPE_STAR_MIN_D: f32 = 1.5;
const LANDSCAPE_STAR_MAX_D: f32 = 3.2;
// No star narrower than this (px), whatever its size.
const LANDSCAPE_STAR_FLOOR_D: f32 = 1.3;
// The glint (the brightest few): two arms across the star, 0.45 px thin, falling off over 0.6
// diameters, at 15% of the peak.
const LANDSCAPE_GLINT: f32 = 0.15;
const LANDSCAPE_GLINT_THIN: f32 = 0.45;
const LANDSCAPE_GLINT_LENGTH: f32 = 0.6;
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
    return clamp(LANDSCAPE_STAR_D * sqrt(1.0 / px), LANDSCAPE_STAR_MIN_D, LANDSCAPE_STAR_MAX_D);
}

// The stars' light (linear) at canvas position (X, R): X a panorama column position, R a
// canvas row position (0 the top, the band's row 0 at 400), `px` reference units an output
// pixel. It looks up the star map in the texels a star there could reach (at most 7 x 7, 1-3
// per axis at 1080p and up), mirrored past the panorama's ends as the canvas is.
fn landscape_stars_at(X: f32, R: f32, px: f32) -> vec3<f32> {
    let d = landscape_star_diameter(px);
    // 3 deviations of the largest star (size 1.25), or 3 glint lengths.
    let reach = 2.25 * d * px;
    let c0 = i32(floor(X - reach));
    let c1 = min(i32(floor(X + reach)), c0 + 6);
    let r0 = max(i32(floor(R - reach / 1.2)), 0);
    let r1 = min(min(i32(floor(R + reach / 1.2)), LANDSCAPE_STAR_ROWS - 1), r0 + 6);
    let clock = landscape_clock.x;
    var sum = vec3<f32>(0.0);
    for (var row = r0; row <= r1; row++) {
        for (var col = c0; col <= c1; col++) {
            var m = col % LANDSCAPE_MIRROR;
            if (m < 0) {
                m += LANDSCAPE_MIRROR;
            }
            let mirrored = m >= LANDSCAPE_WIDTH;
            if (mirrored) {
                m = LANDSCAPE_MIRROR - 1 - m;
            }
            let id = textureLoad(landscape_star_map, vec2<i32>(m, row), 0).r;
            if (id == 0u) {
                continue;
            }
            let s = landscape_stars[id - 1u];
            var f = fract(s.a.x);
            if (mirrored) {
                f = 1.0 - f;
            }
            let dx = (X - (f32(col) + f)) / px;
            let dy = (R - s.a.y) * 1.2 / px;
            let ds = max(d * s.a.z, LANDSCAPE_STAR_FLOOR_D);
            let sigma = ds / 2.3548;
            var v = 6.2831853 * sigma * sigma * landscape_box(dx, sigma) * landscape_box(dy, sigma);
            if (s.a.w > 0.5) {
                let l = LANDSCAPE_GLINT_LENGTH * ds;
                let n = LANDSCAPE_GLINT / landscape_box(0.0, LANDSCAPE_GLINT_THIN);
                v += n * (landscape_box(dy, LANDSCAPE_GLINT_THIN) * exp(-abs(dx) / l)
                    + landscape_box(dx, LANDSCAPE_GLINT_THIN) * exp(-abs(dy) / l));
            }
            // Fade the light out toward the reach, the same on every side, so the lookup's
            // texel bounds never cut it (on one side only).
            let far = max(abs(dx), abs(dy)) / (2.25 * d);
            v *= clamp((1.0 - far) / 0.3, 0.0, 1.0);
            let twinkle = 1.0 - s.b.w * (0.5 + 0.5 * sin(6.2831853 * fract(s.c.x * clock + s.c.y)));
            sum += s.b.rgb * (v * twinkle);
        }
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
    let edge = f32(LANDSCAPE_ROWS);
    // The level in the canvas's own levels.
    let own = max(lod + landscape_canvas_bias(), 0.0);
    var c: vec3<f32>;
    if (Y <= edge) {
        c = landscape_canvas_at(vec2<f32>(X, Y + LANDSCAPE_EXTEND), own);
    } else {
        let s = Y - edge;
        let rho = 1.0 / (1.0 + s / LANDSCAPE_GROUND_DEPTH);
        let g = LANDSCAPE_GROUND_DEPTH * log(1.0 + s / LANDSCAPE_GROUND_DEPTH);
        let xs = centre + (X - centre) * rho;
        let magnified = -log2(rho);
        let l = max(own - magnified, LANDSCAPE_GROUND_BLUR * magnified);
        c = landscape_canvas_at(vec2<f32>(xs, edge + g + LANDSCAPE_EXTEND), l);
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
