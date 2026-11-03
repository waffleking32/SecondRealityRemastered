//! The whole `Rayscrl` effect: driven through `Effect`, into a 4-sample
//! target as the player and export create it.

use rayscrl::Rayscrl;
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn render(gpu: &Gpu, effect: &mut Rayscrl, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    effect.prepare(gpu, &frame);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |_, target| {
        effect.render(gpu, target, &Time::from_ticks(ticks), &frame)
    })
}

fn is_black(p: &[u8]) -> bool {
    p[..3] == [0, 0, 0]
}

#[test]
fn the_effect_is_rayscrl_and_lasts_2053_ticks() {
    let effect = Rayscrl::new(Style::Classic);
    assert_eq!(effect.style(), Style::Classic);
    let effect: &dyn Effect<Gpu> = &effect;
    assert_eq!(effect.name(), "rayscrl");
    assert!((effect.duration().ticks() - 2053.0).abs() < 1e-9);
    assert_eq!(rayscrl::DURATION_TICKS, 2053.0);
}

#[test]
fn rendering_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_eq!(SAMPLES, 4);
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let mut fresh = Rayscrl::new(style);
            let direct = render(&gpu, &mut fresh, 1500.5, w, h);
            let mut used = Rayscrl::new(style);
            // Classic's grid is built for the other shape first, so the
            // second render rebuilds it.
            let (ow, oh) = (h, w);
            render(&gpu, &mut used, 0.0, ow, oh);
            for tick in [0.0, 300.0, 900.0, 2000.0] {
                render(&gpu, &mut used, tick, w, h);
            }
            let after = render(&gpu, &mut used, 1500.5, w, h);
            assert!(direct.chunks(4).any(|p| !is_black(p)), "{style:?} {w}x{h}");
            assert!(direct == after, "{style:?} {w}x{h}");
        }
    }
}

#[test]
fn after_the_end_the_last_frame_holds() {
    let Some(gpu) = require_adapter() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let mut effect = Rayscrl::new(style);
            let last = render(&gpu, &mut effect, 2052.0, w, h);
            // Black, as `black_frames` checks it: every channel at most 1.
            let brightest = last.chunks(4).flat_map(|p| p[..3].to_vec()).max();
            assert!(brightest <= Some(1), "{style:?} {w}x{h}: {brightest:?}");
            for tick in [2053.0, 3000.0] {
                let held = render(&gpu, &mut effect, tick, w, h);
                assert!(held == last, "{style:?} {w}x{h} tick {tick}");
            }
        }
    }
}

/// Tick 1000 through `Effect::render` is the pass's own golden frame.
#[test]
fn the_effect_draws_the_pass_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for (style, style_name) in STYLES {
        let mut effect = Rayscrl::new(style);
        let (w, h) = SHAPES[0];
        let rgba = render(&gpu, &mut effect, 1000.0, w, h);
        golden::check(&format!("rayscrl-1000-{style_name}-{w}x{h}"), w, h, &rgba);
    }
}
