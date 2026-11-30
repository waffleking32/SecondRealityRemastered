//! The live player's preload (spec `2026-11-29-demo-sequence-design.md` §6.3): a part made ready
//! on the worker, warm-up render included, renders exactly as a part made the plain way.

use std::sync::Arc;
use std::time::Duration;

use remastered::preload::{Preloader, Request};
use remastered::registry::{EFFECTS, EffectEntry};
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
    let framing = Framing::new(SIZE.0, SIZE.1);
    let mut spare: Option<Target> = None;
    for style in Style::ALL {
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

/// A worker that died (a panic in an effect) is reported, so a run does not hold its last frame
/// for good while the music plays on.
#[test]
fn a_dead_worker_is_reported() {
    let Some(gpu) = require_adapter() else { return };
    static BROKEN: EffectEntry = EffectEntry {
        name: "broken",
        title: "BROKEN",
        music: srr_music::ALKU_START,
        in_run: false,
        make: |_| panic!("this effect cannot be made"),
    };
    let preloader = Preloader::new(Arc::new(gpu)).unwrap();
    preloader.request(Request {
        run: 1,
        segment: 0,
        entry: &BROKEN,
        style: Style::Smooth,
        size: SIZE,
        first: Time { seconds: 0.0 },
        spare: None,
    });
    // Returns as soon as the dead worker's channel closes.
    assert!(preloader.wait(Duration::from_secs(120)).is_none());
    assert!(preloader.try_take().is_err());
}
