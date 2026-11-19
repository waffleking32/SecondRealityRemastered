//! PAM's GPU pass and the whole `Pam` effect (spec §5), driven through
//! `Effect` into a 4-sample target as the player and export create it (the
//! pass draws into the resolved 1-sample `view`).

use landscape::Panorama;
use pam::pass::{PamPass, Params};
use pam::{DURATION_TICKS, Pam, anim, reference, timeline};
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};
use u2a::U2a;

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
/// Spec §5's golden ticks: the hold, the flash, the early ring under wash 4,
/// the mid ring, the wide band, the rising wash, the dome, the white.
const GOLDEN_TICKS: [u32; 8] = [100, 198, 214, 262, 300, 330, 352, 370];
/// U2A's last tick: the bare landscape PAM's hold continues.
const U2A_LAST: f64 = 1551.0;

fn render_at(gpu: &Gpu, effect: &mut dyn Effect<Gpu>, t: Time, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &t, &frame)
    })
}

fn render(gpu: &Gpu, effect: &mut dyn Effect<Gpu>, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    render_at(gpu, effect, Time::from_ticks(ticks), w, h)
}

/// Tick `t` in `style` drawn by `pass` directly into a 4-sample `w` × `h`
/// target, through the band's view.
fn draw(gpu: &Gpu, pass: &mut PamPass, t: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
    let xform = landscape::band_transform(&Framing {
        width: w,
        height: h,
    });
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, t, style, xform)
    })
}

fn pixel(rgba: &[u8], w: u32, x: u32, y: u32) -> [u8; 3] {
    let i = ((y * w + x) * 4) as usize;
    [rgba[i], rgba[i + 1], rgba[i + 2]]
}

/// Whether two output rows' every pixel is within 1/255 of the row's first.
fn uniform_row(rgba: &[u8], w: u32, y: u32) -> bool {
    let first = pixel(rgba, w, 0, y);
    (0..w).all(|x| {
        pixel(rgba, w, x, y)
            .iter()
            .zip(first)
            .all(|(a, b)| a.abs_diff(b) <= 1)
    })
}

/// The longest run of uniform output rows (a bar), as a share of the height.
fn longest_uniform_band(rgba: &[u8], w: u32, h: u32) -> f64 {
    let (mut run, mut longest) = (0u32, 0u32);
    for y in 0..h {
        if uniform_row(rgba, w, y) {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    f64::from(longest) / f64::from(h)
}

/// The frame row (25 + v/1.2) at output row `y`'s centre.
fn frame_row(y: u32, w: u32, h: u32) -> f64 {
    let x = landscape::band_transform(&Framing {
        width: w,
        height: h,
    });
    let ndc = 1.0 - (f64::from(y) + 0.5) / f64::from(h) * 2.0;
    let v = (ndc - f64::from(x[3])) / f64::from(x[1]);
    25.0 + v / 1.2
}

#[test]
fn the_effect_is_pam_and_lasts_377_ticks() {
    let effect = Pam::new(Style::Classic);
    assert_eq!(effect.style(), Style::Classic);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "pam");
    assert_eq!(DURATION_TICKS, 377.0);
    assert!((effect.duration().ticks() - 377.0).abs() < 1e-9);
}

/// Classic at 4:3, 1600 × 1200: a frame pixel is exactly 5 × 6 output pixels
/// and no pixel centre lies on a cell edge. Each cell's centre pixel equals
/// the CPU reference (the port's pictures) within 1/255; at the hold, U2A's
/// page through HOI's palette (`0a68ffb9…`).
#[test]
fn classic_cells_equal_the_reference() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (1600, 1200);
    let mut effect = Pam::new(Style::Classic);
    let hold = landscape::panorama::page_rgb(&Panorama::decode().unwrap(), 320);
    for tick in [100i64, 201, 252, 321, 357] {
        let rgba = render(&gpu, &mut effect, tick as f64, w, h);
        let want: Vec<u8> = match reference::page(tick) {
            Some((_, rgb)) => rgb.to_vec(),
            None => hold.clone(),
        };
        let mut bad = 0;
        for y in 0..200u32 {
            for x in 0..320u32 {
                let i = ((y * 320 + x) * 3) as usize;
                let got = pixel(&rgba, w, 5 * x + 2, 6 * y + 3);
                if (0..3).any(|c| got[c].abs_diff(want[i + c]) > 1) {
                    if bad < 10 {
                        eprintln!(
                            "tick {tick} cell ({x}, {y}): {got:?}, want {:?}",
                            &want[i..i + 3]
                        );
                    }
                    bad += 1;
                }
            }
        }
        assert_eq!(bad, 0, "tick {tick}: {bad} cells differ");
    }
}

