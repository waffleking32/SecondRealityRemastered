//! The ALKU landscape, shared with U2A and PAM's hold. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-alku-design.md` §4.2 and §4.9.
//!
//! [`panorama`]: `HOI.U`'s 640 × 150 painted band and its palette, and U2A's
//! 320 × 200 page cut from it. [`canvas`]: smooth's canvas, the band with a
//! star-field sky above and the painted ice below, which `landscape_smooth`
//! continues toward the viewer. [`stars`]: smooth's stars, found in the
//! picture and drawn as points. [`gpu`]: all of it on the GPU, sampled through
//! [`WGSL`] (built with [`shader`]). [`band_transform`] and [`canvas_lod`]: the
//! view the parts share.

pub mod canvas;
pub mod gpu;
pub mod panorama;
pub mod stars;

pub use canvas::Canvas;
pub use gpu::LandscapeGpu;
pub use panorama::Panorama;

use srr_core::Framing;

/// The sampling module over [`LandscapeGpu`]'s bindings at
/// [`gpu::LANDSCAPE_GROUP`]. What the parts call:
///
/// - classic: `landscape_classic_at` (a view position, nudged off cell ties
///   by `LANDSCAPE_TIE_BIAS`), `landscape_classic_row`,
///   `landscape_classic_index` and `landscape_palette`;
/// - smooth: `landscape_view`, `landscape_view_stars`, `landscape_smooth`,
///   `landscape_smooth_canvas` and `landscape_smooth_canvas_of`;
/// - both: `landscape_reference_at` (an output pixel's reference position)
///   and the `landscape_linear_clamp` sampler.
///
/// ALKU and U2A both look up through these, so the hand-over between them
/// matches pixel for pixel. It needs [`constants`] and `srr_picture`'s
/// `picture_sample`: build a part's shader with [`shader`].
pub const WGSL: &str = include_str!("landscape.wgsl");

