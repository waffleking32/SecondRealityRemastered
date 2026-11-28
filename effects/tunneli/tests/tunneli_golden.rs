//! Golden frames of the TUNNELI dot pass (spec §4.5, §5): ticks 60 (forming),
//! 300 (full), 700 (bent, mouth low right) and 1000 (emptying), in both
//! styles, landscape and portrait, rendered through `TunneliPass` into a
//! 4-sample target, as the player and export create it (the pass draws
//! single-sample into its resolved `view`).

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};
use tunneli::chain::Ramp;
use tunneli::dots::{Dot, HEIGHT, WIDTH, classic_raster, dots, smooth_gain};
use tunneli::pass::TunneliPass;
use tunneli::rings::{Ring, rings_at};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn draw(gpu: &Gpu, pass: &TunneliPass, dots: &[Dot], style: Style, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, dots, &frame, style)
    })
}

fn render(gpu: &Gpu, pass: &TunneliPass, tick: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
    let d = dots(&rings_at(tick, style), tick, style);
    draw(gpu, pass, &d, style, w, h)
}

fn is_black(p: &[u8]) -> bool {
    p[..3] == [0, 0, 0]
}

#[test]
fn tunneli_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    for tick in [60, 300, 700, 1000] {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &pass, tick as f64, style, w, h);
                golden::check(&format!("tunneli-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

/// Smooth at 4:3, the original's own display shape (review round 5): blessed
/// before the portrait framing changed, so that change provably leaves the
/// 4:3 frame alone.
#[test]
fn smooth_4_3_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    let (w, h) = (320, 240);
    for tick in [300, 700] {
        let rgba = render(&gpu, &pass, tick as f64, Style::Smooth, w, h);
        golden::check(&format!("tunneli-{tick}-smooth-{w}x{h}"), w, h, &rgba);
    }
}

#[test]
fn the_frame_is_black_before_and_after() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    for tick in [10.0, 1055.0, 1100.0] {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &pass, tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(is_black),
                    "{tick} {style:?} {w}x{h}: not black"
                );
            }
        }
    }
}

/// At 4:3 each original cell is exactly 5 × 6 output pixels: its centre and
/// its four corner pixels are lit exactly where the CPU raster is, with its
/// grey, and are black where it is not.
#[test]
fn classic_at_4_3_is_the_ports_grid() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    let (w, h) = (1600, 1200);
    let rgba = render(&gpu, &pass, 300.0, Style::Classic, w, h);
    let raster = classic_raster(300.0);
    let mut lit = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let grey = raster[y * WIDTH + x];
            if grey != 0 {
                lit += 1;
            }
            let want = (255.0 * srgb::encode(srgb::decode(f32::from(grey) / 63.0))).round();
            for (px, py) in [
                (5 * x + 2, 6 * y + 3),
                (5 * x, 6 * y),
                (5 * x + 4, 6 * y),
                (5 * x, 6 * y + 5),
                (5 * x + 4, 6 * y + 5),
            ] {
                let at = (py * w as usize + px) * 4;
                let p = &rgba[at..at + 4];
                if grey == 0 {
                    assert!(
                        is_black(p),
                        "({x}, {y}) pixel ({px}, {py}) is lit: {:?}",
                        &p[..3]
                    );
                    continue;
                }
                assert!(
                    (f32::from(p[0]) - want).abs() <= 1.0,
                    "({x}, {y}) pixel ({px}, {py}) grey {grey}: red {} not {want}",
                    p[0]
                );
            }
        }
    }
    assert_eq!(lit, 3_924);
}

/// A smooth dot's alpha is its opacity (ruling T3): a black dot at alpha ½
/// over a white one leaves the centre at linear ½, not black.
#[test]
fn a_smooth_dots_alpha_is_its_opacity() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    let (w, h) = (320, 240);
    let at = |x: f32, y: f32, grey: f32, alpha: f32| Dot {
        x,
        y,
        size: 20.0,
        grey,
        alpha,
        gain: 1.0,
    };
    let rgba = draw(
        &gpu,
        &pass,
        &[at(160.0, 120.0, 63.0, 1.0), at(160.0, 120.0, 0.0, 0.5)],
        Style::Smooth,
        w,
        h,
    );
    let p = &rgba[(120 * w as usize + 160) * 4..][..4];
    let want = (255.0 * srgb::encode(0.5)).round();
    assert!(
        (f32::from(p[0]) - want).abs() <= 1.0,
        "red {} not {want}",
        p[0]
    );
    let rgba = draw(
        &gpu,
        &pass,
        &[at(160.0, 120.0, 63.0, 0.0)],
        Style::Smooth,
        w,
        h,
    );
    assert!(rgba.chunks(4).all(is_black), "an alpha-0 dot drew");
}

