//! The whole `Alku` effect: driven through `Effect`, into a 4-sample target
//! as the player and export create it.

use alku::Alku;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, render_to_rgba_samples, require_adapter, srgb};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [Style; 2] = [Style::Smooth, Style::Classic];

fn render(gpu: &Gpu, effect: &mut Alku, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &Time::from_ticks(ticks), &frame)
    })
}

#[test]
fn the_effect_is_alku_and_lasts_5552_ticks() {
    let effect = Alku::new(Style::Smooth);
    assert_eq!(effect.style(), Style::Smooth);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "alku");
    assert!((effect.duration().ticks() - 5552.0).abs() < 1e-9);
}

/// Tick 4600 rendered cold equals tick 4600 rendered after other ticks: no
/// history (uniforms, the coverage target) carries between frames.
#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    for style in STYLES {
        for (w, h) in SHAPES {
            let mut fresh = Alku::new(style);
            let direct = render(&gpu, &mut fresh, 4600.0, w, h);
            let mut used = Alku::new(style);
            for tick in [0.0, 3550.0, 4599.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 4600.0, w, h);
            assert!(
                direct.chunks(4).any(|p| p[..3] != direct[..3]),
                "{style:?} {w}x{h}: a flat frame"
            );
            assert!(direct == after, "{style:?} {w}x{h}: frames differ");
        }
    }
}

/// From `END` (5549) the frame holds, through the part's end and past it.
/// The base is 5550, not 5549: `Time` stores seconds, and 5549 ticks come back
/// from `Time::from_ticks(5549.0).ticks()` a hair under 5549, which is
/// classic's tick 5548 (one pan pixel earlier). The golden suite checks 5549
/// itself, on exact ticks.
#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for style in STYLES {
        for (w, h) in SHAPES {
            let mut effect = Alku::new(style);
            let last = render(&gpu, &mut effect, 5550.0, w, h);
            for t in [5551.9, 5552.0, 9000.0] {
                let other = render(&gpu, &mut effect, t, w, h);
                assert!(last == other, "{style:?} {w}x{h} tick {t}: frames differ");
            }
        }
    }
}

/// Before the first card (tick 1135) the frame is black.
#[test]
fn the_opening_is_black() {
    let Some(gpu) = require_adapter() else { return };
    for style in STYLES {
        let mut effect = Alku::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 600.0, w, h);
        assert!(
            rgba.chunks(4).all(|p| p[..3] == [0, 0, 0]),
            "{style:?}: not black"
        );
    }
}

/// The sky at viewing distance (review round 3, stars): `rgba` (`w` × `h`)
/// boxed down 4× in linear light, then over its top `sky` rows: the pixels
/// whose brightest channel (8-bit) is more than 10/255 over the darkest of
/// their 7 × 7 neighbourhood (a star on the sky), and the mean linear
/// luminance.
fn sky_at_a_distance(rgba: &[u8], w: u32, h: u32, sky: u32) -> (usize, f64) {
    let (sw, sh) = ((w / 4) as usize, (h / 4) as usize);
    let mut small = vec![[0.0f64; 3]; sw * sh];
    for y in 0..sh * 4 {
        for x in 0..sw * 4 {
            let p = &rgba[(y * w as usize + x) * 4..][..3];
            let cell = &mut small[(y / 4) * sw + x / 4];
            for k in 0..3 {
                cell[k] += f64::from(srgb::decode(f32::from(p[k]) / 255.0)) / 16.0;
            }
        }
    }
    let level = |c: &[f64; 3]| {
        c.iter()
            .map(|&v| (255.0 * srgb::encode(v as f32)).round() as i32)
            .max()
            .unwrap()
    };
    let levels: Vec<i32> = small.iter().map(level).collect();
    let rows = (sky / 4) as usize;
    let mut lit = 0;
    let mut light = 0.0;
    for y in 0..rows {
        for x in 0..sw {
            let c = &small[y * sw + x];
            light += 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            let floor = (y.saturating_sub(3)..(y + 4).min(sh))
                .flat_map(|yy| (x.saturating_sub(3)..(x + 4).min(sw)).map(move |xx| (xx, yy)))
                .map(|(xx, yy)| levels[yy * sw + xx])
                .min()
                .unwrap();
            if levels[y * sw + x] - floor > 10 {
                lit += 1;
            }
        }
    }
    (lit, light / (rows * sw) as f64)
}

/// Review round 3 (stars): at viewing distance smooth's sky is as rich a star
/// field as the picture's own block stars (classic): at 45 s, 1920 × 1080
/// boxed down 4×, smooth lights 60–130% as many sky pixels over the sky as
/// classic and carries at least 40% of its light (75% and 46% on Dozen). The
/// first batch of points (2.8 px at 4K, the source colour) lit about 10% and
/// carried about 10%. (9:16 has no classic sky to compare with: classic
/// letterboxes its picture there.)
#[test]
fn the_sky_is_a_rich_star_field_at_a_distance() {
    let Some(gpu) = require_adapter() else { return };
    let tick = 45.0 * srr_core::TICK_HZ;
    {
        let (w, h, sky) = (1920u32, 1080u32, 640u32);
        let smooth = render(&gpu, &mut Alku::new(Style::Smooth), tick, w, h);
        let classic = render(&gpu, &mut Alku::new(Style::Classic), tick, w, h);
        let (s_lit, s_light) = sky_at_a_distance(&smooth, w, h, sky);
        let (c_lit, c_light) = sky_at_a_distance(&classic, w, h, sky);
        let lit = s_lit as f64 / c_lit as f64;
        let light = s_light / c_light;
        eprintln!(
            "{w}x{h}: lit {s_lit} against classic's {c_lit} ({lit:.3}), light {s_light:.6} \
             against {c_light:.6} ({light:.3})"
        );
        assert!(c_lit > 1000, "{w}x{h}: classic lights only {c_lit}");
        assert!((0.6..=1.3).contains(&lit), "{w}x{h}: lit {lit}");
        assert!(light >= 0.4, "{w}x{h}: light {light}");
    }
}
