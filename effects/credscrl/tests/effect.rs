//! The `Cred` and `Endscrl` effects: driven through `Effect`, into a 4-sample target as the
//! player and export create it.

use credscrl::{Cred, Endscrl};
use srr_core::{Effect, Framing, Style, TICK_HZ, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn make(name: &str, style: Style) -> Box<dyn Effect<Gpu>> {
    match name {
        "cred" => Box::new(Cred::new(style)),
        "endscrl" => Box::new(Endscrl::new(style)),
        _ => unreachable!("{name}"),
    }
}

fn render(gpu: &Gpu, effect: &mut dyn Effect<Gpu>, ticks: f64, w: u32, h: u32) -> Vec<u8> {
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
fn the_effects_are_named_and_timed() {
    for (style, _) in STYLES {
        assert_eq!(Cred::new(style).style(), style);
        assert_eq!(Endscrl::new(style).style(), style);
        for (name, ticks) in [("cred", 7623.0), ("endscrl", 23052.0)] {
            let effect = make(name, style);
            assert_eq!(effect.name(), name);
            assert!((effect.duration().ticks() - ticks).abs() < 1e-9, "{name}");
            let seconds = ticks / TICK_HZ;
            assert!((effect.duration().seconds - seconds).abs() < 1e-9, "{name}");
        }
    }
}

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_eq!(SAMPLES, 4);
    let cases = [
        ("cred", 3300.5, [0.0, 200.0, 7000.0]),
        ("endscrl", 5000.5, [0.0, 22000.0, 100.0]),
    ];
    for (name, at, before) in cases {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let mut fresh = make(name, style);
                let direct = render(&gpu, fresh.as_mut(), at, w, h);
                let mut used = make(name, style);
                for tick in before {
                    render(&gpu, used.as_mut(), tick, w, h);
                }
                let after = render(&gpu, used.as_mut(), at, w, h);
                assert!(
                    direct.chunks(4).any(|p| p[..3] != [0, 0, 0]),
                    "{name} {style:?} {w}x{h} is black"
                );
                assert!(direct == after, "{name} {style:?} {w}x{h}");
            }
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for name in ["cred", "endscrl"] {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let mut effect = make(name, style);
                let duration = effect.duration().ticks();
                let last = render(&gpu, effect.as_mut(), duration - 0.1, w, h);
                assert!(
                    last.chunks(4).all(|p| p[..3] == [0, 0, 0]),
                    "{name} {style:?} {w}x{h}: the last frame is not black"
                );
                for tick in [duration, 100_000.0] {
                    let held = render(&gpu, effect.as_mut(), tick, w, h);
                    assert!(held == last, "{name} {style:?} {w}x{h} tick {tick}");
                }
            }
        }
    }
}

/// CRED 200 and ENDSCRL 1000 through `Effect::render` are the passes' own golden frames.
#[test]
fn the_effects_draw_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (name, tick) in [("cred", 200), ("endscrl", 1000)] {
        for (style, style_name) in STYLES {
            let mut effect = make(name, style);
            let (w, h) = SHAPES[0];
            let rgba = render(&gpu, effect.as_mut(), f64::from(tick), w, h);
            golden::check(&format!("{name}-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
        }
    }
}