/// A smooth dot's gain multiplies its linear light, not its grey value or
/// its opacity; classic ignores it.
#[test]
fn a_smooth_dots_gain_multiplies_its_light() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    let (w, h) = (320, 240);
    let centre = |dots: &[Dot], style| {
        let rgba = draw(&gpu, &pass, dots, style, w, h);
        f32::from(rgba[(120 * w as usize + 160) * 4])
    };
    // Pixel (160, 120) is centred on (160.5, 120.5), inside classic's cell.
    let at = |grey: f32, gain: f32| Dot {
        x: 160.5,
        y: 120.5,
        size: 20.0,
        grey,
        alpha: 1.0,
        gain,
    };
    let plain = srgb::decode(20.0 / 63.0);
    for gain in [1.0, 2.0, 3.5] {
        let want = (255.0 * srgb::encode(gain * plain)).round();
        let got = centre(&[at(20.0, gain)], Style::Smooth);
        assert!((got - want).abs() <= 1.0, "gain {gain}: {got} not {want}");
        // It is opaque still: nothing of a white dot behind it shows.
        let got = centre(&[at(63.0, 1.0), at(20.0, gain)], Style::Smooth);
        assert!((got - want).abs() <= 1.0, "gain {gain} over white: {got}");
    }
    let want = (255.0 * srgb::encode(plain)).round();
    let got = centre(&[at(20.0, 3.5)], Style::Classic);
    assert!((got - want).abs() <= 1.0, "classic: {got} not {want}");
}

/// A classic cell is widened to at least one output pixel: at 160×90
/// (0.375 output pixels per unit) a single dot lights a pixel wherever it is.
#[test]
fn a_classic_cell_is_at_least_one_pixel() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    for delta in [0.0, 0.13, 0.29, 0.41] {
        let dot = Dot {
            x: 160.5 + delta,
            y: 120.6 + delta,
            size: 1.0,
            grey: 63.0,
            alpha: 1.0,
            gain: 1.0,
        };
        let rgba = draw(&gpu, &pass, &[dot], Style::Classic, 160, 90);
        let lit = rgba.chunks(4).filter(|p| !is_black(p)).count();
        assert!(lit >= 1, "δ {delta}: no pixel lit");
    }
}

/// Each pixel's red channel in linear light.
fn linear(rgba: &[u8]) -> Vec<f64> {
    rgba.chunks(4)
        .map(|p| f64::from(srgb::decode(f32::from(p[0]) / 255.0)))
        .collect()
}

/// The pass's coverage ramp is one output pixel wide, so a dot of radius R
/// output pixels carries the light of an area π(R² + 1/12), not πR².
const RAMP_EXCESS: f64 = 1.0 / 12.0;

/// Smooth's dots are fine points (review round 3): measured in the frame at
/// 5 output pixels per unit, the dots of a ring at the far end are 3.0 pixels
/// across, in the middle 3.7 and at d = 15 (the nearest ring 4:3 shows whole)
/// 4.9, where the original's pixel is 5 × 6.
#[test]
fn smooth_dots_measure_as_fine_points() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    let (w, h) = (1600, 1200);
    let px_per_unit = 5.0;
    for (depth, want_px) in [(80.0, 3.0), (40.0, 3.715), (15.0, 4.860)] {
        let ring = Ring {
            record: 0,
            depth,
            offset: [0.0, 0.0],
            ramp: Ramp::Bright,
            grey: 20.0,
            alpha: 1.0,
        };
        let d = dots(std::slice::from_ref(&ring), 0.0, Style::Smooth);
        assert_eq!(d.len(), 64);
        assert!(
            d.iter()
                .all(|dot| dot.x > 2.0 && dot.x < 318.0 && dot.y > 2.0 && dot.y < 238.0),
            "d {depth}: a dot is off the 4:3 frame"
        );
        let light: f64 = linear(&draw(&gpu, &pass, &d, Style::Smooth, w, h))
            .iter()
            .sum();
        // The far dots are brightened by the area they lost (`smooth_gain`).
        let gain = smooth_gain(depth);
        assert!(d.iter().all(|dot| dot.gain == gain as f32));
        let colour = f64::from(srgb::decode(20.0 / 63.0)) * gain;
        assert!(colour < 1.0, "d {depth}: the measurement would clip");
        let area_px = light / (64.0 * colour);
        let diameter_px = 2.0 * (area_px / std::f64::consts::PI - RAMP_EXCESS).sqrt();
        assert!(
            (diameter_px - want_px).abs() < 0.05 * want_px,
            "d {depth}: {diameter_px} px, not {want_px} ({} units)",
            diameter_px / px_per_unit
        );
    }
}

