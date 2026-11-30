//! DDSTARS on the GPU (spec §4.8, §5): golden frames at ticks 600 (sparse),
//! 1486 (the text rising), 1600 (the full text box) and 2900 (the haze), in
//! both styles, landscape and portrait, rendered through `DdstarsPass` into a
//! 4-sample target, as the player and export create it; and the golden-free
//! checks against the CPU model.

use std::sync::OnceLock;

use ddstars::comets;
use ddstars::frame::{classic, classic_screen};
use ddstars::grid::{Grid, SCANLINE, tiles};
use ddstars::pass::{DdstarsPass, view_transform};
use ddstars::timeline::Timeline;
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

fn timeline() -> &'static Timeline {
    static T: OnceLock<Timeline> = OnceLock::new();
    T.get_or_init(Timeline::new)
}

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

fn render(gpu: &Gpu, pass: &mut DdstarsPass, tick: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
    let state = timeline().at(tick, style);
    let frame = framing(w, h);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &state, &frame, style)
    })
}

/// The 8-bit display value of the 6-bit `v`, through decode and encode.
fn display(v: f32) -> f32 {
    (255.0 * srgb::encode(srgb::decode(v / 63.0))).round()
}

fn is_black(p: &[u8]) -> bool {
    p[..3] == [0, 0, 0]
}

#[test]
fn ddstars_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    for tick in [600, 1486, 1600, 2900] {
        for (style, name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut pass, tick as f64, style, w, h);
                golden::check(&format!("ddstars-{tick}-{name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn black_at_tick_zero() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut pass, 0.0, style, w, h);
            assert!(rgba.chunks(4).all(is_black), "{style:?} {w}x{h}: not black");
        }
    }
}

/// At 4:3 (1600×1200) each original cell is 5 × 3 output pixels; its centre
/// is the CPU frame's palette entry, text and scanline-298 clear included.
#[test]
fn classic_cells_are_the_cpu_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    let (w, h) = (1600u32, 1200u32);
    for tick in [1455, 1486, 2697] {
        let rgba = render(&gpu, &mut pass, tick as f64, Style::Classic, w, h);
        let screen = classic_screen(timeline().lives(), tick);
        let pal = timeline().at(tick as f64, Style::Classic).palette;
        let mut lit = 0;
        for q in 0..400usize {
            for c in 0..320usize {
                let index = screen[q * 320 + c] as usize;
                lit += usize::from(index != 0);
                let (px, py) = (5 * c + 2, 3 * q + 1);
                let p = &rgba[(py * w as usize + px) * 4..][..3];
                for k in 0..3 {
                    let want = display(pal[index][k]);
                    assert!(
                        (f32::from(p[k]) - want).abs() <= 1.0,
                        "tick {tick} cell ({c}, {q}) index {index} channel {k}: {} not {want}",
                        p[k]
                    );
                }
            }
        }
        assert!(lit > 1000, "tick {tick}: {lit} lit cells");
    }
}

/// classic's grid texture, read back: `(R > 0) | (G > 0) << 1` per cell.
fn read_grid(gpu: &Gpu, texture: &wgpu::Texture) -> (u32, u32, Vec<u8>) {
    let (w, h) = (texture.width(), texture.height());
    let row = (w * 4).div_ceil(256) * 256;
    let buffer = gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("grid readback"),
        size: u64::from(row * h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = gpu.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    gpu.queue.submit([enc.finish()]);
    buffer.map_async(wgpu::MapMode::Read, .., |r| r.expect("map"));
    gpu.device
        .poll(wgpu::PollType::wait_indefinitely())
        .expect("poll");
    let view = buffer.get_mapped_range(..).expect("mapped");
    let mut cells = Vec::with_capacity((w * h) as usize);
    for line in view.chunks(row as usize) {
        for p in line[..(w * 4) as usize].chunks(4) {
            cells.push(u8::from(p[0] > 0) | u8::from(p[1] > 0) << 1);
        }
    }
    (w, h, cells)
}

#[test]
fn the_gpu_grid_is_the_cpu_grid() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    for (w, h) in SHAPES {
        render(&gpu, &mut pass, 2900.0, Style::Classic, w, h);
        let frame = framing(w, h);
        let grid = Grid::for_framing(&frame);
        let (gw, gh, cells) = read_grid(&gpu, pass.grid_texture().expect("a grid"));
        assert_eq!((gw, gh), (grid.cols, grid.rows));
        let want = classic(timeline().lives(), 2900, &grid, tiles(&frame));
        let differ = cells.iter().zip(&want).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 0, "{w}x{h}: {differ} cells differ");
        assert!(want.iter().filter(|&&v| v != 0).count() > 10_000);
    }
}

