//! The `endlogo-3d` experiment (review round 4): ENDLOGO smooth's two nuts as ray-marched
//! geometry, driven through `Effect` into a 4-sample target as the player and export create it.
//! Goldens at the picture's three ticks (96 fading in, 300 held, 576 fading out) in both
//! aspects; the silhouette against the painting; the letters' highlights against the
//! painting's; the fades' whites and blacks; the switch; the geometry pass's caching; and an
//! ignored 4K frame-time measurement.

use logos::Logo;
use logos::nuts_pass::NutsPass;
use logos::picture;
use srr_core::{Effect, Experiment, Experiments, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

fn three_d() -> Experiments {
    Experiments::NONE.with(Experiment::Endlogo3d)
}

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
fn only_endlogo_smooth_with_the_experiment_is_3d() {
    assert!(Logo::endlogo_with(Style::Smooth, three_d()).three_d());
    assert!(!Logo::endlogo_with(Style::Classic, three_d()).three_d());
    assert!(!Logo::endlogo_with(Style::Smooth, Experiments::NONE).three_d());
    let other = Experiments::NONE.with(Experiment::LnszoomTilt);
    assert!(!Logo::endlogo_with(Style::Smooth, other).three_d());
    assert!(!Logo::endlogo(Style::Smooth).three_d());
}

/// With the experiment off, or in classic, the part is the picture, byte for byte.
#[test]
fn off_it_draws_the_picture() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = SHAPES[0];
    for style in [Style::Smooth, Style::Classic] {
        let mut plain = Logo::endlogo(style);
        let mut off = Logo::endlogo_with(style, Experiments::NONE);
        assert_eq!(
            render(&gpu, &mut plain, 300.0, w, h),
            render(&gpu, &mut off, 300.0, w, h),
            "{style:?} off"
        );
    }
    let mut plain = Logo::endlogo(Style::Classic);
    let mut on = Logo::endlogo_with(Style::Classic, three_d());
    assert_eq!(
        render(&gpu, &mut plain, 300.0, w, h),
        render(&gpu, &mut on, 300.0, w, h),
        "classic with the experiment"
    );
}

#[test]
fn endlogo_3d_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo_with(Style::Smooth, three_d());
    for tick in [96, 300, 576] {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut effect, f64::from(tick), w, h);
            golden::check(&format!("endlogo-3d-{tick}-smooth-{w}x{h}"), w, h, &rgba);
        }
    }
}

/// White before the fade-in, black after the fade-out: the picture's fades.
#[test]
fn whites_and_blacks() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo_with(Style::Smooth, three_d());
    for (t, want) in [(20.0, 255u8), (607.0, 0)] {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut effect, t, w, h);
            let bad = rgba
                .chunks(4)
                .position(|p| p[..3].iter().any(|&c| c != want));
            assert_eq!(bad, None, "tick {t} {w}x{h}");
        }
    }
}

/// Rendered at the painting's 4:3 framing (two output pixels a screen unit), the nuts cover
/// the painting's non-black pixels at intersection-over-union ≥ 0.95 (the shader's geometry,
/// the bore and letters included, against the picture).
#[test]
fn the_rendered_silhouette_fits_the_painting() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo_with(Style::Smooth, three_d());
    let (w, h) = (640u32, 480u32);
    let rgba = render(&gpu, &mut effect, 300.0, w, h);
    let pic = picture::endlogo().unwrap();
    let (mut inter, mut union) = (0usize, 0usize);
    for row in 0..pic.height {
        // Units: x = col + 0.5, y = 0.6·(row + 0.5); pixel centres at units (p + 0.5)/2.
        let y = ((1.2 * (row as f64 + 0.5)) - 0.5).round() as usize;
        for col in 0..pic.width {
            let x = 2 * col;
            let painted = pic.palette[usize::from(pic.pixels[row * pic.width + col])] != [0, 0, 0];
            let at = (y.min(h as usize - 1) * w as usize + x) * 4;
            let ours = rgba[at..at + 3].iter().any(|&c| c > 0);
            inter += usize::from(painted && ours);
            union += usize::from(painted || ours);
        }
    }
    let iou = inter as f64 / union as f64;
    eprintln!("rendered silhouette IoU {iou:.4} ({inter} / {union})");
    assert!(iou >= 0.95, "IoU {iou}");
}

