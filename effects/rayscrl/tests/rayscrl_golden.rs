//! Golden frames of the RAYSCRL passes (spec §4.8, §5): ticks 20 (the
//! fade-in), 500 (the hold), 1000 (the flame), 1500 (the sword) and 2010 (the
//! fade-out), in both styles, landscape and portrait, rendered through
//! `RayscrlPass` into a 4-sample target as the player and export create it
//! (the passes draw single-sample into the resolved `view`). Smooth's 1500 is
//! at 1500.5, between whole ticks.
//!
//! Also the golden-free checks: black frames, classic's cells against the
//! CPU closed form, and smooth against the CPU scene model.

use rayscrl::classic;
use rayscrl::data::{STRIP_ROWS, STRIP_WIDTH};
use rayscrl::pass::RayscrlPass;
use rayscrl::scene::{CAM_L, Path, camera_ray, shade, strip_path};
use rayscrl::smooth;
use rayscrl::timeline::Timeline;
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
const TICKS: [i64; 5] = [20, 500, 1000, 1500, 2010];

/// The golden's tick: smooth's 1500 at 1500.5, between whole ticks.
fn golden_tick(tick: i64, style: Style) -> (f64, String) {
    match (tick, style) {
        (1500, Style::Smooth) => (1500.5, "1500.5".into()),
        _ => (tick as f64, tick.to_string()),
    }
}

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

struct Rig {
    gpu: Gpu,
    timeline: Timeline,
    pass: RayscrlPass,
}

impl Rig {
    fn new() -> Option<Rig> {
        let gpu = require_adapter()?;
        let timeline = Timeline::new().expect("timeline");
        let pass = RayscrlPass::new(&gpu, &timeline);
        Some(Rig {
            gpu,
            timeline,
            pass,
        })
    }

    fn render(&mut self, tick: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
        let frame = framing(w, h);
        let state = self.timeline.at(tick, style);
        let (gpu, pass) = (&self.gpu, &mut self.pass);
        render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(gpu, enc, target, &state, &frame, style)
        })
    }
}

/// A 6-bit display value through decode and encode, as the tonemap writes it.
fn byte(v: u8) -> f32 {
    (255.0 * srgb::encode(srgb::decode(f32::from(v) / 63.0))).round()
}

