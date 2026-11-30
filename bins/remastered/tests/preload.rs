//! The live player's preload (spec `2026-11-29-demo-sequence-design.md` §6.3): a part made ready
//! on the worker, warm-up render included, renders exactly as a part made the plain way.

use std::sync::Arc;
use std::time::Duration;

use remastered::preload::{Preloader, Request};
use remastered::registry::EFFECTS;
use srr_core::{Framing, Style, Time};
use srr_gpu::{Gpu, Readback, RgbaOut, SAMPLES, Target, require_adapter};

const SIZE: (u32, u32) = (192, 108);

fn read(gpu: &Gpu, target: &Target) -> Vec<u8> {
    let out = RgbaOut::new(gpu, SIZE.0, SIZE.1);
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    out.tonemap(gpu, &mut enc, target);
    let mut ring = Readback::new(gpu, SIZE.0, SIZE.1);
    ring.submit(gpu, enc, out.texture(), 0);
    ring.next_ready(gpu, true).expect("a frame").1
}

/// Every part in both styles: made ready on the worker (warmed up at its tick 0, into the target
/// the part before it rendered into, as a run passes its targets on), then rendered at its tick
/// 0 and at a later time, equals a fresh part prepared and rendered into a fresh target at those
/// times, byte for byte.
#[test]
fn a_preloaded_part_renders_as_a_fresh_one() {
    let Some(gpu) = require_adapter() else { return };
    let gpu = Arc::new(gpu);
    let preloader = Preloader::new(gpu.clone()).unwrap();
    let framing = Framing {
        width: SIZE.0,
        height: SIZE.1,
    };
    let mut spare: Option<Target> = None;
    for style in [Style::Smooth, Style::Classic] {
        for (segment, entry) in EFFECTS.iter().enumerate() {
            let later = Time {
                seconds: (entry.make)(style).duration().seconds * 0.37,
            };
            let times = [Time { seconds: 0.0 }, later];
            let mut fresh = (entry.make)(style);
            fresh.prepare(&gpu, &framing);
            let target = Target::new(&gpu, SIZE.0, SIZE.1, SAMPLES);
            let want: Vec<Vec<u8>> = times
                .iter()
                .map(|t| {
                    fresh.render(&gpu, &target, t, &framing);
                    read(&gpu, &target)
                })
                .collect();
            preloader.request(Request {
                run: 7,
                segment,
                entry,
                style,
                size: SIZE,
                first: times[0],
                spare: spare.take(),
            });
            let mut ready = preloader
                .wait(Duration::from_secs(120))
                .expect("the worker answers");
            assert_eq!((ready.run, ready.segment), (7, segment));
            assert_eq!((ready.target.width(), ready.target.height()), SIZE);
            for (t, want) in times.iter().zip(&want) {
                ready.effect.render(&gpu, &ready.target, t, &framing);
                let got = read(&gpu, &ready.target);
                assert!(
                    got == *want,
                    "{} {style:?} at {:.3} s: the preloaded part differs",
                    entry.name,
                    t.seconds
                );
            }
            preloader.discard(ready.effect);
            spare = Some(ready.target);
        }
    }
}

/// A worker that never answers fails a test instead of hanging it.
#[test]
fn waiting_on_a_silent_worker_times_out() {
    let Some(gpu) = require_adapter() else { return };
    let preloader = Preloader::new(Arc::new(gpu)).unwrap();
    assert!(preloader.wait(Duration::from_millis(50)).is_none());
}

