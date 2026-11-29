//! PAM's landscapes with the learned-art round's bands (ruling
//! `docs/superpowers/rulings/2026-11-28-learned-art.md`): the hold draws HOI's `hoi` art, and
//! from the gate the graded landscape draws `hoi-pam`, the same band made by the same recipe
//! from the picture in PAM's grade (the grade recolours by palette index, so one RGB file cannot
//! serve both). The explosion's frames stay the filtered original frames, added as their
//! difference from the filtered background page, which still cancels outside the explosion.

use landscape::panorama::{BAND_ROWS, WIDTH, to_8bit};
use landscape::{Panorama, canvas};
use pam::anim;
use pam::grade::{background, grade_panorama};
use pam::pass::{GRADE_ART, PamPass};
use pam::timeline::phi;
use pam::wash::smooth_wash;
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, read_f16, render_to_rgba_samples, require_adapter, srgb};
use srr_picture::{ArtImage, art, validate_art};

#[path = "../../landscape/tests/glow/mod.rs"]
mod glow;

/// The ridge texels `landscape::stars` keeps (they touch the mountains).
const RIDGE: [(usize, usize); 3] = [(282, 98), (376, 93), (628, 65)];

fn band_art(name: &str) -> ArtImage {
    let png = art::lookup(name).unwrap_or_else(|| panic!("{name}.png is not bundled"));
    validate_art(
        png,
        (WIDTH as u32, BAND_ROWS as u32),
        false,
        art::allowed_scales(name),
    )
    .unwrap()
}

fn texel8(a: &ArtImage, x: usize, y: usize) -> [u8; 3] {
    let t = a.texels[y * a.width as usize + x];
    std::array::from_fn(|k| (srgb::encode(t[k]) * 255.0).round() as u8)
}

/// The graded panorama and its star-free band (the pixels are HOI's, so are the stars).
fn graded() -> (Panorama, Vec<u8>) {
    let hoi = Panorama::decode().unwrap();
    let band = canvas::build(&hoi).smooth.band().to_vec();
    (grade_panorama(&hoi).unwrap(), band)
}

/// `hoi-pam` is the graded band at 2x and agrees with it at the level the canvas reads: boxed
/// to 1x in linear light a channel is off by 2.5 levels on average, never by more than 32, and
/// by more than 16 on fewer than 0.5% (shipped: 1.15, 17.7, 0.003%). Its sky is exactly PAM's
/// sky where the band's sky reaches 2 texels round, and in the first 120 rows; the ridge texels'
/// 2x2 blocks are their graded colours.
#[test]
fn the_graded_band_is_the_grade_at_two_times() {
    assert_eq!(GRADE_ART, "hoi-pam");
    let a = band_art(GRADE_ART);
    assert_eq!((a.width, a.height, a.scale), (1280, 300, 2));
    let (g, band) = graded();
    let (mut sum, mut over, mut max) = (0.0f64, 0usize, 0.0f64);
    for y in 0..BAND_ROWS {
        for x in 0..WIDTH {
            let want = g.palette[usize::from(band[y * WIDTH + x])].map(to_8bit);
            for (k, &w8) in want.iter().enumerate() {
                let m = (0..4)
                    .map(|i| a.texels[(2 * y + i / 2) * 1280 + 2 * x + i % 2][k])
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
    assert!(sum / n <= 2.5, "mean {}", sum / n);
    assert!(max <= 32.0, "max {max}");
    assert!(over as f64 / n <= 0.005, "over 16: {}", over as f64 / n);

    let sky = g.palette[usize::from(canvas::SKY)].map(to_8bit);
    let sky_around = |x: usize, y: usize| {
        (y.saturating_sub(2)..(y + 3).min(BAND_ROWS)).all(|v| {
            (x.saturating_sub(2)..(x + 3).min(WIDTH)).all(|u| band[v * WIDTH + u] == canvas::SKY)
        })
    };
    let mut checked = 0;
    for y in 0..300 {
        for x in 0..1280 {
            if y < 120 || sky_around(x / 2, y / 2) {
                assert_eq!(texel8(&a, x, y), sky, "({x}, {y})");
                checked += 1;
            }
        }
    }
    assert!(checked > 190_000, "{checked}");
    for (x, y) in RIDGE {
        let want = g.palette[usize::from(band[y * WIDTH + x])].map(to_8bit);
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            assert_eq!(texel8(&a, 2 * x + dx, 2 * y + dy), want, "({x}, {y})");
        }
    }
}

/// `hoi-pam`'s horizon glow is the model's smooth gradient in the graded source's colours, as
/// `hoi`'s is (ruling `docs/superpowers/rulings/2026-11-29-hoi-glow.md`).
#[test]
fn the_graded_glow_is_smooth_in_the_source_colours() {
    let (g, band) = graded();
    glow::assert_smooth_glow(&band_art(GRADE_ART), &band, &g.palette);
}

/// The bundled pass reads `hoi` for the hold and `hoi-pam` for the grade, texel for texel at
/// the band's level 0; without art both are the 1x pictures.
#[test]
fn the_pass_reads_each_band() {
    let Some(gpu) = require_adapter() else { return };
    let pass = PamPass::new(&gpu).unwrap();
    let (hoi, grade) = pass.landscapes();
    for (land, name) in [(hoi, "hoi"), (grade, GRADE_ART)] {
        let a = band_art(name);
        let (w, h, texels) = read_f16(&gpu, land.band_texture(), 0);
        assert_eq!((w, h), (1280, 300), "{name}");
        for (x, y) in [
            (0u32, 0u32),
            (700, 130),
            (1256, 131),
            (640, 250),
            (1279, 299),
        ] {
            let i = ((y * w + x) * 4) as usize;
            let want = a.texels[(y * w + x) as usize];
            for k in 0..3 {
                assert!(
                    (texels[i + k] - want[k]).abs() <= 1e-3 * want[k].max(1e-3) + 1e-4,
                    "{name} ({x}, {y}): {:?} against {want:?}",
                    &texels[i..i + 3]
                );
            }
        }
    }
    let plain = PamPass::with_art(&gpu, None, None).unwrap();
    let (hoi, grade) = plain.landscapes();
    for land in [hoi, grade] {
        let (w, h, _) = read_f16(&gpu, land.band_texture(), 0);
        assert_eq!((w, h), (640, 150));
    }
}

/// Tick `t` smooth, drawn by `pass` into a 4-sample `w` × `h` target through the band's view.
fn draw(gpu: &Gpu, pass: &mut PamPass, t: f64, w: u32, h: u32) -> Vec<u8> {
    let xform = landscape::band_transform(&Framing {
        width: w,
        height: h,
    });
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, t, Style::Smooth, xform)
    })
}