fn pixel(rgba: &[u8], w: u32, x: usize, y: usize) -> [u8; 3] {
    let at = (y * w as usize + x) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

#[test]
fn rayscrl_frames_match_their_goldens() {
    let Some(mut rig) = Rig::new() else { return };
    for tick in TICKS {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let (t, name) = golden_tick(tick, style);
                let rgba = rig.render(t, style, w, h);
                golden::check(&format!("rayscrl-{name}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn black_frames() {
    let Some(mut rig) = Rig::new() else { return };
    for tick in [0.0, 6.0, 8.0, 2052.0, 2100.0] {
        for (style, name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = rig.render(tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(|p| p[..3].iter().all(|&v| v <= 1)),
                    "{tick} {name} {w}x{h}: not black"
                );
            }
        }
    }
}

/// The longest run of output rows in which every pixel is below 4/255 in
/// every channel, as a share of the height.
fn longest_black_band(rgba: &[u8], w: u32, h: u32) -> f64 {
    let (mut run, mut longest) = (0u32, 0u32);
    for y in 0..h as usize {
        let row = &rgba[y * w as usize * 4..(y + 1) * w as usize * 4];
        if row.chunks(4).all(|p| p[..3].iter().all(|&v| v < 4)) {
            run += 1;
            longest = longest.max(run);
        } else {
            run = 0;
        }
    }
    f64::from(longest) / f64::from(h)
}

/// Ruling RS-M3 (no bars): in tall shapes, at the hold, no band of output
/// rows taller than 2 % of the frame is black (every pixel below 4/255).
#[test]
fn tall_frames_have_no_black_band() {
    let Some(mut rig) = Rig::new() else { return };
    let mut worst: Vec<String> = Vec::new();
    for (w, h) in [(360, 640), (160, 640)] {
        for (style, name) in STYLES {
            let rgba = rig.render(500.0, style, w, h);
            let band = longest_black_band(&rgba, w, h);
            eprintln!(
                "{name} {w}x{h} at 500: longest black band {:.2} %",
                100.0 * band
            );
            if band > 0.02 {
                worst.push(format!("{name} {w}x{h}: {:.2} %", 100.0 * band));
            }
        }
    }
    assert!(worst.is_empty(), "black bands: {worst:?}");
}

/// At 4:3 an original pixel is 5 × 6 output pixels; its centre is the
/// closed form's colour.
#[test]
fn classic_cells_equal_the_cpu() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600, 1200);
    for tick in [1000i64, 1500] {
        let rgba = rig.render(tick as f64, Style::Classic, w, h);
        let data = &rig.timeline.data;
        let pal = classic::palette(data, tick);
        let index = classic::index_frame(data, tick);
        let mut bad = 0;
        for y in 0..200usize {
            for x in 0..320usize {
                let want = pal[usize::from(index[y * 320 + x])];
                let got = pixel(&rgba, w, 5 * x + 2, 6 * y + 3);
                if (0..3).any(|c| (f32::from(got[c]) - byte(want[c])).abs() > 1.0) {
                    if bad < 10 {
                        eprintln!("tick {tick} cell ({x}, {y}): {got:?}, want 6-bit {want:?}");
                    }
                    bad += 1;
                }
            }
        }
        assert_eq!(bad, 0, "tick {tick}: {bad} cells differ");
    }
}

/// Smooth at 4:3, tick 500 (no strip): the GPU's 4 f32 samples against the
/// CPU model's one f64 sample at the pixel centre.
#[test]
fn smooth_matches_the_cpu_model() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (320u32, 240u32);
    let t = 500.0;
    let rgba = rig.render(t, Style::Smooth, w, h);
    let phase = smooth::ripple_phase(t);
    let (mut within, mut sum) = (0usize, 0.0f64);
    for y in 0..h as usize {
        for x in 0..w as usize {
            // The pixel centre in reference cells; `camera_ray` takes the
            // cell index (its centre is +0.5).
            let (rx, ry) = (x as f64 + 0.5, (y as f64 + 0.5) / 1.2);
            let c = shade(CAM_L, camera_ray(rx - 0.5, ry - 0.5), phase);
            let faded = smooth::fade(c.map(|v| v * 63.0), t);
            let want =
                faded.map(|v| (255.0 * srgb::encode(srgb::decode((v / 63.0) as f32))).round());
            let got = pixel(&rgba, w, x, y);
            let d: Vec<f32> = (0..3)
                .map(|k| (f32::from(got[k]) - want[k]).abs())
                .collect();
            within += usize::from(d.iter().all(|&v| v <= 8.0));
            sum += d.iter().map(|&v| f64::from(v)).sum::<f64>();
        }
    }
    let n = (w * h) as usize;
    let share = within as f64 / n as f64;
    let mean = sum / (3 * n) as f64;
    eprintln!(
        "smooth vs the CPU model at 500: {:.2} % within 8/255, mean {mean:.3}/255",
        100.0 * share
    );
    assert!(share >= 0.90, "{share}");
    assert!(mean <= 3.0, "{mean}");
}

