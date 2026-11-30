//! The landscape band's bundled replacement art, `hoi`
//! (`docs/superpowers/rulings/2026-11-28-learned-art.md`): a Real-ESRGAN band at the 2x level the
//! canvas reads, its flat sky restored from the source so it meets the canvas's sky
//! above it without a seam, its horizon glow the model's smooth gradient in the source's colours
//! (`docs/superpowers/rulings/2026-11-29-hoi-glow.md`), and the three ridge texels the
//! star remover keeps kept. ALKU, U2A and PAM's hold draw it through `LandscapeGpu::new`.

use landscape::panorama::{BAND_ROWS, WIDTH, to_8bit};
use landscape::{LandscapeGpu, Panorama, canvas};
use srr_gpu::{read_f16, require_adapter, srgb};

#[path = "band/mod.rs"]
mod band;

use band::{RIDGE, agreement, band_art, sky_around, texel8};

/// The art is the band at 2x, RGB.
#[test]
fn the_bundled_band_is_two_times() {
    let a = band_art("hoi");
    assert_eq!(a.scale, 2);
    assert_eq!((a.width, a.height), (1280, 300));
}

/// The art agrees with the picture at the level the canvas reads: boxed to 1x, a channel is off
/// the star-free band by 2.5 levels on average, never by more than 32, and by more than 16 on
/// fewer than 0.5% (the shipped band: 1.52, 24.4, 0.08%).
#[test]
fn the_art_agrees_with_the_band() {
    let p = Panorama::decode().unwrap();
    let c = canvas::build(&p);
    let (mean, over, max) = agreement(&band_art("hoi"), c.smooth.band(), &p.palette);
    assert!(mean <= 2.5, "mean {mean}");
    assert!(max <= 32.0, "max {max}");
    assert!(over <= 0.005, "over 16: {over}");
}

/// The art's sky is the canvas's sky (no seam where the band meets it): every 2x texel whose 1x
/// texel is the sky with the sky all round it for 2 texels is exactly the sky's colour, 8-bit,
/// and so are the band's whole first 120 rows (1x rows 0-59 are sky in every column).
#[test]
fn the_art_sky_is_the_canvas_sky() {
    let p = Panorama::decode().unwrap();
    let c = canvas::build(&p);
    let band = c.smooth.band();
    let a = band_art("hoi");
    let sky = p.palette[usize::from(canvas::SKY)].map(to_8bit);
    assert_eq!(sky, [0, 0, 12]);
    let mut checked = 0;
    for y in 0..2 * BAND_ROWS {
        for x in 0..2 * WIDTH {
            if y < 120 || sky_around(band, x / 2, y / 2, 2) {
                assert_eq!(texel8(&a, x, y), sky, "({x}, {y})");
                checked += 1;
            }
        }
    }
    assert!(checked > 190_000, "{checked}");
}

/// The horizon glow is the model's smooth gradient in the source's colours.
#[test]
fn the_glow_is_smooth_in_the_source_colours() {
    let p = Panorama::decode().unwrap();
    let c = canvas::build(&p);
    band::assert_smooth_glow(&band_art("hoi"), c.smooth.band(), &p.palette);
}

/// The three ridge texels stay points of their own colour: each one's 2x2 block is the texel.
#[test]
fn the_ridge_texels_are_kept() {
    let p = Panorama::decode().unwrap();
    let c = canvas::build(&p);
    let a = band_art("hoi");
    for (x, y) in RIDGE {
        let want = p.palette[usize::from(c.smooth.band()[y * WIDTH + x])].map(to_8bit);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(texel8(&a, 2 * x + dx, 2 * y + dy), want, "({x}, {y})");
        }
    }
    // They are the bright grey peak and the two dim mauve points.
    let at = |(x, y): (usize, usize)| p.palette[usize::from(c.smooth.band()[y * WIDTH + x])];
    assert_eq!(at(RIDGE[2]).map(to_8bit), [121, 121, 121]);
    assert_eq!(at(RIDGE[0]).map(to_8bit), [24, 12, 24]);
}

/// `LandscapeGpu::new` draws the bundled art: the 2x canvas, its sky rows meeting the band's
/// first row without a seam in any column (within 1/1024 in linear light, both the sky's colour),
/// and the ground continuing the band's last row.
#[test]
fn the_canvas_reads_the_bundled_art_without_a_seam() {
    let Some(gpu) = require_adapter() else { return };
    let p = Panorama::decode().unwrap();
    let c = canvas::build(&p);
    let land = LandscapeGpu::new(&gpu, &p, &c);
    let (bw, bh, _) = read_f16(&gpu, land.band_texture(), 0);
    assert_eq!((bw, bh), (1280, 300));
    let (w, h, texels) = read_f16(&gpu, land.canvas_texture(), 0);
    assert_eq!((w, h), (1280, 1900));
    let at = |x: u32, y: u32| -> [f32; 3] {
        let i = ((y * w + x) * 4) as usize;
        [texels[i], texels[i + 1], texels[i + 2]]
    };
    let sky = p.palette[usize::from(canvas::SKY)].map(|v| srgb::decode(f32::from(v) / 63.0));
    for x in 0..w {
        for y in [798, 799, 800, 801] {
            let t = at(x, y);
            for k in 0..3 {
                assert!(
                    (t[k] - sky[k]).abs() <= 1.0 / 1024.0,
                    "({x}, {y}): {t:?} against the sky {sky:?}"
                );
            }
        }
        // Ground row 0 is the band's last row at gain 1.
        let (a, b) = (at(x, 1099), at(x, 1100));
        for k in 0..3 {
            assert!(
                (a[k] - b[k]).abs() <= 2e-3,
                "column {x}: {a:?} above, {b:?} below"
            );
        }
    }
}