/// Review round 4: the letters' chrome showed dotted bright lines along their walls and the
/// fillets at their feet, where a pixel's one sample of the streaked environment caught a vein
/// here and there (a wall seen edge on, a normal turning within the pixel). Lone sparks, pixels
/// brighter by 12/255 in luma than all eight neighbours, are counted over the frame at tick 350
/// at 1920 × 1080 and 1080 × 1920.
#[test]
fn the_letters_chrome_does_not_sparkle() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo_with(Style::Smooth, three_d());
    for (w, h) in [(1920u32, 1080u32), (1080, 1920)] {
        let rgba = render(&gpu, &mut effect, 350.0, w, h);
        let (w, h) = (w as usize, h as usize);
        let lum = |x: usize, y: usize| {
            let p = &rgba[(y * w + x) * 4..];
            (2126 * i32::from(p[0]) + 7152 * i32::from(p[1]) + 722 * i32::from(p[2])) / 10000
        };
        let mut sparks = 0usize;
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let c = lum(x, y);
                let mut near = 0;
                for (i, j) in [
                    (0, 0),
                    (1, 0),
                    (2, 0),
                    (0, 1),
                    (2, 1),
                    (0, 2),
                    (1, 2),
                    (2, 2),
                ] {
                    near = near.max(lum(x + i - 1, y + j - 1));
                }
                if c > near + 12 {
                    sparks += 1;
                }
            }
        }
        eprintln!("{w}x{h}: {sparks} sparks");
        assert!(sparks <= SPARKS, "{w}x{h}: {sparks} sparks");
    }
}

/// The most [`the_letters_chrome_does_not_sparkle`] allows: 402 at 1920 × 1080 before the
/// fix, 25 after it (the remaining few at sharp tips such as the W's notches); review round 5
/// (the small fillets, the lamps, the satin walls) 23 and 23 on Dozen.
const SPARKS: usize = 40;

/// The geometry buffer is built once per output size; the light's sweep only reshades.
#[test]
fn the_geometry_pass_runs_once_per_size() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = NutsPass::new(&gpu);
    let draw = |pass: &mut NutsPass, t: f64, w: u32, h: u32| {
        let frame = Framing {
            width: w,
            height: h,
        };
        let f = logos::fade::smooth_c(logos::fade::Part::End, t);
        render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(&gpu, enc, target, f, t, &frame)
        })
    };
    let a = draw(&mut pass, 200.0, 160, 90);
    let b = draw(&mut pass, 400.0, 160, 90);
    assert_eq!(pass.geometry_runs(), 1);
    assert_ne!(a, b, "the key light moved");
    draw(&mut pass, 400.0, 90, 160);
    assert_eq!(pass.geometry_runs(), 2);
}

/// The edge buffer never runs out: at the goldens' sizes, the common window sizes and 4K, in
/// both aspects, every edge pixel has its slot (so the supersampling is the same on any GPU).
#[test]
fn the_edge_buffer_has_room() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = NutsPass::new(&gpu);
    for (w, h) in [
        (320, 180),
        (640, 480),
        (1280, 720),
        (1920, 1080),
        (2560, 1440),
        (3840, 2160),
    ] {
        for (w, h) in [(w, h), (h, w)] {
            pass.prepare(
                &gpu,
                &Framing {
                    width: w,
                    height: h,
                },
            );
            let (count, slots) = pass.edge_count(&gpu).expect("built");
            let share = f64::from(count) / f64::from(w * h);
            eprintln!(
                "{w}x{h}: {count} edge pixels ({:.2}%), {slots} slots",
                100.0 * share
            );
            assert!(u64::from(count) <= slots, "{w}x{h}: {count} > {slots}");
        }
    }
}