/// Smooth at t = 261 (frame 15 exactly, α = 0, no wash), 320 × 180: where the
/// frame's 5 × 5 neighbourhood of the pixel's cell is one index (inside the
/// band, so the canvas is the background page there, and no star's light
/// reaches: smooth's stars are about 2 px across at this size, review round
/// 3), base + the frame − the background is the frame's colour, as classic
/// shows it, within 2/255.
#[test]
fn smooth_at_a_whole_frame_is_the_frame() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (320, 180);
    let t = 261.0;
    assert_eq!(timeline::phi(t), 15.0);
    assert_eq!(pam::wash::smooth_wash(t), 0.0);
    let smooth = render(&gpu, &mut Pam::new(Style::Smooth), t, w, h);
    let classic = render(&gpu, &mut Pam::new(Style::Classic), t, w, h);
    let frame = &anim::drawn()[15];
    let (mut checked, mut bad) = (0, 0);
    for y in 0..h {
        let fy = frame_row(y, w, h).floor() as usize;
        if !(27..=172).contains(&fy) {
            continue;
        }
        for x in 2..w - 2 {
            let fx = x as usize;
            let centre = frame[fy * 320 + fx];
            let uniform = (fy - 2..=fy + 2)
                .all(|yy| (fx - 2..=fx + 2).all(|xx| frame[yy * 320 + xx] == centre));
            if !uniform {
                continue;
            }
            checked += 1;
            let (s, c) = (pixel(&smooth, w, x, y), pixel(&classic, w, x, y));
            if (0..3).any(|i| s[i].abs_diff(c[i]) > 2) {
                if bad < 10 {
                    eprintln!("({x}, {y}) frame ({fx}, {fy}): smooth {s:?}, classic {c:?}");
                }
                bad += 1;
            }
        }
    }
    eprintln!("{checked} uniform pixels checked");
    assert!(checked > 12_000, "only {checked} uniform pixels");
    assert_eq!(bad, 0, "{bad} of {checked} pixels differ");
}

/// The measuring size of the fireball tests: 1920 × 1080, 6 output pixels a
/// frame column and 7.2 a frame row, so a block of one frame pixel would be
/// several output pixels across.
const FINE: (u32, u32) = (1920, 1080);

/// The fireball's output pixels at `FINE`: every pixel whose frame position
/// (scale 1) lies in a frame pixel that, with its 5 × 5 neighbourhood,
/// differs from the background page in every one of `frames` (so a layer's
/// in-between scale, at most a few frame pixels at the cloud's rim, keeps
/// inside the cloud).
fn fireball(frames: &[usize]) -> Vec<(u32, u32)> {
    let (w, h) = FINE;
    let page = pam::grade::background();
    let drawn = anim::drawn();
    let inside = |cx: i64, cy: i64| {
        frames.iter().all(|&k| {
            (cy - 2..=cy + 2).all(|y| {
                (cx - 2..=cx + 2).all(|x| {
                    (0..320).contains(&x) && (0..200).contains(&y) && {
                        let i = (y * 320 + x) as usize;
                        drawn[k][i] != page[i]
                    }
                })
            })
        })
    };
    let mut pixels = Vec::new();
    for y in 0..h {
        let sy = frame_row(y, w, h).floor() as i64;
        for x in 0..w {
            let sx = ((f64::from(x) + 0.5) * 320.0 / f64::from(w)).floor() as i64;
            if inside(sx, sy) {
                pixels.push((x, y));
            }
        }
    }
    pixels
}

