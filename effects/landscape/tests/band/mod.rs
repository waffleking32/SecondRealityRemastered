//! The bundled landscape art bands (`hoi`, and `hoi-pam` in PAM's grade) against the picture:
//! shared by `landscape`'s and `pam`'s art tests (`#[path]`).

use landscape::canvas::SKY;
use landscape::panorama::{BAND_ROWS, WIDTH, to_8bit};
use srr_gpu::srgb;
use srr_picture::{ArtImage, art, validate_art};

/// The ridge texels `landscape::stars::find` keeps although they are star-coloured: they touch
/// the mountains (rule 3 of `stars.rs`).
pub const RIDGE: [(usize, usize); 3] = [(282, 98), (376, 93), (628, 65)];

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
pub fn texel8(a: &ArtImage, x: usize, y: usize) -> [u8; 3] {
    let t = a.texels[y * a.width as usize + x];
    std::array::from_fn(|k| (srgb::encode(t[k]) * 255.0).round() as u8)
}

/// The 2x art boxed to 1x in linear light (`srr-picture`'s mip), 8-bit sRGB, against the star-free
/// band through `palette`: (mean |difference| per channel, share of channels more than 16 levels
/// apart, largest difference).
pub fn agreement(a: &ArtImage, band: &[u8], palette: &[[u8; 3]]) -> (f64, f64, f64) {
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
pub fn sky_around(band: &[u8], x: usize, y: usize, r: usize) -> bool {
    (y.saturating_sub(r)..(y + r + 1).min(BAND_ROWS))
        .all(|v| (x.saturating_sub(r)..(x + r + 1).min(WIDTH)).all(|u| band[v * WIDTH + u] == SKY))
}

/// Whether the 1x band's texel (x, y) is the horizon glow through `palette`: green 0 and bluer
/// than the flat sky's (0, 0, 12). Outside the band it is not.
fn is_glow(band: &[u8], palette: &[[u8; 3]], x: isize, y: isize) -> bool {
    if x < 0 || y < 0 || x >= WIDTH as isize || y >= BAND_ROWS as isize {
        return false;
    }
    let c = palette[usize::from(band[y as usize * WIDTH + x as usize])].map(to_8bit);
    c[1] == 0 && c[2] > 12
}

/// The glow inside the band: its texels whose eight neighbours are glow too (away from the
/// mountains and the flat sky), by 1x row.
fn inner_glow(band: &[u8], palette: &[[u8; 3]]) -> Vec<Vec<usize>> {
    (0..BAND_ROWS)
        .map(|y| {
            (0..WIDTH)
                .filter(|&x| {
                    (-1..=1).all(|v| {
                        (-1..=1).all(|u| is_glow(band, palette, x as isize + u, y as isize + v))
                    })
                })
                .collect()
        })
        .collect()
}

/// The horizon glow of `a` (2x art of `band` through `palette`) is the model's smooth gradient in
/// the source's colours (`docs/superpowers/rulings/2026-11-29-hoi-glow.md`). Smooth: across the
/// inner glow, fewer than 3% of horizontal neighbours (red and blue) differ by 2 levels or more
/// (shipped 1.25%; the source magnified by the canvas's filter keeps its dithered steps: 8.2%).
/// In the source's colours: on each 1x row with at least 4 inner glow texels, the mean of their
/// 2x pixels is the mean of the source texels within 2 levels per channel (shipped: 0.46 red,
/// 0 green, 0.98 blue; the upscaling model's own colours are up to 4.8, 2.6 and 5.7 off).
pub fn assert_smooth_glow(a: &ArtImage, band: &[u8], palette: &[[u8; 3]]) {
    let rows = inner_glow(band, palette);
    let (mut steps, mut pairs, mut checked) = (0usize, 0usize, 0);
    for (y, xs) in rows.iter().enumerate() {
        let mut inner = vec![false; WIDTH];
        for &x in xs {
            inner[x] = true;
        }
        for &x in xs {
            for (dy, dx) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let (px, py) = (2 * x + dx, 2 * y + dy);
                // The 2x pixel to the right, and its texel.
                let next = px + 1;
                if next < 2 * WIDTH && inner[next / 2] {
                    let (p, q) = (texel8(a, px, py), texel8(a, next, py));
                    for k in [0, 2] {
                        steps += usize::from(p[k].abs_diff(q[k]) >= 2);
                        pairs += 1;
                    }
                }
            }
        }
        if xs.len() < 4 {
            continue;
        }
        checked += 1;
        for k in 0..3 {
            let art = xs
                .iter()
                .flat_map(|&x| {
                    [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(u, v)| (2 * x + u, 2 * y + v))
                })
                .map(|(px, py)| f64::from(texel8(a, px, py)[k]))
                .sum::<f64>()
                / (4 * xs.len()) as f64;
            let src = xs
                .iter()
                .map(|&x| f64::from(palette[usize::from(band[y * WIDTH + x])].map(to_8bit)[k]))
                .sum::<f64>()
                / xs.len() as f64;
            assert!(
                (art - src).abs() <= 2.0,
                "row {y} channel {k}: the art's glow {art:.2}, the source's {src:.2}"
            );
        }
    }
    assert!(checked >= 20, "{checked} glow rows");
    assert!(pairs > 30_000, "{pairs}");
    let share = steps as f64 / pairs as f64;
    assert!(share < 0.03, "steps of 2 levels or more: {share}");
}
