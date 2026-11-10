//! The three `Logo` effects: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use logos::Logo;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
/// A part's constructor.
type Make = fn(Style) -> Logo;

const MAKERS: [Make; 3] = [Logo::beglogo, Logo::jplogo, Logo::endlogo];

fn render(gpu: &Gpu, effect: &mut Logo, ticks: f64, w: u32, h: u32) -> Vec<u8> {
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
    let want = [("beglogo", 172.0), ("jplogo", 785.0), ("endlogo", 608.0)];
    for (make, (name, ticks)) in MAKERS.into_iter().zip(want) {
        for (style, _) in STYLES {
            let effect = make(style);
            assert_eq!(effect.style(), style);
            let effect: &dyn Effect<Gpu> = &effect;
            assert_eq!(effect.name(), name);
            assert!((effect.duration().ticks() - ticks).abs() < 1e-9, "{name}");
        }
    }
}

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_eq!(SAMPLES, 4);
    let cases: [(Make, f64); 2] = [(Logo::jplogo, 300.5), (Logo::endlogo, 560.5)];
    for (make, at) in cases {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let mut fresh = make(style);
                let direct = render(&gpu, &mut fresh, at, w, h);
                let mut used = make(style);
                for tick in [0.0, 100.0, 463.0, 784.0] {
                    render(&gpu, &mut used, tick, w, h);
                }
                let after = render(&gpu, &mut used, at, w, h);
                let name = fresh.name();
                assert!(
                    direct.chunks(4).any(|p| p[..3] != [0, 0, 0]),
                    "{name} {style:?} {w}x{h}"
                );
                assert!(direct == after, "{name} {style:?} {w}x{h}");
            }
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for make in MAKERS {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let mut effect = make(style);
                let duration = effect.duration().ticks();
                let last = render(&gpu, &mut effect, duration - 1.0 + 0.9, w, h);
                for tick in [duration, 10_000.0] {
                    let held = render(&gpu, &mut effect, tick, w, h);
                    let name = effect.name();
                    assert!(held == last, "{name} {style:?} {w}x{h} tick {tick}");
                }
            }
        }
    }
}

/// BEGLOGO 100 and JPLOGO 235 through `Effect::render` are the pass's own
/// golden frames.
#[test]
fn the_effects_draw_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let cases: [(Make, i64); 2] = [(Logo::beglogo, 100), (Logo::jplogo, 235)];
    for (make, tick) in cases {
        for (style, style_name) in STYLES {
            let mut effect = make(style);
            let (w, h) = SHAPES[0];
            let rgba = render(&gpu, &mut effect, tick as f64, w, h);
            let name = effect.name();
            golden::check(&format!("{name}-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
        }
    }
}

/// A classic draw between two smooth draws of the same tick (through one
/// pass, as the player's style switch does) leaves the smooth frame
/// byte-identical: the enhanced picture belongs to the fade, not the draw.
#[test]
fn a_classic_draw_between_smooth_draws_changes_nothing() {
    use logos::pass::LogoPass;
    use logos::picture;
    use logos::timeline::{Kind, Timeline};
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (320, 180);
    let frame = Framing {
        width: w,
        height: h,
    };
    for (kind, tick) in [(Kind::Beg, 100.5), (Kind::End, 560.5)] {
        let picture = match kind {
            Kind::Beg => picture::beglogo(),
            _ => picture::endlogo(),
        }
        .unwrap();
        let timeline = Timeline::new(kind, &picture);
        let mut pass = LogoPass::new(&gpu, kind, &picture);
        let mut draw = |style: Style, t: f64| {
            let state = timeline.at(t, style);
            render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
                pass.draw(&gpu, enc, target, &state, &frame, style)
            })
        };
        let first = draw(Style::Smooth, tick);
        draw(Style::Classic, tick);
        let second = draw(Style::Smooth, tick);
        assert!(first == second, "{kind:?}");
    }
}