/// Along the rows, over `pixels` (each with its two right-hand neighbours),
/// summed over the channels in 8-bit codes: (Σ|Δ|, Σ|Δ²|), the first and
/// second differences.
fn differences(rgba: &[u8], w: u32, pixels: &[(u32, u32)]) -> (f64, f64) {
    let (mut first, mut second) = (0.0, 0.0);
    for &(x, y) in pixels {
        if x + 2 >= w {
            continue;
        }
        let [a, b, c] = [x, x + 1, x + 2].map(|x| pixel(rgba, w, x, y).map(f64::from));
        for i in 0..3 {
            first += (b[i] - a[i]).abs();
            second += (c[i] - 2.0 * b[i] + a[i]).abs();
        }
    }
    (first, second)
}

/// The explosion reads as one continuous picture (review round 3: "Explosion
/// effect is very pixelated"), at key frames and in-betweens alike: inside
/// the fireball at 1920 × 1080 the second difference along a row is small
/// against the first, Σ|Δ²| ≤ 0.6 Σ|Δ|. A frame drawn as blocks puts its
/// whole change into one step at each block edge, where Δ² is twice Δ, so
/// it sits near 2; a filtered picture's ramps, sampled 6 to an original
/// pixel, have little curvature between samples.
#[test]
fn the_explosion_has_no_block_edges() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = FINE;
    let region = fireball(&[15, 16]);
    assert!(region.len() > 40_000, "{} fireball pixels", region.len());
    let mut effect = Pam::new(Style::Smooth);
    for t in [261.0, 262.0, 263.0, 264.3, 265.0] {
        let rgba = render(&gpu, &mut effect, t, w, h);
        let (first, second) = differences(&rgba, w, &region);
        let ratio = second / first;
        eprintln!("t {t}: Σ|Δ| {first:.0}, Σ|Δ²| {second:.0}, ratio {ratio:.3}");
        assert!(
            ratio <= 0.6,
            "t {t}: Σ|Δ²| / Σ|Δ| = {ratio:.3}, block edges"
        );
    }
}

/// No pulse between soft and crisp (review round 3; the sharp-pixels
/// ruling's rejected remedy was soft on in-betweens only): the fireball's
/// mean row gradient at each in-between tick of 261–265 is within 15% of
/// the straight line between its key frames' (t = 261, frame 15; t = 265,
/// frame 16), and the same in the next interval, 265–269.
#[test]
fn key_frames_and_in_betweens_are_equally_sharp() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = FINE;
    let mut effect = Pam::new(Style::Smooth);
    for (k, t0) in [(15usize, 261.0f64), (16, 265.0)] {
        assert_eq!(timeline::phi(t0), k as f64);
        let region = fireball(&[k, k + 1]);
        let mut gradient = |t: f64| {
            let rgba = render(&gpu, &mut effect, t, w, h);
            differences(&rgba, w, &region).0 / region.len() as f64
        };
        let (a, b) = (gradient(t0), gradient(t0 + 4.0));
        for alpha in [0.25, 0.5, 0.75] {
            let g = gradient(t0 + 4.0 * alpha);
            let line = a + alpha * (b - a);
            eprintln!("frame {k} + {alpha}: gradient {g:.3}, keys {a:.3} .. {b:.3}");
            assert!(
                (g / line - 1.0).abs() <= 0.15,
                "frame {k} + {alpha}: gradient {g:.3} against {line:.3}"
            );
        }
    }
}

