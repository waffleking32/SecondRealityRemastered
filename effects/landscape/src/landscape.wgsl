// The landscape's sampling module (spec §4.2, §4.9), shared by ALKU and U2A:
// `landscape::WGSL`. `landscape::shader` prepends it to a part's shader, after
// `srr_gpu::srgb`'s transfer functions and `srr_picture::WGSL`; bind
// `LandscapeGpu::bind_group()` at group 1.
//
// Coordinates: X is a panorama column position and Y a band row position, so column c
// spans [c, c + 1) with its centre at c + 0.5, and band row r spans [r, r + 1). The band
// is rows 0-149; the canvas holds it at rows EXTEND..EXTEND + 150 (in 1× rows: the
// texture is the 1× canvas, or the 2× one with replacement art, sampled in normalised
// coordinates). Needs `srr_picture::WGSL` prepended (`picture_pixels`): build a part's
// shader with `landscape::shader`.

@group(1) @binding(0) var landscape_panorama: texture_2d<u32>;
@group(1) @binding(1) var<uniform> landscape_pal: array<vec4<u32>, 64>;
@group(1) @binding(2) var landscape_canvas: texture_2d<f32>;
@group(1) @binding(3) var landscape_canvas_sampler: sampler;
@group(1) @binding(4) var landscape_linear_clamp: sampler;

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

// The canvas at canvas position `pos` (1× pixels: the band is rows 400-549) for an output
// pixel's footprint `fw` (1× pixels per axis) at `lod` (the canvas's own levels). The 1×
// canvas is its pixels, sharp (`picture_pixels`), handing over to `picture_sample`'s
// de-ringed Catmull-Rom of the two nearest levels as `lod` goes from 0 to 1; the 2× canvas
// of replacement art is `picture_sample` alone. The sampler mirrors past the panorama's
// ends and clamps above the sky and below the ground.
fn landscape_canvas_at(pos: vec2<f32>, fw: vec2<f32>, lod: f32) -> vec3<f32> {
    let size = vec2<f32>(f32(LANDSCAPE_WIDTH), LANDSCAPE_CANVAS_ROWS);
    return picture_pixels(landscape_canvas, landscape_canvas_sampler, pos / size, fw, lod, size).rgb;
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

// Smooth: the canvas at panorama position (X, Y), band row Y (negative above the band,
// 150 and more below). `lod` is `landscape::canvas_lod`'s: log2 of the reference units
// (1× canvas columns) an output pixel covers, not clamped. The view is isotropic, so the
// output pixel's footprint is exp2(lod) columns by exp2(lod)/1.2 rows. The sky, the stars
// and the band are the canvas's pixels, sharp while magnified; the ground goes through
// the same call at its own, rising level, so it runs on from the band and hands over to
// its blur (ruling AK-M2). Linear RGB, 0-1. `centre` is the panorama column at the view's
// centre (u = 160, so 160 + the pan): below the band the ground is magnified about it.
fn landscape_smooth(X: f32, Y: f32, lod: f32, centre: f32) -> vec3<f32> {
    let edge = f32(LANDSCAPE_ROWS);
    // 1× columns per output pixel, and rows (a row is 1.2 units).
    let px = exp2(lod);
    let fw = vec2<f32>(px, px / 1.2);
    // The level in the canvas's own levels.
    let own = max(lod + landscape_canvas_bias(), 0.0);
    var c: vec3<f32>;
    if (Y <= edge) {
        c = landscape_canvas_at(vec2<f32>(X, Y + LANDSCAPE_EXTEND), fw, own);
    } else {
        let s = Y - edge;
        let rho = 1.0 / (1.0 + s / LANDSCAPE_GROUND_DEPTH);
        let g = LANDSCAPE_GROUND_DEPTH * log(1.0 + s / LANDSCAPE_GROUND_DEPTH);
        let xs = centre + (X - centre) * rho;
        let magnified = -log2(rho);
        let l = max(own - magnified, LANDSCAPE_GROUND_BLUR * magnified);
        // The ground's own footprint (ruling SP14). Its columns fan out from `centre`, so xs
        // moves with Y too: d(xs)/dY = -(X - centre)·rho²/D, and per output pixel
        // (px across, px/1.2 rows down) the x gradient is px·rho·(1, -shear). Its length is
        // the footprint across a fanned column edge; fw·rho alone would leave those edges a
        // fraction of a pixel wide, stair-stepped. g depends on Y only (dg/ds = rho). The
        // footprint is not folded into `l`: that would step the level along the band's edge.
        let shear = (X - centre) * rho / (1.2 * LANDSCAPE_GROUND_DEPTH);
        let fwg = vec2<f32>(fw.x * rho * length(vec2<f32>(1.0, shear)), fw.y * rho);
        c = landscape_canvas_at(vec2<f32>(xs, edge + g + LANDSCAPE_EXTEND), fwg, l);
    }
    // Sharp or de-ringed per level, so already within the texels' range; kept as a guard.
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

// Smooth at view position (u, v) panned by `o` columns: the canvas at panorama position
// (u + o, v/1.2), the ground magnified about the view's centre u = 160 (column 160 + o).
// `lod` is `landscape::canvas_lod`'s.
fn landscape_view(u: f32, v: f32, o: f32, lod: f32) -> vec3<f32> {
    return landscape_smooth(u + o, v / 1.2, lod, 160.0 + o);
}