/// The Rust constants [`WGSL`] reads, as WGSL `const`s, so the two cannot drift
/// apart.
pub fn constants() -> String {
    use stars::{NEAR_ACROSS, NEAR_COUNT_BITS, NEAR_LEFT, NEAR_RIGHT};
    let index = !(NEAR_LEFT | NEAR_RIGHT);
    format!(
        "const LANDSCAPE_WIDTH: i32 = {width};
const LANDSCAPE_ROWS: i32 = {rows};
const LANDSCAPE_EXTEND: f32 = {extend}.0;
const LANDSCAPE_CANVAS_ROWS: f32 = {canvas_rows}.0;
const LANDSCAPE_STAR_ROWS: i32 = {star_rows};
const LANDSCAPE_MIRROR: i32 = {mirror};
const LANDSCAPE_STAR_MAX_REACH: f32 = {NEAR_ACROSS:?};
const LANDSCAPE_NEAR_COUNT_BITS: u32 = {NEAR_COUNT_BITS}u;
const LANDSCAPE_NEAR_LEFT: u32 = {NEAR_LEFT:#010x}u;
const LANDSCAPE_NEAR_RIGHT: u32 = {NEAR_RIGHT:#010x}u;
const LANDSCAPE_NEAR_INDEX: u32 = {index:#010x}u;
",
        width = panorama::WIDTH,
        rows = panorama::BAND_ROWS,
        extend = canvas::EXTEND,
        canvas_rows = canvas::HEIGHT,
        star_rows = stars::ROWS,
        mirror = 2 * panorama::WIDTH,
    )
}

/// A part's shader over the landscape: `srr_gpu::srgb`'s and `srr_picture`'s
/// WGSL, then [`constants`] and [`WGSL`], then `effect_wgsl`.
pub fn shader(effect_wgsl: &str) -> String {
    srr_picture::shader_source(&format!("{}{WGSL}\n{effect_wgsl}", constants()))
}

/// The band in reference units: u ∈ [0, 320), v ∈ [0, 180) (spec §4.1).
pub const BAND_W: f64 = 320.0;
pub const BAND_H: f64 = 180.0;

/// Scale and offset `[sx, sy, ox, oy]` from reference (u, v) to NDC (y up),
/// `ndc = (sx·u + ox, sy·v + oy)`, through `fit_inside(320, 180)` centred on
/// the band's centre (160, 90). A shader takes an output pixel to (u, v)
/// through its inverse. 16:9 shows exactly the band, 4:3 the original's
/// whole screen; taller shapes add rows above and below, wider ones columns.
pub fn band_transform(frame: &Framing) -> [f32; 4] {
    frame.reference_to_ndc(BAND_W, BAND_H)
}

/// Scale and offset `[sx, sy, ox, oy]` that map the original's whole screen, u ∈ [0, 320) and
/// v ∈ [−30, 210) (v = 1.2·(row − 25) on a 200-row page, or 0.6·(line − 50) on 400 lines), onto
/// a whole target: on a 320 × 400 or 320 × 200 target, one target pixel per original pixel. ALKU
/// and U2A draw their classic frames on it; U2A's page holds band row 0 in its row 25.
pub const FULL_GRID: [f32; 4] = [2.0 / 320.0, -2.0 / 240.0, -1.0, 0.75];

/// `landscape_smooth`'s level of detail for a view `xform` (as
/// [`band_transform`]'s) on a target `width` pixels wide: log2 of the
/// reference units an output pixel covers, which is the 1× canvas's columns a
/// pixel (the view is isotropic, so the horizontal scale decides). It is in
/// 1× levels and **not clamped**: negative when the canvas is magnified, and
/// `landscape_smooth` takes the output pixel's footprint from it. The shader
/// adds the canvas's own bias (1 with replacement art) and clamps at 0.
pub fn canvas_lod(xform: [f32; 4], width: u32) -> f32 {
    (2.0 / (xform[0].abs() * width.max(1) as f32)).log2()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_ndc(x: [f32; 4], u: f32, v: f32) -> (f32, f32) {
        (x[0] * u + x[2], x[1] * v + x[3])
    }

    #[test]
    fn the_band_transform_centres_the_band() {
        for (w, h) in [(320, 180), (180, 320), (420, 180), (1600, 1200)] {
            let x = band_transform(&Framing::new(w, h));
            let (cx, cy) = to_ndc(x, 160.0, 90.0);
            assert!(cx.abs() < 1e-6 && cy.abs() < 1e-6, "{w}x{h}");
        }
        let wide = band_transform(&Framing::new(320, 180));
        assert_eq!(to_ndc(wide, 0.0, 0.0), (-1.0, 1.0));
        assert_eq!(to_ndc(wide, 320.0, 180.0), (1.0, -1.0));
        // 9:16 shows 320 × 568.9 units: 194.4 above and below the band.
        let tall = band_transform(&Framing::new(180, 320));
        let eh = 320.0f32 * 320.0 / 180.0;
        assert!((to_ndc(tall, 0.0, 90.0 - eh / 2.0).1 - 1.0).abs() < 1e-5);
    }

    #[test]
    fn the_canvas_lod_counts_units_per_pixel() {
        let at = |w, h| canvas_lod(band_transform(&Framing::new(w, h)), w);
        // Magnified: negative, not clamped (the footprint comes from it).
        assert!((at(3840, 2160) - (1.0f32 / 12.0).log2()).abs() < 1e-6);
        assert!((at(640, 360) + 1.0).abs() < 1e-6);
        // A unit a pixel: level 0 of the 1× canvas.
        assert!(at(320, 180).abs() < 1e-6);
        // 320 units across 80 pixels: 4 columns a pixel.
        assert!((at(80, 45) - 2.0).abs() < 1e-6);
        // A mirrored view counts the same.
        let x = band_transform(&Framing::new(80, 45));
        assert_eq!(canvas_lod([-x[0], x[1], x[2], x[3]], 80), at(80, 45));
    }
}