/// A smooth dot narrower than the floor of 1.5 output pixels is drawn 1.5
/// pixels across with its light scaled by the area ratio: it keeps its light,
/// not its size, wherever it sits within the pixel grid.
#[test]
fn a_smooth_dot_under_the_floor_keeps_its_light_not_its_size() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    // One output pixel a unit; pixel (160, 120) is centred on (160.5, 120.5).
    let (w, h) = (320usize, 240usize);
    let shot = |x: f32, y: f32, size: f32| {
        let dot = Dot {
            x,
            y,
            size,
            grey: 63.0,
            alpha: 1.0,
            gain: 1.0,
        };
        linear(&draw(
            &gpu,
            &pass,
            &[dot],
            Style::Smooth,
            w as u32,
            h as u32,
        ))
    };
    for size in [0.25f32, 0.5, 1.0] {
        let l = shot(160.5, 120.5, size);
        let at = |dx: i64, dy: i64| l[((120 + dy) * w as i64 + 160 + dx) as usize];
        // The centre is fully covered: the area ratio alone.
        let want = f64::from(size / 1.5).powi(2);
        assert!(
            (at(0, 0) - want).abs() < 0.03 * want,
            "size {size}: centre {} not {want}",
            at(0, 0)
        );
        // A radius of 0.75 pixels covers a quarter of the pixel centres one
        // pixel away, and nothing farther.
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let share = at(dx, dy) / at(0, 0);
            assert!(
                (share - 0.25).abs() < 0.025,
                "size {size} ({dx}, {dy}): {share}"
            );
        }
        let lit = l.iter().filter(|&&v| v > 0.0).count();
        assert_eq!(lit, 5, "size {size}");
    }
    for size in [0.25f32, 0.5, 1.0, 1.5] {
        let area = std::f64::consts::PI * f64::from(size / 2.0).powi(2);
        for (dx, dy) in [
            (0.0, 0.0),
            (0.5, 0.0),
            (0.5, 0.5),
            (0.13, 0.41),
            (0.77, 0.29),
        ] {
            let l = shot(160.5 + dx, 120.5 + dy, size);
            let lit = l.iter().filter(|&&v| v > 0.0).count();
            assert!((1..=9).contains(&lit), "size {size} δ ({dx}, {dy}): {lit}");
            // The 1.5-pixel disc with a one-pixel ramp carries 1.13 to 1.23
            // times a hard disc's light, by where it sits.
            let ratio = l.iter().sum::<f64>() / area;
            assert!(
                (1.05..1.3).contains(&ratio),
                "size {size} δ ({dx}, {dy}): light {ratio} of the disc's"
            );
        }
    }
}

/// The dots are finer than the original's pixels: the full tunnel lights
/// fewer output pixels than classic does (about 0.63 of them at 0.6 units;
/// the old 1.2-unit discs lit 1.85 times classic's).
#[test]
fn smooth_lights_fewer_pixels_than_classic() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    let (w, h) = (1600, 1200);
    let lit = |style| {
        render(&gpu, &pass, 300.0, style, w, h)
            .chunks(4)
            .filter(|p| !is_black(p))
            .count()
    };
    let (smooth, classic) = (lit(Style::Smooth), lit(Style::Classic));
    assert!(
        4 * smooth < 3 * classic,
        "smooth {smooth}, classic {classic} lit pixels"
    );
}

/// Smaller dots, the same tunnel (review round 3, second pass): the points
/// are finer than the original's pixels but together they give about as much
/// light as classic's blocks, so the far wall and the outer rings stay as
/// visible as the original's. Measured over the whole frame in linear light
/// at three moments of the flight.
#[test]
fn smooth_keeps_about_classics_light() {
    let Some(gpu) = require_adapter() else { return };
    let pass = TunneliPass::new(&gpu);
    let (w, h) = (1600, 1200);
    for tick in [300.0, 490.0, 800.0] {
        let light = |style| -> f64 { linear(&render(&gpu, &pass, tick, style, w, h)).iter().sum() };
        let (smooth, classic) = (light(Style::Smooth), light(Style::Classic));
        let ratio = smooth / classic;
        assert!(
            (0.7..1.3).contains(&ratio),
            "tick {tick}: smooth has {ratio} of classic's light"
        );
    }
}