/// The seam (spec §5): at the hold's first tick both styles are U2A's last
/// frame, its bare landscape at tick 1551, within the golden tolerance, in
/// both shapes, and the hold holds: classic's first and last ticks are the
/// same picture, and smooth's differ only at the stars, which twinkle on
/// through the hold (review round 3). The stars stay where they are.
#[test]
fn the_hold_is_u2as_last_frame() {
    // One landscape clock: U2A's state holds from its teardown, and PAM's
    // clock starts there.
    assert_eq!(
        landscape::stars::PAM_CLOCK,
        landscape::stars::U2A_CLOCK + u2a::timeline::TEARDOWN as f64
    );
    assert_eq!(pam::pass::landscape_clock(0.0), landscape::stars::PAM_CLOCK);
    let Some(gpu) = require_adapter() else { return };
    let hoi = Panorama::decode().unwrap();
    let stars = landscape::canvas::build(&hoi).smooth.stars;
    for (style, name) in STYLES {
        let mut pam = Pam::new(style);
        let mut u2a = U2a::new(style);
        for (w, h) in SHAPES {
            let ours = render(&gpu, &mut pam, 0.0, w, h);
            let theirs = render(&gpu, &mut u2a, U2A_LAST, w, h);
            let differing = golden::differing_pixels(&ours, &theirs);
            eprintln!("{name} {w}x{h}: {differing} pixels differ");
            assert!(
                differing * 1000 <= (w * h) as usize * golden::PIXEL_SHARE_PER_MILLE,
                "{name} {w}x{h}: {differing} pixels differ from U2A's last frame"
            );
            let xform = landscape::band_transform(&Framing {
                width: w,
                height: h,
            });
            let on = landscape::stars::on_screen(&stars, xform, w, h, 320.0);
            let near_a_star = |x: u32, y: u32| {
                on.iter().any(|&(_, sx, sy)| {
                    let (dx, dy) = (x as f32 + 0.5 - sx, y as f32 + 0.5 - sy);
                    dx * dx + dy * dy <= 16.0
                })
            };
            for tick in [100.0, 195.9] {
                let later = render(&gpu, &mut pam, tick, w, h);
                if style == Style::Classic {
                    assert!(later == ours, "{name} {w}x{h}: tick {tick}");
                    continue;
                }
                let (mut off, mut twinkled) = (0, 0);
                for y in 0..h {
                    for x in 0..w {
                        if pixel(&later, w, x, y) == pixel(&ours, w, x, y) {
                            continue;
                        }
                        if near_a_star(x, y) {
                            twinkled += 1;
                        } else {
                            off += 1;
                        }
                    }
                }
                eprintln!(
                    "{name} {w}x{h} tick {tick}: {twinkled} star pixels changed, {off} others"
                );
                assert_eq!(
                    off, 0,
                    "{name} {w}x{h} tick {tick}: pixels off the stars changed"
                );
                assert!(twinkled > 100, "{name} {w}x{h} tick {tick}: no twinkle");
            }
        }
    }
}

/// Smooth runs at continuous ticks; classic at whole ones.
#[test]
fn smooth_is_continuous_and_classic_steps() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = SHAPES[0];
    let mut smooth = Pam::new(Style::Smooth);
    let a = render(&gpu, &mut smooth, 262.0, w, h);
    let b = render(&gpu, &mut smooth, 262.5, w, h);
    assert!(a != b, "smooth 262.0 = 262.5");
    let mut classic = Pam::new(Style::Classic);
    let a = render(&gpu, &mut classic, 262.0, w, h);
    let b = render(&gpu, &mut classic, 262.5, w, h);
    assert!(a == b, "classic 262.0 ≠ 262.5");
}