/// `cargo test -p logos --release --test nuts_3d -- --ignored --nocapture frame_time_at_4k`:
/// the shading pass's GPU time at 3840×2160 and 2160×3840 over the light's sweep, the geometry
/// buffer built (the first frame, reported apart).
#[test]
#[ignore]
fn frame_time_at_4k() {
    let Some(gpu) = require_adapter() else { return };
    for (w, h) in [(3840, 2160), (2160, 3840)] {
        let mut pass = NutsPass::new(&gpu);
        let target = srr_gpu::Target::new(&gpu, w, h, SAMPLES);
        let frame = Framing {
            width: w,
            height: h,
        };
        let mut times = Vec::new();
        for k in 0..50 {
            let tick = 180.0 + f64::from(k) * 7.0;
            let f = logos::fade::smooth_c(logos::fade::Part::End, tick);
            let start = std::time::Instant::now();
            let mut enc = gpu.device.create_command_encoder(&Default::default());
            pass.draw(&gpu, &mut enc, &target, f, tick, &frame);
            let index = gpu.queue.submit([enc.finish()]);
            gpu.device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(index),
                    timeout: None,
                })
                .expect("poll");
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            if k == 0 {
                eprintln!("{w}x{h}: first frame (geometry pass too) {ms:.2} ms");
            } else if k >= 10 {
                times.push(ms);
            }
        }
        times.sort_by(f64::total_cmp);
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        eprintln!(
            "{w}x{h}: mean {mean:.2} ms, median {:.2} ms, min {:.2} ms, max {:.2} ms",
            times[times.len() / 2],
            times[0],
            times[times.len() - 1]
        );
    }
}

/// The letters' fill on one lettered face, sampled at the face points inside a letter by more
/// than its wall and fillets (`nuts::face_pieces` through the fitted poses): mean colour, the
/// median and 98th-percentile luma (the brightest streaks), the share of bright samples (luma
/// ≥ 120) and their centroid in the face's coordinates.
struct FaceFill {
    name: String,
    mean: [f64; 3],
    p50: f64,
    p98: f64,
    bright: f64,
    centroid: (f64, f64),
}

/// [`FaceFill`] for each lettered face, `sample` giving the colour at screen units `(x, y)`, or
/// `None` to skip the point.
fn face_fills(sample: &dyn Fn(f64, f64) -> Option<[u8; 3]>) -> Vec<FaceFill> {
    use logos::nuts::{FACES, HEIGHT, face_pieces, face_point, letters_distance, poses, project};
    let ps = poses();
    let lim = (std::f64::consts::PI / 6.0).tan();
    FACES
        .iter()
        .map(|face| {
            let pieces = face_pieces(face);
            let mut sum = [0.0; 3];
            let mut lums = Vec::new();
            let (mut nb, mut cs, mut cz) = (0.0, 0.0, 0.0);
            for j in 0..160 {
                let z = -HEIGHT / 2.0 + HEIGHT * (f64::from(j) + 0.5) / 160.0;
                for i in 0..240 {
                    let s = -lim + 2.0 * lim * (f64::from(i) + 0.5) / 240.0;
                    if letters_distance(&pieces, s, z) > -0.012 {
                        continue;
                    }
                    let (x, y) = project(ps[face.nut].world(face_point(face.index, s, z, 0.0)));
                    let Some(c) = sample(x, y) else { continue };
                    let l = 0.2126 * f64::from(c[0])
                        + 0.7152 * f64::from(c[1])
                        + 0.0722 * f64::from(c[2]);
                    for k in 0..3 {
                        sum[k] += f64::from(c[k]);
                    }
                    if l >= 120.0 {
                        nb += 1.0;
                        cs += s;
                        cz += z;
                    }
                    lums.push(l);
                }
            }
            lums.sort_by(f64::total_cmp);
            let n = lums.len() as f64;
            FaceFill {
                name: face.letters.iter().map(|l| l.ch).collect(),
                mean: sum.map(|v| v / n),
                p50: lums[lums.len() / 2],
                p98: lums[lums.len() * 98 / 100],
                bright: nb / n,
                centroid: if nb > 0.0 {
                    (cs / nb, cz / nb)
                } else {
                    (f64::NAN, f64::NAN)
                },
            }
        })
        .collect()
}