/// The share of non-black pixels in rows `y0..y1`.
fn lit_share(rgba: &[u8], w: u32, y0: u32, y1: u32) -> f64 {
    let rows = &rgba[(y0 * w * 4) as usize..(y1 * w * 4) as usize];
    let lit = rows.chunks(4).filter(|p| !is_black(p)).count();
    lit as f64 / f64::from((y1 - y0) * w)
}

#[test]
fn portrait_is_filled() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    let (w, h) = (180, 320);
    for (style, _) in STYLES {
        let rgba = render(&gpu, &mut pass, 2900.0, style, w, h);
        let top = lit_share(&rgba, w, 0, h / 5);
        let mid = lit_share(&rgba, w, 2 * h / 5, 3 * h / 5);
        assert!(
            mid > 0.05 && (top / mid - 1.0).abs() <= 0.3,
            "{style:?}: top {top:.3} middle {mid:.3}"
        );
    }
}

/// Output pixel row `py` of an `h`-high frame of width `w` in reference units.
fn reference_y(w: u32, h: u32, py: u32) -> f64 {
    let (_, eh) = framing(w, h).fit_inside(320.0, 240.0);
    (f64::from(py) + 0.5) * eh / f64::from(h) + (240.0 - eh) / 2.0
}

fn reference_x(w: u32, h: u32, px: u32) -> f64 {
    let (ew, _) = framing(w, h).fit_inside(320.0, 240.0);
    (f64::from(px) + 0.5) * ew / f64::from(w) + (320.0 - ew) / 2.0
}

/// The text's pixels: the colour test against the stars proved flaky at
/// 320×180 (the thin ink is soft there, so not exactly entries 5-7), so the
/// frame is compared with and without the text pass (spec §4.5).
#[test]
fn smooth_text_rises_out_of_the_slot() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    let (w, h) = (320, 180);
    let state = timeline().at(1600.0, Style::Smooth);
    let (_, a) = state.text.expect("a band at 1600");
    let top = SCANLINE * (303.0 - 2.0 * a);
    let frame = framing(w, h);
    let mut draw = |state: &ddstars::timeline::DdstarsState| {
        render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(&gpu, enc, target, state, &frame, Style::Smooth)
        })
    };
    let with = draw(&state);
    let without = draw(&ddstars::timeline::DdstarsState {
        text: None,
        ..state.clone()
    });
    let ink = display(state.palette[5][2]) - 3.0;
    let (mut dimmed, mut inked, mut below) = (0, 0, 0);
    for py in 0..h {
        let y = reference_y(w, h, py);
        for px in 0..w {
            let x = reference_x(w, h, px);
            let at = ((py * w + px) * 4) as usize;
            let (p, q) = (&with[at..at + 3], &without[at..at + 3]);
            let differs = p.iter().zip(q).any(|(a, b)| a.abs_diff(*b) > 1);
            if y > 177.0 {
                below += usize::from(differs);
            } else if (0.0..320.0).contains(&x) && y >= top + 1.0 && y < 176.0 {
                // Inside the window: the panel halves the stars, the ink
                // is blue-white over them.
                dimmed += usize::from(p.iter().zip(q).all(|(a, b)| a <= b));
                inked += usize::from(f32::from(p[2]) >= ink && differs);
            }
        }
    }
    assert!(inked > 300, "{inked} ink pixels inside the window");
    assert!(
        dimmed > 5_000,
        "{dimmed} pixels not brightened inside the window"
    );
    assert_eq!(
        below, 0,
        "{below} pixels below the slot changed by the text"
    );
}