/// Tick 300 rendered cold equals tick 300 rendered after 360 and 120: no
/// history carries between frames (the landscape bound, the uniforms). At the
/// pass, smooth 300 also survives a classic draw and other frames in the
/// enhancer's slots between two smooth draws.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for (style, name) in STYLES {
        for (w, h) in SHAPES {
            let direct = render(&gpu, &mut Pam::new(style), 300.0, w, h);
            let mut used = Pam::new(style);
            for tick in [360.0, 120.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 300.0, w, h);
            assert!(
                direct.chunks(4).any(|p| p[..3] != direct[..3]),
                "{name} {w}x{h}: a flat frame"
            );
            assert!(direct == after, "{name} {w}x{h}: frames differ");
        }
    }
    for (w, h) in SHAPES {
        // An in-between (t = 263: frames 15 and 16 at α = ½) twice alike.
        let mut smooth = Pam::new(Style::Smooth);
        let a = render(&gpu, &mut smooth, 263.0, w, h);
        let b = render(&gpu, &mut Pam::new(Style::Smooth), 263.0, w, h);
        assert!(a == b, "smooth {w}x{h}: the in-between at 263 differs");
        let mut pass = PamPass::new(&gpu).unwrap();
        let first = draw(&gpu, &mut pass, 300.0, Style::Smooth, w, h);
        draw(&gpu, &mut pass, 300.0, Style::Classic, w, h);
        draw(&gpu, &mut pass, 230.5, Style::Smooth, w, h);
        draw(&gpu, &mut pass, 351.0, Style::Classic, w, h);
        let again = draw(&gpu, &mut pass, 300.0, Style::Smooth, w, h);
        assert!(
            first == again,
            "pass {w}x{h}: smooth 300 differs after classic"
        );
    }
}

/// The enhancer runs once at construction (the background page), then once
/// per frame a smooth draw wants that no slot holds: 262 wants frames 15 and
/// 16 (two runs), 263 the same (none), 266 frames 16 and 17 (one).
#[test]
fn slots_follow_the_frames() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = SHAPES[0];
    let xform = landscape::band_transform(&Framing {
        width: w,
        height: h,
    });
    let layers = |t: f64| {
        let (p, _) = Params::at(t, Style::Smooth, xform, (w, h));
        (p.state[2], p.state[3])
    };
    assert_eq!(layers(262.0), (15, 16));
    assert_eq!(layers(263.0), (15, 16));
    assert_eq!(layers(266.0), (16, 17));
    let mut pass = PamPass::new(&gpu).unwrap();
    assert_eq!(pass.runs(), 1, "the background");
    for (t, runs) in [(262.0, 3), (263.0, 3), (266.0, 4)] {
        draw(&gpu, &mut pass, t, Style::Smooth, w, h);
        assert_eq!(pass.runs(), runs, "after {t}");
    }
}

/// 9:16 smooth at the dome (t = 352): above the original's frame the canvas's
/// starry sky shows, not a bar, and no band of uniform rows is taller than 2%
/// of the output.
#[test]
fn smooth_portrait_has_sky_not_bars() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = SHAPES[1];
    let rgba = render(&gpu, &mut Pam::new(Style::Smooth), 352.0, w, h);
    let above: Vec<u32> = (0..h).filter(|&y| frame_row(y, w, h) < 0.0).collect();
    assert!(above.len() > 40, "{} rows above the frame", above.len());
    let first = pixel(&rgba, w, 0, above[0]);
    assert!(
        above
            .iter()
            .any(|&y| (0..w).any(|x| pixel(&rgba, w, x, y) != first)),
        "the rows above the frame are one colour"
    );
    let band = longest_uniform_band(&rgba, w, h);
    eprintln!(
        "smooth 180x320 at 352: longest uniform band {:.2} %",
        100.0 * band
    );
    assert!(band <= 0.02, "a uniform band of {:.2} %", 100.0 * band);
}

/// The look rule (no bars, no crop): in held smooth frames at 9:16 and 16:9,
/// no band of uniform rows is taller than 2% of the output, except where the
/// whole screen is the flash's white (196–200, 361–). Classic's measurements
/// are printed: off the frame it shows index 0 through the tick's copy (ruling
/// PM3), as the original's screen did.
#[test]
fn held_frames_have_no_uniform_band() {
    let Some(gpu) = require_adapter() else { return };
    let mut worst = Vec::new();
    for (style, name) in STYLES {
        let mut effect = Pam::new(style);
        for (w, h) in [(180, 320), (320, 180)] {
            for tick in [100.0, 214.0, 262.0, 300.0, 330.0, 352.0] {
                let rgba = render(&gpu, &mut effect, tick, w, h);
                let band = longest_uniform_band(&rgba, w, h);
                eprintln!(
                    "{name} {w}x{h} at {tick}: longest uniform band {:.2} %",
                    100.0 * band
                );
                if style == Style::Smooth && band > 0.02 {
                    worst.push(format!("{name} {w}x{h} at {tick}: {:.2} %", 100.0 * band));
                }
            }
        }
    }
    assert!(worst.is_empty(), "uniform bands: {worst:?}");
}