/// Review round 5, the owner: "The original also has some nice highlights in the text." The
/// painting's letter pixels (its dark fill and mint glows, as `nuts.rs` classifies them) against
/// the render at the painting's 4:3 framing, tick 358 (the light at the sweep's centre), face by
/// face. Measured on Dozen (painting → render; round 4's render in brackets):
///
/// | face | mean colour                      | luma p98        | bright         |
/// |------|----------------------------------|-----------------|----------------|
/// | C R  | (43,45,61) → (41,48,57)          | 101 → 112 (63)  | 1.2 → 1.3 %    |
/// | E W  | (64,69,81) → (77,86,90)          | 237 → 196 (117) | 14.5 → 19.6 %  |
/// | F U  | (42,44,61) → (38,47,60)          | 92 → 79 (54)    | 0 → 0 %        |
/// | T U  | (66,71,85) → (65,72,80)          | 200 → 176 (61)  | 10.5 → 10.6 %  |
/// | R E  | (51,55,70) → (47,56,70)          | 92 → 113 (102)  | 0 → 0.9 %      |
///
/// The bounds: each face's brightest streaks (p98) within 30 % of the painting's, its mean
/// within 20 a channel, its bright share within 8 points, and where the painting has glows
/// (≥ 1 %) their centroid within 0.1 apothems of the painted one.
#[test]
fn the_letters_shine_as_painted() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo_with(Style::Smooth, three_d());
    let (w, h) = (640u32, 480u32);
    let rgba = render(&gpu, &mut effect, 358.0, w, h);
    let pic = picture::endlogo().unwrap();
    let painted = face_fills(&|x, y| {
        let (col, row) = (
            (x.floor() as usize).min(319),
            ((y / 0.6).floor() as usize).min(399),
        );
        let c = pic.palette[usize::from(pic.pixels[row * pic.width + col])].map(logos::fade::widen);
        let [r, g, b] = c.map(i32::from);
        let mint = g - r >= 12 && g >= b - 2 && r >= 120;
        let fill = r < 100 && b - r <= 26;
        (mint || fill).then_some(c)
    });
    let ours = face_fills(&|x, y| {
        let (px, py) = (
            ((2.0 * x).floor() as usize).min(w as usize - 1),
            ((2.0 * y).floor() as usize).min(h as usize - 1),
        );
        let at = (py * w as usize + px) * 4;
        Some([rgba[at], rgba[at + 1], rgba[at + 2]])
    });
    for (p, o) in painted.iter().zip(&ours) {
        eprintln!(
            "{}: mean ({:.0},{:.0},{:.0}) → ({:.0},{:.0},{:.0}); luma p50 {:.0} → {:.0}, p98 {:.0} → {:.0}; bright {:.1}% → {:.1}% at ({:+.2},{:+.2}) → ({:+.2},{:+.2})",
            p.name,
            p.mean[0],
            p.mean[1],
            p.mean[2],
            o.mean[0],
            o.mean[1],
            o.mean[2],
            p.p50,
            o.p50,
            p.p98,
            o.p98,
            100.0 * p.bright,
            100.0 * o.bright,
            p.centroid.0,
            p.centroid.1,
            o.centroid.0,
            o.centroid.1
        );
    }
    for (p, o) in painted.iter().zip(&ours) {
        let name = &p.name;
        assert!((o.p98 / p.p98 - 1.0).abs() <= 0.3, "{name}: p98 {}", o.p98);
        for k in 0..3 {
            assert!(
                (o.mean[k] - p.mean[k]).abs() <= 20.0,
                "{name}: mean {:?}",
                o.mean
            );
        }
        assert!((o.bright - p.bright).abs() <= 0.08, "{name}: {}", o.bright);
        if p.bright >= 0.01 {
            let d = (o.centroid.0 - p.centroid.0).hypot(o.centroid.1 - p.centroid.1);
            assert!(d <= 0.1, "{name}: the glows {d:.3} apothems off");
        }
    }
}