#[test]
fn the_comet_count_is_the_cpu_count() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    let state = timeline().at(5169.0, Style::Smooth);
    for ((w, h), about) in SHAPES.into_iter().zip([91_450.0, 160_815.0]) {
        render(&gpu, &mut pass, 5169.0, Style::Smooth, w, h);
        let want = comets::on_screen(timeline(), &state, &framing(w, h));
        // Within 10 comets (or 0.05%): a driver may contract the culling
        // arithmetic into FMAs, moving a few comets across the edges.
        let got = pass
            .comet_records(&gpu)
            .iter()
            .filter(|r| r[6] > 0.0)
            .count() as u32;
        let slack = 10.max(want / 2000);
        assert!(
            got.abs_diff(want) <= slack,
            "{w}x{h}: the GPU drew {got} comets, the CPU counts {want}"
        );
        assert!(
            (f64::from(want) / about - 1.0).abs() < 0.05,
            "{w}x{h}: {want} comets, expected about {about}"
        );
    }
}

/// Two renders of one instant write the same comet records in the same order, so the comets
/// are drawn in one order every frame. Under `Max` blending any order gives the same picture in
/// exact arithmetic, yet on Dozen (RTX 3090) 4-sample renders of overlapping comets differ by
/// 1/255 at a few pixels far more often when the order changes (`resolve_step` in `effect.rs`).
#[test]
fn the_comets_are_drawn_in_one_order() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    let (w, h) = SHAPES[0];
    render(&gpu, &mut pass, 5169.0, Style::Smooth, w, h);
    let first = pass.comet_records(&gpu);
    assert!(first.iter().filter(|r| r[6] > 0.0).count() > 50_000);
    for _ in 0..3 {
        render(&gpu, &mut pass, 5169.0, Style::Smooth, w, h);
        assert!(pass.comet_records(&gpu) == first, "the records differ");
    }
}

#[test]
fn a_zero_frame_draws_nothing() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    for (style, _) in STYLES {
        let state = timeline().at(2900.0, style);
        render_to_rgba_samples(&gpu, 320, 180, SAMPLES, |enc, target| {
            pass.draw(&gpu, enc, target, &state, &framing(0, 0), style)
        });
    }
    assert_eq!(pass.builds(), (0, 0), "a 0×0 frame built something");
    assert!(pass.grid_texture().is_none());
    let mut fresh = DdstarsPass::new(&gpu, timeline());
    for (style, _) in STYLES {
        let a = render(&gpu, &mut pass, 2900.0, style, 320, 180);
        let b = render(&gpu, &mut fresh, 2900.0, style, 320, 180);
        // Within a step: Dozen's 4-sample blending of overlapping comets
        // varies by 1/255 at a few pixels from run to run (see
        // `resolve_step` in `effect.rs`).
        let differ = a
            .chunks(4)
            .zip(b.chunks(4))
            .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 1));
        assert_eq!(
            differ.count(),
            0,
            "{style:?}: the frame after a 0×0 one differs"
        );
    }
}

#[test]
fn the_comet_buffers_are_built_once_per_run() {
    // Sized on the first smooth frame for the run's most members, so a
    // playback never regrows them mid-run (each regrowth stalled a frame).
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    for tick in [0.0, 1.0, 500.0, 5169.0] {
        render(&gpu, &mut pass, tick, Style::Smooth, 320, 180);
    }
    assert_eq!(pass.builds().1, 1);
    // Prepared, the frames build nothing more.
    let mut prepared = DdstarsPass::new(&gpu, timeline());
    prepared.prepare(&gpu, &framing(320, 180), Style::Smooth, SAMPLES);
    assert_eq!(prepared.builds(), (0, 1));
    for tick in [0.0, 1.0, 500.0, 5169.0] {
        render(&gpu, &mut prepared, tick, Style::Smooth, 320, 180);
    }
    assert_eq!(prepared.builds(), (0, 1));
}