/// Sharp pixels (review round 3: "Sword has bicubic filtering still"): at
/// 4:3, 1600×1200, tick 1500.5, every output pixel whose four samples all see
/// the strip directly (no reflection), inside the window and inside one inked
/// strip texel, away from its edges, is that texel's palette colour. Review
/// round 5 ("We should keep sharp square pixels on this on.") checks it on
/// the pass as the player builds it: there is no replacement art.
#[test]
fn the_strips_interior_pixels_are_its_texels() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600u32, 1200u32);
    let t = 1500.5;
    let rgba = rig.render(t, Style::Smooth, w, h);
    let data = &rig.timeline.data;
    // The shader's rotated-grid sample offsets, output pixels.
    let offsets = [
        (-0.125, -0.375),
        (0.375, -0.125),
        (0.125, 0.375),
        (-0.375, 0.125),
    ];
    const MARGIN: f64 = 0.15;
    let (mut checked, mut bad, mut worst) = (0usize, 0usize, 0.0f32);
    for y in 0..h as usize {
        'pixel: for x in 0..w as usize {
            let mut texel = None;
            for &(ox, oy) in &offsets {
                let cx = (x as f64 + 0.5 + ox) * 320.0 / f64::from(w);
                let cy = (y as f64 + 0.5 + oy) * 200.0 / f64::from(h);
                let Some(hit) = strip_path(CAM_L, camera_ray(cx - 0.5, cy - 0.5)) else {
                    continue 'pixel;
                };
                if hit.path != Path::Direct {
                    continue 'pixel;
                }
                let Some((u, v, col)) = smooth::strip_coord(hit.a, hit.b, t) else {
                    continue 'pixel;
                };
                let inside = |z: f64, n: usize| {
                    let f = z - z.floor();
                    z >= 0.0 && z < n as f64 && (MARGIN..=1.0 - MARGIN).contains(&f)
                };
                if !(1.0..=156.0).contains(&col)
                    || !inside(u, STRIP_WIDTH)
                    || !inside(v, STRIP_ROWS)
                {
                    continue 'pixel;
                }
                let here = (u.floor() as usize, v.floor() as usize);
                if texel.is_some_and(|t| t != here) {
                    continue 'pixel;
                }
                texel = Some(here);
            }
            let (tu, tv) = texel.expect("four samples");
            let index = data.font[tv * STRIP_WIDTH + tu];
            if index == 0 {
                continue;
            }
            checked += 1;
            let got = pixel(&rgba, w, x, y);
            let want = data.pal[usize::from(index)];
            let d = (0..3)
                .map(|k| (f32::from(got[k]) - byte(want[k])).abs())
                .fold(0.0f32, f32::max);
            worst = worst.max(d);
            bad += usize::from(d > 2.0);
        }
    }
    eprintln!("{checked} strip interior pixels, {bad} off by more than 2, worst {worst}");
    assert!(checked >= 20_000, "{checked} interior pixels");
    assert_eq!(
        bad, 0,
        "{bad} of {checked} interior pixels are not their texel (worst {worst})"
    );
}

/// The GPU frame time at 4K, both shapes and styles, around tick 1500: the
/// mean wall time of 30 submitted and awaited frames (the plan's perf gate,
/// < 8 ms on the RTX 3090). `SRR_RAYSCRL_TICK` moves the first tick. Run with
/// `cargo test --release -p rayscrl --test rayscrl_golden -- --ignored --nocapture frame_time`.
#[test]
#[ignore]
fn frame_time_at_4k() {
    let Some(mut rig) = Rig::new() else { return };
    let base: f64 = std::env::var("SRR_RAYSCRL_TICK")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1490.0);
    for (w, h) in [(3840, 2160), (2160, 3840)] {
        let target = srr_gpu::Target::new(&rig.gpu, w, h, SAMPLES);
        let frame = framing(w, h);
        for (style, name) in STYLES {
            let mut times = Vec::new();
            for k in 0..40 {
                let tick = base + k as f64 * 0.37;
                let state = rig.timeline.at(tick, style);
                let start = std::time::Instant::now();
                let mut enc = rig.gpu.device.create_command_encoder(&Default::default());
                rig.pass
                    .draw(&rig.gpu, &mut enc, &target, &state, &frame, style);
                let index = rig.gpu.queue.submit([enc.finish()]);
                rig.gpu
                    .device
                    .poll(wgpu::PollType::Wait {
                        submission_index: Some(index),
                        timeout: None,
                    })
                    .expect("poll");
                if k >= 10 {
                    times.push(start.elapsed().as_secs_f64() * 1000.0);
                }
            }
            times.sort_by(f64::total_cmp);
            let mean = times.iter().sum::<f64>() / times.len() as f64;
            eprintln!(
                "{w}x{h} {name}: mean {mean:.2} ms, median {:.2} ms, min {:.2} ms, max {:.2} ms",
                times[times.len() / 2],
                times[0],
                times[times.len() - 1]
            );
        }
    }
}

/// Writes 4K frames of both styles and shapes to `$SRR_RAYSCRL_4K_DIR` for
/// inspection by eye. Run with `--ignored --nocapture render_4k`.
#[test]
#[ignore]
fn render_4k_frames() {
    let Ok(dir) = std::env::var("SRR_RAYSCRL_4K_DIR") else {
        eprintln!("SRR_RAYSCRL_4K_DIR unset");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let Some(mut rig) = Rig::new() else { return };
    for tick in [500.0, 1000.0, 1500.5] {
        for (style, name) in STYLES {
            for (w, h) in [(3840, 2160), (2160, 3840)] {
                let rgba = rig.render(tick, style, w, h);
                golden::check_in(
                    &dir,
                    &format!("rayscrl-{tick}-{name}-{w}x{h}"),
                    w,
                    h,
                    &rgba,
                    true,
                );
            }
        }
    }
}
