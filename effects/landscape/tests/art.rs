//! The landscape band's bundled replacement art, `hoi` (the learned-art round, ruling
//! `docs/superpowers/rulings/2026-11-28-learned-art.md`): the owner's Real-ESRGAN band at the 2x
//! level the canvas reads, its flat sky restored from the source so it meets the canvas's sky
//! above it without a seam, its horizon glow the model's smooth gradient in the source's colours
//! (ruling `docs/superpowers/rulings/2026-11-29-hoi-glow.md`), and the three ridge texels the
//! star remover keeps kept. ALKU, U2A and PAM's hold draw it through `LandscapeGpu::new`.

use landscape::panorama::{BAND_ROWS, WIDTH, to_8bit};
use landscape::{LandscapeGpu, Panorama, canvas};
use srr_gpu::{read_f16, require_adapter, srgb};
use srr_picture::{ArtImage, art, validate_art};

#[path = "glow/mod.rs"]
mod glow;

/// The panorama's sky index (0, 0, 3).
const SKY: u8 = canvas::SKY;

/// The ridge texels `landscape::stars` keeps although they are star-coloured: they touch the
/// mountains (review round 3; `round8/tools/destar.py` lists them).
const RIDGE: [(usize, usize); 3] = [(282, 98), (376, 93), (628, 65)];

/// The bundled `name` band, checked as `LandscapeGpu` checks it.
pub fn band_art(name: &str) -> ArtImage {
    let png = art::lookup(name).unwrap_or_else(|| panic!("{name}.png is not bundled"));
    validate_art(
        png,
        (WIDTH as u32, BAND_ROWS as u32),
        art::has_alpha(name),
        art::allowed_scales(name),
    )
    .unwrap()
}

/// The art's texel (x, y) at its 2x level, 8-bit sRGB (it is shipped at 2x).
fn texel8(a: &ArtImage, x: usize, y: usize) -> [u8; 3] {
    let t = a.texels[y * a.width as usize + x];
    std::array::from_fn(|k| (srgb::encode(t[k]) * 255.0).round() as u8)
}

/// The 2x art boxed to 1x in linear light (`srr-picture`'s mip), 8-bit sRGB, against the star-free
/// band through `palette`: (mean |difference| per channel, share of channels more than 16 levels
/// apart, largest difference).
fn agreement(a: &ArtImage, band: &[u8], palette: &[[u8; 3]]) -> (f64, f64, f64) {
    assert_eq!(a.scale, 2);
    let w = a.width as usize;
    let (mut sum, mut over, mut max) = (0.0f64, 0usize, 0.0f64);
    for y in 0..BAND_ROWS {
        for x in 0..WIDTH {
            let want = palette[usize::from(band[y * WIDTH + x])].map(to_8bit);
            for (k, &w8) in want.iter().enumerate() {
                let m = (0..4)
                    .map(|i| a.texels[(2 * y + i / 2) * w + 2 * x + i % 2][k])
                    .sum::<f32>()
                    / 4.0;
                let d = (f64::from(srgb::encode(m)) * 255.0 - f64::from(w8)).abs();
                sum += d;
                over += usize::from(d > 16.0);
                max = max.max(d);
            }
        }
    }
    let n = (WIDTH * BAND_ROWS * 3) as f64;
    (sum / n, over as f64 / n, max)
}

/// Whether every texel within `r` of (x, y) in the 1x band is the sky.
fn sky_around(band: &[u8], x: usize, y: usize, r: usize) -> bool {
    (y.saturating_sub(r)..(y + r + 1).min(BAND_ROWS))
        .all(|v| (x.saturating_sub(r)..(x + r + 1).min(WIDTH)).all(|u| band[v * WIDTH + u] == SKY))
}

/// The art is the band at 2x, RGB.
#[test]
fn the_bundled_band_is_two_times() {
    let a = band_art("hoi");
    assert_eq!(a.scale, 2);
    assert_eq!((a.width, a.height), (1280, 300));
}

/// The art agrees with the picture at the level the canvas reads: boxed to 1x, a channel is off
/// the star-free band by 2.5 levels on average, never by more than 32, and by more than 16 on
/// fewer than 0.5% (the shipped band: 1.52, 24.4, 0.08%). The model's band before its sky was
/// restored was 3.14 off on average (its sky lifted from (0, 0, 12) to (0, 3, 17)).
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
    let sky = p.palette[usize::from(SKY)].map(to_8bit);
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

/// The horizon glow is the model's smooth gradient in the source's colours (`glow`).
#[test]
fn the_glow_is_smooth_in_the_source_colours() {
    let p = Panorama::decode().unwrap();
    let c = canvas::build(&p);
    glow::assert_smooth_glow(&band_art("hoi"), c.smooth.band(), &p.palette);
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
    let sky = p.palette[usize::from(SKY)].map(|v| srgb::decode(f32::from(v) / 63.0));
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

/// Without art the canvas is the 1x picture: the index path stays.
#[test]
fn without_art_the_band_is_the_picture() {
    let Some(gpu) = require_adapter() else { return };
    let p = Panorama::decode().unwrap();
    let c = canvas::build(&p);
    let land = LandscapeGpu::with_art(&gpu, &p, &c, None);
    let (bw, bh, _) = read_f16(&gpu, land.band_texture(), 0);
    assert_eq!((bw, bh), (640, 150));
    let (w, h, _) = read_f16(&gpu, land.canvas_texture(), 0);
    assert_eq!((w, h), (640, 950));
}