#[test]
fn the_grid_texture_follows_the_target() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    let first = render(&gpu, &mut pass, 2900.0, Style::Classic, 320, 180);
    render(&gpu, &mut pass, 2900.0, Style::Classic, 180, 320);
    let third = render(&gpu, &mut pass, 2900.0, Style::Classic, 320, 180);
    assert!(first == third, "the third frame differs from the first");
    // Built once, then recreated twice.
    assert_eq!(pass.builds().0, 3);
    // The same size again keeps it.
    render(&gpu, &mut pass, 1600.0, Style::Classic, 320, 180);
    assert_eq!(pass.builds().0, 3);
}

#[test]
fn the_view_transform_centres_the_4_3_frame() {
    for (w, h) in [(320, 240), (320, 180), (180, 320), (3840, 2160)] {
        let t = view_transform(&framing(w, h));
        let ndc = |x: f32, y: f32| [x * t[0] + t[2], y * t[1] + t[3]];
        let c = ndc(160.0, 120.0);
        assert!(c[0].abs() < 1e-6 && c[1].abs() < 1e-6, "{w}x{h}");
        // The 4:3 frame is inside, touching two edges.
        let tl = ndc(0.0, 0.0);
        let br = ndc(320.0, 240.0);
        assert!(tl[0] >= -1.0 - 1e-6 && tl[1] <= 1.0 + 1e-6);
        assert!(br[0] <= 1.0 + 1e-6 && br[1] >= -1.0 - 1e-6);
        assert!(
            (tl[0] + 1.0).abs() < 1e-6 || (tl[1] - 1.0).abs() < 1e-6,
            "{w}x{h}: {tl:?}"
        );
    }
}

/// The GPU frame time near tick 5,169 at 4K, both shapes and styles: the
/// mean wall time of 30 submitted and awaited frames (the plan's perf gate,
/// 8.33 ms for 120 fps). Run with `--ignored --nocapture`.
#[test]
#[ignore]
fn frame_time_at_4k() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    for (w, h) in [(3840, 2160), (2160, 3840)] {
        let target = srr_gpu::Target::new(&gpu, w, h, SAMPLES);
        let frame = framing(w, h);
        for (style, name) in STYLES {
            let mut times = Vec::new();
            for k in 0..40 {
                let tick = 5160.0 + k as f64 * 0.23;
                let state = timeline().at(tick, style);
                let start = std::time::Instant::now();
                let mut enc = gpu.device.create_command_encoder(&Default::default());
                pass.draw(&gpu, &mut enc, &target, &state, &frame, style);
                let index = gpu.queue.submit([enc.finish()]);
                gpu.device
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
                "{w}x{h} {name}: mean {mean:.2} ms, median {:.2} ms, min {:.2} ms",
                times[times.len() / 2],
                times[0]
            );
        }
    }
}

/// The mean Rec.709 linear luminance of a decoded RGBA8 frame.
fn mean_luminance(rgba: &[u8]) -> f64 {
    let lin = |c: u8| f64::from(srgb::decode(f32::from(c) / 255.0));
    let sum: f64 = rgba
        .chunks(4)
        .map(|p| 0.2126 * lin(p[0]) + 0.7152 * lin(p[1]) + 0.0722 * lin(p[2]))
        .sum();
    sum / (rgba.len() / 4) as f64
}

/// Ruling DS5 (amended): smooth's mean linear luminance is within ±15% of
/// classic's at 720p in both shapes (the 320×180 goldens are not held to it:
/// an output pixel spans 1.33-1.78 reference units there).
#[test]
fn smooth_is_as_bright_as_classic() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = DdstarsPass::new(&gpu, timeline());
    for (w, h) in [(1280, 720), (720, 1280)] {
        for tick in [1000.0, 2900.0, 5000.0] {
            let smooth = mean_luminance(&render(&gpu, &mut pass, tick, Style::Smooth, w, h));
            let classic = mean_luminance(&render(&gpu, &mut pass, tick, Style::Classic, w, h));
            let ratio = smooth / classic;
            eprintln!("{w}x{h} tick {tick}: smooth / classic {ratio:.3}");
            assert!(
                (0.85..=1.15).contains(&ratio),
                "{w}x{h} tick {tick}: smooth / classic luminance {ratio:.3}"
            );
        }
    }
}
