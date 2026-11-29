//! How long each part takes to make and prepare, and to render its first frames, at 4K: the
//! numbers the live player's preload is designed on (spec `2026-11-29-demo-sequence-design.md`
//! §6). Run with `cargo test --release -p remastered --test prepare_times -- --ignored
//! --nocapture`.

use std::time::Instant;

use remastered::registry::EFFECTS;
use srr_core::{Framing, Style, Time};
use srr_gpu::{SAMPLES, Target, require_adapter};

#[test]
#[ignore = "a measurement, not a check: prints each part's make, prepare and first renders"]
fn print_make_and_prepare_times() {
    let Some(gpu) = require_adapter() else { return };
    let framing = Framing {
        width: 3840,
        height: 2160,
    };
    let target = Target::new(&gpu, framing.width, framing.height, SAMPLES);
    let wait = || {
        let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    };
    for style in [Style::Smooth, Style::Classic] {
        for e in EFFECTS {
            let t0 = Instant::now();
            let mut effect = (e.make)(style);
            let t1 = Instant::now();
            effect.prepare(&gpu, &framing);
            let t1b = Instant::now();
            wait();
            let t2 = Instant::now();
            let mut renders = Vec::new();
            for i in 0..4 {
                let r = Instant::now();
                let t = Time {
                    seconds: i as f64 / 120.0,
                };
                effect.render(&gpu, &target, &t, &framing);
                let cpu = r.elapsed().as_secs_f64() * 1e3;
                wait();
                renders.push((cpu, r.elapsed().as_secs_f64() * 1e3));
            }
            let d = Instant::now();
            drop(effect);
            wait();
            let dropped = d.elapsed().as_secs_f64() * 1e3;
            let r1 = |v: f64| (v * 10.0).round() / 10.0;
            let renders: Vec<_> = renders.iter().map(|&(c, t)| (r1(c), r1(t))).collect();
            eprintln!(
                "{style:?} {:<9} make {:5.1} ms  prepare {:7.1} ms (cpu {:7.1})  \
                 renders (cpu, total) {renders:?} ms  drop {dropped:.1} ms",
                e.name,
                (t1 - t0).as_secs_f64() * 1e3,
                (t2 - t1).as_secs_f64() * 1e3,
                (t1b - t1).as_secs_f64() * 1e3,
            );
        }
    }
}