/// The flash and the closing white are flat: classic at copy 63's 251,
/// smooth at pure white (ruling PM6).
#[test]
fn the_whites_are_flat() {
    let Some(gpu) = require_adapter() else { return };
    for (style, want) in [(Style::Classic, 251u8), (Style::Smooth, 255)] {
        let mut effect = Pam::new(style);
        for (w, h) in SHAPES {
            for tick in [196.0, 198.0, 200.0, 361.0, 370.0, 376.9] {
                let rgba = render(&gpu, &mut effect, tick, w, h);
                assert!(
                    rgba.chunks(4).all(|p| p[..3] == [want; 3]),
                    "{style:?} {w}x{h} at {tick}: not flat {want}, first {:?}",
                    &rgba[..3]
                );
            }
        }
    }
}

#[test]
fn golden_frames() {
    let Some(gpu) = require_adapter() else { return };
    for (style, name) in STYLES {
        let mut effect = Pam::new(style);
        for (w, h) in SHAPES {
            for tick in GOLDEN_TICKS {
                let rgba = render(&gpu, &mut effect, f64::from(tick), w, h);
                golden::check(&format!("pam-{tick}-{name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

/// Smooth's background page is B without the landscape's stars (review
/// round 3): it differs from B exactly at the band's star texels in columns
/// 320-639, and there it is the grade of the sky the canvas fills them with.
#[test]
fn the_starless_page_is_b_without_the_stars() {
    let hoi = Panorama::decode().unwrap();
    let canvas = landscape::canvas::build(&hoi);
    let b = pam::grade::background();
    let page = pam::pass::starless_page(&canvas);
    let mut want = 0;
    for star in &canvas.smooth.stars {
        for &(x, y) in &star.texels {
            let (x, y) = (usize::from(x), usize::from(y));
            if y < landscape::canvas::EXTEND || x < 320 {
                continue;
            }
            let row = y - landscape::canvas::EXTEND;
            let i = (row + 25) * 320 + x - 320;
            assert_eq!(
                b[i],
                pam::grade::LUT[usize::from(hoi.at(x, row))],
                "B at ({x}, {row})"
            );
            assert_eq!(
                page[i],
                pam::grade::LUT[usize::from(canvas.smooth.band()[row * 640 + x])]
            );
            want += 1;
        }
    }
    let changed = b.iter().zip(&page).filter(|(p, q)| p != q).count();
    eprintln!("{changed} of {want} star texels changed");
    assert!(want > 500, "{want}");
    // A dim star's grade may equal the sky's: a texel can stay.
    assert!(
        changed <= want && changed * 10 >= want * 9,
        "{changed} of {want}"
    );
}

/// Smooth's frames are the frames with the stars out (review round 3, after
/// review): wherever a frame is the background page B (mask 0) its index is
/// the starless page's, and inside its mask a star texel is the frame's
/// nearest non-star texel of its row, so the filtered, scaled frames carry no
/// copy of a star; every other texel is the frame's. The masks stay against B.
#[test]
fn smooth_frames_are_starless() {
    let hoi = Panorama::decode().unwrap();
    let canvas = landscape::canvas::build(&hoi);
    let b = pam::grade::background();
    let page = pam::pass::starless_page(&canvas);
    let classic = pam::pass::frame_texels();
    let smooth = pam::pass::smooth_frame_texels(&canvas, &page);
    assert_eq!(smooth.len(), classic.len());
    // The page's star texels: where the starless page is not B, or a star's
    // texel the grade left at the sky's value.
    let mut is_star = vec![false; anim::PIXELS];
    for star in &canvas.smooth.stars {
        for &(x, y) in &star.texels {
            let (x, y) = (usize::from(x), usize::from(y));
            if y >= landscape::canvas::EXTEND && x >= 320 {
                is_star[(y - landscape::canvas::EXTEND + 25) * 320 + x - 320] = true;
            }
        }
    }
    let (mut outside, mut inside) = (0, 0);
    for (i, (s, c)) in smooth.chunks(2).zip(classic.chunks(2)).enumerate() {
        let p = i % anim::PIXELS;
        assert_eq!(s[1], c[1], "texel {i}: the mask");
        if c[1] == 0 {
            assert_eq!(s[0], page[p], "texel {i}: outside the mask");
            outside += usize::from(b[p] != page[p]);
        } else if is_star[p] {
            let (row, x) = (i - p % 320, p % 320);
            let fill = (1..320)
                .find_map(|d| {
                    let l = x.checked_sub(d).filter(|&l| !is_star[p - x + l]);
                    let r = Some(x + d).filter(|&r| r < 320 && !is_star[p - x + r]);
                    l.or(r)
                })
                .unwrap();
            assert_eq!(
                s[0],
                classic[2 * (row + fill)],
                "texel {i}: a star in the mask"
            );
            inside += 1;
        } else {
            assert_eq!(s[0], c[0], "texel {i}: inside the mask");
        }
    }
    eprintln!("{outside} star texels cleared outside the masks, {inside} inside");
    assert!(outside > 40 * 300 && inside > 4000, "{outside}, {inside}");
}

/// Smooth's star visibility: 1 for every star in frame 0 (the spark covers
/// none), on its texels and their neighbours, and 0 far from the stars; the
/// explosion dims some stars in its last frame (33 texels under half) and
/// leaves most shining through its dust (607), as the original draws them.
#[test]
fn star_visibility_is_what_each_frame_leaves_of_a_star() {
    let hoi = Panorama::decode().unwrap();
    let canvas = landscape::canvas::build(&hoi);
    let page = pam::pass::starless_page(&canvas);
    let vis = pam::pass::star_visibility(&canvas, &page);
    assert_eq!(vis.len(), timeline::FRAMES * anim::PIXELS);
    let mut near = vec![false; anim::PIXELS];
    let mut centres = Vec::new();
    for star in &canvas.smooth.stars {
        let mut any = false;
        for &(x, y) in &star.texels {
            let (x, y) = (usize::from(x), usize::from(y));
            if y < landscape::canvas::EXTEND || x < 320 {
                continue;
            }
            let (px, py) = (x - 320, y - landscape::canvas::EXTEND + 25);
            any = true;
            for ny in py.saturating_sub(1)..=(py + 1).min(199) {
                for nx in px.saturating_sub(1)..=(px + 1).min(319) {
                    near[ny * 320 + nx] = true;
                }
            }
            centres.push(py * 320 + px);
        }
        assert!(!any || !star.texels.is_empty());
    }
    let one = (255.0 / pam::pass::VISIBILITY_MAX).round() as u8;
    for i in 0..anim::PIXELS {
        assert_eq!(vis[i], if near[i] { one } else { 0 }, "frame 0 texel {i}");
    }
    let last = &vis[39 * anim::PIXELS..][..anim::PIXELS];
    let dimmed = centres.iter().filter(|&&i| last[i] < one / 2).count();
    let shining = centres.iter().filter(|&&i| last[i] >= one / 2).count();
    let lifted = centres.iter().filter(|&&i| last[i] > one).count();
    eprintln!(
        "frame 39: {dimmed} star texels dimmed under half, {shining} shining, {lifted} lifted"
    );
    assert!(dimmed >= 20 && shining >= 300, "{dimmed}, {shining}");
    for i in 0..anim::PIXELS {
        assert!(
            near[i] || last[i] == 0,
            "frame 39 texel {i} away from the stars"
        );
    }
}