/// The frame position (x, 25 + v/1.2) at output pixel (x, y)'s centre.
fn frame_pos(x: u32, y: u32, w: u32, h: u32) -> (f64, f64) {
    let f = landscape::band_transform(&Framing {
        width: w,
        height: h,
    });
    let nx = (f64::from(x) + 0.5) / f64::from(w) * 2.0 - 1.0;
    let ny = 1.0 - (f64::from(y) + 0.5) / f64::from(h) * 2.0;
    let u = (nx - f64::from(f[2])) / f64::from(f[0]);
    let v = (ny - f64::from(f[3])) / f64::from(f[1]);
    (u, 25.0 + v / 1.2)
}

/// The explosion over the art canvas (the owner's question: the filter stays on the explosion's
/// frames, the landscape is the art): through every key frame with no wash, in both shapes at
/// 640 × 360 and 360 × 640 (the frames magnified, read at their level 0, so the filter's reach
/// is two frame pixels), every output pixel of the band (frame rows 27-172) more than 5 texels
/// from every star (they twinkle on the landscape clock) whose frame pixel is the background
/// page in that frame for 3 pixels round is the bare graded landscape: within 1/255 of the same
/// pixel at the first key frame with no wash, where it is the background page too. So the difference against the filtered original
/// page cancels outside the explosion on the art canvas: no ghost of the old landscape, no
/// halo at the mask's edge.
#[test]
fn the_explosion_cancels_outside_its_mask_on_the_art() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = PamPass::new(&gpu).unwrap();
    assert_eq!(pass.landscapes().1.band_texture().width(), 1280);
    let b = background();
    let frames = anim::drawn();
    let keys: Vec<(f64, usize)> = (0..40)
        .map(|k| (201.0 + 4.0 * k as f64, k))
        .filter(|&(t, _)| smooth_wash(t) == 0.0)
        .collect();
    assert!(keys.len() >= 20, "{keys:?}");
    for (w, h) in [(640u32, 360u32), (360, 640)] {
        let (t0, k0) = keys[0];
        assert_eq!(phi(t0), k0 as f64);
        let reference = draw(&gpu, &mut pass, t0, w, h);
        // The 1x canvas cells within 5 of a star.
        let mut near = vec![false; 640 * 950];
        for s in &canvas::build(&Panorama::decode().unwrap()).smooth.stars {
            for y in (s.y as i32 - 6).max(0)..(s.y as i32 + 7).min(950) {
                for x in (s.x as i32 - 6).max(0)..(s.x as i32 + 7).min(640) {
                    near[(y * 640 + x) as usize] = true;
                }
            }
        }
        // Panorama column u + 320, canvas row 400 + band row (v - 25).
        let starry = |u: f64, v: f64| near[(375.0 + v) as usize * 640 + (u + 320.0) as usize];
        let clear = |k: usize, fx: usize, fy: usize| {
            (fy - 3..=fy + 3).all(|y| {
                (fx.saturating_sub(3)..=(fx + 3).min(319))
                    .all(|x| frames[k][y * 320 + x] == b[y * 320 + x])
            })
        };
        let mut checked = 0;
        for &(t, k) in &keys[1..] {
            let got = draw(&gpu, &mut pass, t, w, h);
            for y in 0..h {
                for x in 0..w {
                    let (u, v) = frame_pos(x, y, w, h);
                    if !(0.0..320.0).contains(&u) || !(27.0..172.0).contains(&v) || starry(u, v) {
                        continue;
                    }
                    let (fx, fy) = (u as usize, v as usize);
                    if !(clear(k, fx, fy) && clear(k0, fx, fy)) {
                        continue;
                    }
                    let i = ((y * w + x) * 4) as usize;
                    for c in 0..3 {
                        assert!(
                            got[i + c].abs_diff(reference[i + c]) <= 1,
                            "{w}x{h} tick {t} (frame {k}) ({x}, {y}) frame ({fx}, {fy}): {:?} against {:?}",
                            &got[i..i + 3],
                            &reference[i..i + 3]
                        );
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked > 200_000, "{w}x{h}: {checked}");
    }
}

/// The densest cloud is today's frame (the owner: "Keep the filter we use today. This filter
/// only applies to the explosion right? Not the background."; fix round, review finding "the
/// background art leaks into the explosion"). The explosion is added as its difference from the
/// filtered page, so over the art canvas the art's detail beyond the filtered page came through
/// the most opaque cloud at full strength (crisp rock edges printed on the cloud at PAM 300).
/// Where the explosion covers the landscape, the landscape under it is the filtered picture, as
/// the frames were drawn on it. Through the key frames 22-30 in both shapes at 640 × 360 and
/// 360 × 640: every output pixel whose frame pixel has the explosion's mask for 3 pixels round,
/// over which the frame differs from the page by at least 0.12 (linear, the largest channel, on
/// average), is the path without art's within 2 levels.
#[test]
fn the_dense_cloud_is_todays_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut art = PamPass::new(&gpu).unwrap();
    let mut plain = PamPass::with_art(&gpu, None, None).unwrap();
    let b = background();
    let frames = anim::drawn();
    let pal = anim::palette();
    let lin = |i: u8| pal[usize::from(i)].map(|v| srgb::decode(f32::from(v) / 63.0));
    let apart = |frame: &[u8], i: usize| {
        let (f, g) = (lin(frame[i]), lin(b[i]));
        (0..3).map(|c| (f[c] - g[c]).abs()).fold(0.0f32, f32::max)
    };
    for (w, h) in [(640u32, 360u32), (360, 640)] {
        let mut checked = 0;
        for (k, frame) in frames.iter().enumerate().take(31).skip(22) {
            let t = 201.0 + 4.0 * k as f64;
            assert_eq!(phi(t), k as f64);
            let dense = |fx: usize, fy: usize| {
                if !(3..317).contains(&fx) || !(3..197).contains(&fy) {
                    return false;
                }
                let mut sum = 0.0;
                for y in fy - 3..=fy + 3 {
                    for x in fx - 3..=fx + 3 {
                        let i = y * 320 + x;
                        if frame[i] == b[i] {
                            return false;
                        }
                        sum += apart(frame, i);
                    }
                }
                sum / 49.0 >= 0.12
            };
            let got = draw(&gpu, &mut art, t, w, h);
            let want = draw(&gpu, &mut plain, t, w, h);
            for y in 0..h {
                for x in 0..w {
                    let (u, v) = frame_pos(x, y, w, h);
                    if !(0.0..320.0).contains(&u) || !(0.0..200.0).contains(&v) {
                        continue;
                    }
                    if !dense(u as usize, v as usize) {
                        continue;
                    }
                    let i = ((y * w + x) * 4) as usize;
                    for c in 0..3 {
                        assert!(
                            got[i + c].abs_diff(want[i + c]) <= 2,
                            "{w}x{h} tick {t} ({x}, {y}) frame ({u:.1}, {v:.1}): {:?} against {:?}",
                            &got[i..i + 3],
                            &want[i..i + 3]
                        );
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked > 5_000, "{w}x{h}: {checked}");
    }
}