/// The numbers the preload is designed on (spec §6.3): for every boundary of the run at 4K, the
/// part on screen renders a frame every 1/120 s (each frame waited for on the GPU) while the
/// next is made ready on the worker, then the next is swapped in and renders its first frames.
/// Prints, per boundary, the median frame before, the longest frame while the worker worked, and
/// the longest of the three frames from the swap on. Run with `cargo test --release -p
/// remastered --test preload -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement, not a check: prints frame times across every boundary at 4K"]
fn print_frame_times_across_the_boundaries() {
    use remastered::sequence::RUN;
    use srr_core::tick_seconds;
    use std::time::Instant;
    let Some(gpu) = require_adapter() else { return };
    let gpu = Arc::new(gpu);
    let preloader = Preloader::new(gpu.clone()).unwrap();
    let size = (3840, 2160);
    let framing = Framing {
        width: size.0,
        height: size.1,
    };
    let style = match std::env::var("SRR_STYLE").as_deref() {
        Ok("classic") => Style::Classic,
        _ => Style::Smooth,
    };
    let find = |name| remastered::registry::find(name).unwrap();
    let frame = Duration::from_secs_f64(1.0 / 120.0);
    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    let request = |segment: usize, spare| Request {
        run: 1,
        segment,
        entry: find(RUN[segment].name),
        style,
        size,
        first: Time { seconds: 0.0 },
        spare,
    };
    let (mut effect, mut target) = remastered::preload::make_ready(&gpu, request(0, None));
    let mut spare = Some(Target::new(&gpu, size.0, size.1, SAMPLES));
    for k in 0..RUN.len() - 1 {
        // The current part plays near its end while the next is made ready.
        let end = tick_seconds(RUN[k].ticks).next_down();
        // Half a second with nothing else going on, for comparison.
        let mut idle = Duration::ZERO;
        let mut next_at = Instant::now();
        for i in 0..60u32 {
            let t = Time {
                seconds: (end - 2.5 + f64::from(i) / 120.0).clamp(0.0, end),
            };
            let f0 = Instant::now();
            effect.render(&gpu, &target, &t, &framing);
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            idle = idle.max(f0.elapsed());
            next_at += frame;
            if let Some(wait) = next_at.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
        }
        preloader.request(request(k + 1, spare.take()));
        let mut times = Vec::new();
        let mut busy_cpu = Duration::ZERO;
        let mut ready = None;
        let mut next_at = Instant::now();
        let mut i = 0u32;
        // At least half a second of frames, and on until the worker is done.
        while ready.is_none() || i < 60 {
            let t = Time {
                seconds: (end - 2.0 + f64::from(i) / 120.0).clamp(0.0, end),
            };
            let f0 = Instant::now();
            effect.render(&gpu, &target, &t, &framing);
            let cpu = f0.elapsed();
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            if ready.is_none() {
                busy_cpu = busy_cpu.max(cpu);
            }
            times.push((f0.elapsed(), ready.is_none()));
            if ready.is_none() {
                ready = preloader.try_take();
            }
            i += 1;
            next_at += frame;
            if let Some(wait) = next_at.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
        }
        let ready = ready.unwrap();
        let mut steady: Vec<Duration> = times.iter().map(|&(d, _)| d).collect();
        steady.sort();
        let median = steady[steady.len() / 2];
        let during = times
            .iter()
            .filter(|&&(_, busy)| busy)
            .map(|&(d, _)| d)
            .max()
            .unwrap_or_default();
        // The swap: no allocation, no prepare; the old part goes to the worker.
        let s0 = Instant::now();
        preloader.discard(std::mem::replace(&mut effect, ready.effect));
        spare = Some(std::mem::replace(&mut target, ready.target));
        let mut first = Vec::new();
        for j in 0..3 {
            let t = Time {
                seconds: f64::from(j) / 120.0,
            };
            let f0 = if j == 0 { s0 } else { Instant::now() };
            effect.render(&gpu, &target, &t, &framing);
            let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
            first.push(f0.elapsed());
        }
        let after = first.iter().max().copied().unwrap_or_default();
        eprintln!(
            "{style:?} {:>8} -> {:<8} made ready in {:6.0} ms; frames: median before {:5.1} ms, \
             longest idle {:5.1} ms, while preparing {:5.1} ms (render call {:5.1}), of the first three after {:5.1} ms \
             {:?}",
            RUN[k].name,
            RUN[k + 1].name,
            ms(ready.took),
            ms(median),
            ms(idle),
            ms(during),
            ms(busy_cpu),
            ms(after),
            first
                .iter()
                .map(|&d| (ms(d) * 10.0).round() / 10.0)
                .collect::<Vec<_>>()
        );
    }
}
