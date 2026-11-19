//! The ALKU landscape, shared with U2A. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-alku-design.md` §4.2 and §4.9.
//!
//! [`panorama`]: `HOI.U`'s 640 × 150 painted band and its palette (D24), and
//! U2A's 320 × 200 page cut from it. [`canvas`]: smooth's canvas, the band
//! with a star-field sky above and the painted ice below, which
//! `landscape_smooth` continues toward the viewer (ruling AK-M2). [`gpu`]:
//! both on the GPU, the band decoded at its own size and the canvas composed
//! from it, sampled through [`WGSL`] (built with [`shader`]).
//! [`band_transform`] and [`canvas_lod`]: the view both parts share.

pub mod canvas;
pub mod gpu;
pub mod panorama;
pub mod stars;

pub use canvas::Canvas;
pub use gpu::LandscapeGpu;
pub use panorama::Panorama;

use srr_core::Framing;

/// The sampling module over [`LandscapeGpu`]'s bindings at
/// [`gpu::LANDSCAPE_GROUP`]: classic's `landscape_classic_at` (a view position,
/// nudged off cell ties by `LANDSCAPE_TIE_BIAS`) and `landscape_classic_index`,
/// `landscape_palette`, and smooth's `landscape_view` and `landscape_smooth`.
/// ALKU and U2A both look up through these, so the hand-over between them
/// matches pixel for pixel. It calls `srr_picture`'s `picture_sample`: build a
/// part's shader with [`shader`].
pub const WGSL: &str = include_str!("landscape.wgsl");

/// A part's shader over the landscape: `srr_gpu::srgb`'s and `srr_picture`'s
/// WGSL, then [`WGSL`], then `effect_wgsl`.
pub fn shader(effect_wgsl: &str) -> String {
    srr_gpu::srgb::with_wgsl(&srr_picture::with_wgsl(&format!("{WGSL}\n{effect_wgsl}")))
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
    let (ew, eh) = frame.fit_inside(BAND_W, BAND_H);
    [
        (2.0 / ew) as f32,
        (-2.0 / eh) as f32,
        (-BAND_W / ew) as f32,
        (BAND_H / eh) as f32,
    ]
}

/// The level of detail, in the levels of a texture `scale` times its picture
/// (ruling A8), for a view `xform` (as [`band_transform`]'s) on a target
/// `width` pixels wide whose source texels are one unit wide: log2 of
/// `scale` × source texels per output pixel, at least 0. The view is
/// isotropic, so the horizontal scale decides.
pub fn lod_for(xform: [f32; 4], width: u32, scale: u32) -> f32 {
    let units_per_px = 2.0 / (xform[0].abs() * width.max(1) as f32);
    (scale as f32 * units_per_px).log2().max(0.0)
}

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
            let x = band_transform(&Framing {
                width: w,
                height: h,
            });
            let (cx, cy) = to_ndc(x, 160.0, 90.0);
            assert!(cx.abs() < 1e-6 && cy.abs() < 1e-6, "{w}x{h}");
        }
        let wide = band_transform(&Framing {
            width: 320,
            height: 180,
        });
        assert_eq!(to_ndc(wide, 0.0, 0.0), (-1.0, 1.0));
        assert_eq!(to_ndc(wide, 320.0, 180.0), (1.0, -1.0));
        // 9:16 shows 320 × 568.9 units: 194.4 above and below the band.
        let tall = band_transform(&Framing {
            width: 180,
            height: 320,
        });
        let eh = 320.0f32 * 320.0 / 180.0;
        assert!((to_ndc(tall, 0.0, 90.0 - eh / 2.0).1 - 1.0).abs() < 1e-5);
        assert!(((eh - 180.0) / 2.0 - 194.44).abs() < 0.01);
    }

    #[test]
    fn the_canvas_lod_counts_units_per_pixel() {
        let at = |w, h| {
            canvas_lod(
                band_transform(&Framing {
                    width: w,
                    height: h,
                }),
                w,
            )
        };
        // Magnified: negative, not clamped (the footprint comes from it).
        assert!((at(3840, 2160) - (1.0f32 / 12.0).log2()).abs() < 1e-6);
        assert!((at(640, 360) + 1.0).abs() < 1e-6);
        // A unit a pixel: level 0 of the 1× canvas.
        assert!(at(320, 180).abs() < 1e-6);
        // 320 units across 80 pixels: 4 columns a pixel.
        assert!((at(80, 45) - 2.0).abs() < 1e-6);
        // lod_for at scale 1 is the 1× count, clamped; at 4, two levels more.
        let x = band_transform(&Framing {
            width: 80,
            height: 45,
        });
        assert!((lod_for(x, 80, 1) - 2.0).abs() < 1e-6);
        assert!((lod_for(x, 80, 4) - 4.0).abs() < 1e-6);
        let big = band_transform(&Framing {
            width: 3840,
            height: 2160,
        });
        assert_eq!(lod_for(big, 3840, 1), 0.0);
        // A mirrored view counts the same.
        assert_eq!(canvas_lod([-x[0], x[1], x[2], x[3]], 80), at(80, 45));
    }
}
