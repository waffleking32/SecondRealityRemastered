//! ENDLOGO smooth's two nuts as ray-marched geometry (review round 4's `endlogo-3d` experiment,
//! smooth's ENDLOGO since ruling R7-E1), driven through `Effect` into a 4-sample target as the
//! player and export create it. Goldens at the picture's three ticks (96 fading in, 300 held, 576
//! fading out) and at the fit (358) in both aspects; the silhouette against the painting; the
//! faces' tones, the letters' fill and their highlights' streaks against the painting's; the
//! fades' whites and blacks; which style draws what (smooth the nuts, classic the picture); the
//! moving camera (review round 6: each frame's own geometry); the metal's grain and the letters'
//! faint marbling at 4K (review round 6, task "texture"); the bore's lip, still as the camera
//! moves (task "fix"); the FUTURE bore's thread and the letters' outlines, still too (task
//! "stability"); and an ignored 4K frame-time measurement.

use logos::Logo;
use logos::nuts_pass::NutsPass;
use logos::pass::LogoPass;
use logos::picture;
use logos::timeline::{Kind, Timeline};
use srr_core::{Effect, Framing, Style, Time};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

/// Ticks across the part: white, fading in, held, the fit, fading out, black.
const TICKS: [f64; 7] = [20.0, 96.0, 200.5, 300.0, 358.0, 576.0, 607.0];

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

/// Ruling R7-E1: ENDLOGO's smooth style draws the nuts; classic, BEGLOGO and JPLOGO do not.
#[test]
fn only_endlogo_smooth_draws_the_nuts() {
    assert!(Logo::endlogo(Style::Smooth).draws_nuts());
    assert!(!Logo::endlogo(Style::Classic).draws_nuts());
    for style in [Style::Smooth, Style::Classic] {
        assert!(!Logo::beglogo(style).draws_nuts(), "{style:?}");
        assert!(!Logo::jplogo(style).draws_nuts(), "{style:?}");
    }
}

/// Classic ENDLOGO is the picture, byte for byte: the effect's frame is `LogoPass`'s draw of
/// the timeline's classic state.
#[test]
fn classic_draws_the_picture() {
    let Some(gpu) = require_adapter() else { return };
    let pic = picture::endlogo().unwrap();
    let timeline = Timeline::new(Kind::End, &pic);
    let mut pass = LogoPass::new(&gpu, Kind::End, &pic);
    let mut effect = Logo::endlogo(Style::Classic);
    for (w, h) in SHAPES {
        let frame = Framing {
            width: w,
            height: h,
        };
        for t in TICKS {
            let state = timeline.at(t, Style::Classic);
            let want = render_to_rgba_samples(&gpu, w, h, SAMPLES, |enc, target| {
                pass.draw(&gpu, enc, target, &state, &frame, Style::Classic)
            });
            assert!(
                render(&gpu, &mut effect, t, w, h) == want,
                "tick {t} {w}x{h}"
            );
        }
    }
}

/// Smooth ENDLOGO is the nuts, byte for byte: the effect's frame is `NutsPass`'s draw at the
/// tick, under the part's smooth fade.
#[test]
fn smooth_draws_the_nuts() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = NutsPass::new(&gpu);
    let mut effect = Logo::endlogo(Style::Smooth);
    for (w, h) in SHAPES {
        for t in TICKS {
            let want = draw_pass(&gpu, &mut pass, t, w, h);
            assert!(
                render(&gpu, &mut effect, t, w, h) == want,
                "tick {t} {w}x{h}"
            );
        }
    }
}

#[test]
fn endlogo_smooth_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo(Style::Smooth);
    for tick in [96, 300, 358, 576] {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut effect, f64::from(tick), w, h);
            golden::check(&format!("endlogo-{tick}-smooth-{w}x{h}"), w, h, &rgba);
        }
    }
}

/// White before the fade-in, black after the fade-out: the picture's fades.
#[test]
fn whites_and_blacks() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo(Style::Smooth);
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

/// Rendered at the painting's 4:3 framing (two output pixels a screen unit) at tick 358, where
/// the moving camera passes through the fitted pose, the nuts cover the painting's non-black
/// pixels at intersection-over-union ≥ 0.95 (the shader's geometry, the bore and letters
/// included, against the picture).
#[test]
fn the_rendered_silhouette_fits_the_painting() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo(Style::Smooth);
    let (w, h) = (640u32, 480u32);
    let rgba = render(&gpu, &mut effect, logos::nuts::FIT_TICK, w, h);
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
    let mut effect = Logo::endlogo(Style::Smooth);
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
/// (the small fillets, the lamps, the satin walls) 23 and 23 on Dozen; ruling R5-E1 (the crisp
/// streaks, faded out at the walls; the bore's crest edges damped) 14 and 19.
const SPARKS: usize = 40;

/// Draws `pass` at tick `t` (the part's fade) at `w × h` and reads it back.
fn draw_pass(gpu: &Gpu, pass: &mut NutsPass, t: f64, w: u32, h: u32) -> Vec<u8> {
    let frame = Framing {
        width: w,
        height: h,
    };
    let f = logos::fade::smooth_c(logos::fade::Part::End, t);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, f, t, &frame)
    })
}

/// Review round 6: every frame marches its own geometry from its own camera. Two ticks in the
/// hold give different silhouettes (the pixels that are black in one frame and not in the
/// other: the nuts moved); the same tick drawn twice, and after another tick in between, gives
/// the same bytes.
#[test]
fn each_frame_has_its_own_geometry() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = NutsPass::new(&gpu);
    let (w, h) = (320, 180);
    let a = draw_pass(&gpu, &mut pass, 200.0, w, h);
    let b = draw_pass(&gpu, &mut pass, 500.0, w, h);
    let again = draw_pass(&gpu, &mut pass, 200.0, w, h);
    assert_eq!(a, again, "the same tick twice");
    let lit = |v: &[u8], i: usize| v[4 * i..4 * i + 3].iter().any(|&c| c > 0);
    let moved = (0..(w * h) as usize)
        .filter(|&i| lit(&a, i) != lit(&b, i))
        .count();
    eprintln!("silhouette pixels that changed from tick 200 to 500: {moved}");
    assert!(moved > 200, "{moved}");
    let mut fresh = NutsPass::new(&gpu);
    assert_eq!(a, draw_pass(&gpu, &mut fresh, 200.0, w, h), "a fresh pass");
}

/// The edge buffer never runs out: at the goldens' sizes, the common window sizes and 4K, in
/// both aspects, at the path's ends and at the fit, every edge pixel has its slot (so the
/// supersampling is the same on any GPU).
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
            for t in [175.0, logos::nuts::FIT_TICK, 542.0] {
                draw_pass(&gpu, &mut pass, t, w, h);
                let (count, slots) = pass.edge_count(&gpu).expect("built");
                let share = f64::from(count) / f64::from(w * h);
                eprintln!(
                    "{w}x{h} tick {t}: {count} edge pixels ({:.2}%), {slots} slots",
                    100.0 * share
                );
                assert!(u64::from(count) <= slots, "{w}x{h}: {count} > {slots}");
            }
        }
    }
}

/// An 8K frame's per-size buffers stay within the device's binding limits (else wgpu's
/// validation panics in `prepare`).
#[test]
fn an_8k_frame_fits_the_binding_limits() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = NutsPass::new(&gpu);
    pass.prepare(
        &gpu,
        &Framing {
            width: 7680,
            height: 4320,
        },
    );
}

/// `cargo test -p logos --release --test nuts_3d -- --ignored --nocapture frame_time_at_4k`:
/// the GPU time of a whole frame (geometry, edges, shading) at 3840×2160 and 2160×3840, every
/// frame at its own tick, so its own camera (review round 6: nothing is cached but the
/// buffers): 120 frames 2.5 ticks apart through the hold, after 10 to warm up; the mean, the
/// median and the worst. Wall time from submit to the queue's completion, one frame at a time.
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
        pass.prepare(&gpu, &frame);
        let mut times = Vec::new();
        for k in 0..130 {
            let tick = 176.0 + f64::from(k) * 2.5 + 0.37;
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
            if k >= 10 {
                times.push(ms);
            }
        }
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        let mut sorted = times.clone();
        sorted.sort_by(f64::total_cmp);
        eprintln!(
            "{w}x{h}: {} frames, mean {mean:.2} ms, median {:.2} ms, min {:.2} ms, max {:.2} ms",
            times.len(),
            sorted[sorted.len() / 2],
            sorted[0],
            sorted[sorted.len() - 1]
        );
    }
}

/// The painting's colour (its 8-bit display value) at screen units `(x, y)`.
fn painted(pic: &picture::Picture, x: f64, y: f64) -> [u8; 3] {
    let (col, row) = (
        (x.floor().max(0.0) as usize).min(pic.width - 1),
        ((y / 0.6).floor().max(0.0) as usize).min(pic.height - 1),
    );
    pic.palette[usize::from(pic.pixels[row * pic.width + col])].map(logos::fade::widen)
}

/// The render's colour at screen units `(x, y)`, two output pixels a unit (the painting's 4:3
/// framing at 640 × 480).
fn rendered(rgba: &[u8], x: f64, y: f64) -> [u8; 3] {
    let (px, py) = (
        ((2.0 * x).floor().max(0.0) as usize).min(639),
        ((2.0 * y).floor().max(0.0) as usize).min(479),
    );
    let at = (py * 640 + px) * 4;
    [rgba[at], rgba[at + 1], rgba[at + 2]]
}

fn luma(c: [f64; 3]) -> f64 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// A surface of the nuts as the camera sees it: a hex face, the end face, its chamfer, or the
/// bore (whatever is seen through the end face's hole).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Region {
    Side(usize, usize),
    End(usize, bool),
    Chamfer(usize, bool),
    Bore(usize),
}

impl Region {
    fn name(self) -> String {
        let nut = |n: usize| ["CREW", "FUTURE"][n];
        let end = |top: bool| if top { "top" } else { "bottom" };
        match self {
            Region::Side(n, i) => {
                let letters = logos::nuts::FACES
                    .iter()
                    .find(|f| f.nut == n && f.index == i)
                    .map(|f| f.letters.iter().map(|l| l.ch).collect::<String>());
                format!(
                    "{} side {i}{}",
                    nut(n),
                    letters.map_or(String::new(), |l| format!(" ({l})"))
                )
            }
            Region::End(n, top) => format!("{} {} end face", nut(n), end(top)),
            Region::Chamfer(n, top) => format!("{} {} chamfer", nut(n), end(top)),
            Region::Bore(n) => format!("{} bore", nut(n)),
        }
    }
}

/// The surface the ray through screen units `(x, y)` meets first on the nuts' solids (no bore,
/// no letters: `nuts::solid_distance`), where its term leads the others by `margin` apothems;
/// on a lettered face only outside its letters by `margin` and more. `None`: a miss, an edge or
/// a letter.
fn region_at(x: f64, y: f64, margin: f64) -> Option<Region> {
    use logos::nuts::{
        CHAMFER_SLOPE, FACES, FOCAL, HEIGHT, RIM_RADIUS, TOP_RADIUS, face_pieces, letters_distance,
        poses, solid_distance,
    };
    let ps = poses();
    let d = [(x - 160.0) / FOCAL, (120.0 - y) / FOCAL, -1.0];
    let l = (d[0] * d[0] + d[1] * d[1] + 1.0).sqrt();
    let d = d.map(|v| v / l);
    let mut t = 4.0;
    for _ in 0..400 {
        let p = d.map(|v| v * t);
        let (mut best, mut nut) = (f64::MAX, 0);
        for (i, pose) in ps.iter().enumerate() {
            let h = solid_distance(pose.object(p)) * pose.scale;
            if h < best {
                (best, nut) = (h, i);
            }
        }
        if best < 1e-6 {
            let q = ps[nut].object(p);
            let half = HEIGHT / 2.0;
            let r = q[0].hypot(q[1]);
            let mut terms: Vec<(f64, usize)> = (0..6)
                .map(|i| {
                    let a = std::f64::consts::PI / 3.0 * i as f64;
                    (q[0] * a.cos() + q[1] * a.sin() - 1.0, i)
                })
                .collect();
            terms.push((q[2].abs() - half, 6));
            terms.push((
                (r - TOP_RADIUS - (half - q[2].abs()) * CHAMFER_SLOPE) * 0.5,
                7,
            ));
            terms.sort_by(|a, b| b.0.total_cmp(&a.0));
            if terms[0].0 - terms[1].0 < margin {
                return None;
            }
            return match terms[0].1 {
                6 if r < RIM_RADIUS - margin => Some(Region::Bore(nut)),
                6 if r > RIM_RADIUS + margin => Some(Region::End(nut, q[2] > 0.0)),
                6 => None,
                7 => Some(Region::Chamfer(nut, q[2] > 0.0)),
                i => {
                    if let Some(face) = FACES.iter().find(|f| f.nut == nut && f.index == i) {
                        let a = std::f64::consts::PI / 3.0 * i as f64;
                        let s = -q[0] * a.sin() + q[1] * a.cos();
                        if letters_distance(&face_pieces(face), s, q[2]) < margin {
                            return None;
                        }
                    }
                    Some(Region::Side(nut, i))
                }
            };
        }
        t += best;
        if t > 12.0 {
            return None;
        }
    }
    None
}

/// Per visible surface, the painting's mean colour and the render's over the same points: the
/// painting's pixel centres (not black) whose surface is the same at the centre and half a
/// pixel to each side (`region_at`, margin 0.006), letters left out.
fn region_means(pic: &picture::Picture, rgba: &[u8]) -> Vec<(Region, usize, [f64; 3], [f64; 3])> {
    use std::collections::BTreeMap;
    let mut acc: BTreeMap<Region, (usize, [f64; 3], [f64; 3])> = BTreeMap::new();
    for row in 0..pic.height {
        for col in 0..pic.width {
            let (x, y) = (col as f64 + 0.5, 0.6 * (row as f64 + 0.5));
            let Some(r) = region_at(x, y, 0.006) else {
                continue;
            };
            if [(-0.5, 0.0), (0.5, 0.0), (0.0, -0.3), (0.0, 0.3)]
                .iter()
                .any(|&(dx, dy)| region_at(x + dx, y + dy, 0.006) != Some(r))
            {
                continue;
            }
            let p = painted(pic, x, y);
            if p == [0, 0, 0] {
                continue;
            }
            let o = rendered(rgba, x, y);
            let e = acc.entry(r).or_insert((0, [0.0; 3], [0.0; 3]));
            e.0 += 1;
            for k in 0..3 {
                e.1[k] += f64::from(p[k]);
                e.2[k] += f64::from(o[k]);
            }
        }
    }
    acc.into_iter()
        .filter(|(_, (n, _, _))| *n >= 20)
        .map(|(r, (n, p, o))| (r, n, p.map(|v| v / n as f64), o.map(|v| v / n as f64)))
        .collect()
}

/// Review round 5, ruling R5-E1: the faces' tones as painted. The CREW nut's end face and its
/// chamfer are dark navy, darker than its side faces; C R deep teal-blue; E W the brightest,
/// a pale grey-blue; FUTURE's T U mid grey-blue and its end face lighter. Every visible
/// surface's mean colour (the letters left out) within 15/255 a channel of the painting's at
/// tick 358, and where two surfaces' painted lumas differ by 10 or more, the render keeps
/// their order. The bore's thread stays legible: its luma spread (p90 − p10) at least 40.
/// Measured on Dozen (painting → render; round 5's first pass in brackets):
///
/// | surface                | painting       | render         | (before)        |
/// |------------------------|----------------|----------------|-----------------|
/// | CREW side C R          | (18, 49, 72)   | (16, 50, 73)   | (32, 50, 76)    |
/// | CREW side E W          | (133,135,143)  | (122,133,145)  | (141,146,155)   |
/// | FUTURE side F U        | (24, 55, 78)   | (18, 51, 75)   | (23, 49, 80)    |
/// | FUTURE side T U        | (67, 87,108)   | (78, 95,111)   | (115,122,137)   |
/// | FUTURE side R E        | (98,111,126)   | (103,113,125)  | (142,147,156)   |
/// | CREW end face          | (19, 49, 72)   | (21, 48, 71)   | (62, 76, 97)    |
/// | CREW upper chamfer     | (45, 69, 90)   | (43, 70, 93)   | (87,100,121)    |
/// | CREW lower chamfer     | (67, 87,108)   | (68, 86,106)   | (33, 46, 64)    |
/// | FUTURE lower end face  | (13, 39, 62)   | (23, 47, 68)   | (10, 25, 44)    |
/// | FUTURE lower chamfer   | (63, 84,103)   | (51, 75, 97)   | (30, 44, 64)    |
/// | FUTURE upper chamfer   | (44, 69, 91)   | (40, 63, 86)   | (104,113,129)   |
/// | CREW bore              | (113,122,132)  | (108,115,121)  | (85,101,122)    |
/// | FUTURE bore            | (35, 61, 83)   | (27, 50, 70)   | (37, 52, 74)    |
///
/// The bore's spread: 187 (97 before).
#[test]
fn the_faces_take_the_paintings_tones() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = Logo::endlogo(Style::Smooth);
    let rgba = render(&gpu, &mut effect, 358.0, 640, 480);
    let pic = picture::endlogo().unwrap();
    let means = region_means(&pic, &rgba);
    for (r, n, p, o) in &means {
        eprintln!(
            "{:<26} {n:5}  painting ({:3.0},{:3.0},{:3.0}) luma {:3.0}  render ({:3.0},{:3.0},{:3.0}) luma {:3.0}  worst {:+3.0}",
            r.name(),
            p[0],
            p[1],
            p[2],
            luma(*p),
            o[0],
            o[1],
            o[2],
            luma(*o),
            (0..3)
                .map(|k| o[k] - p[k])
                .fold(0.0, |a: f64, b| if b.abs() > a.abs() { b } else { a })
        );
    }
    let bore: Vec<f64> = {
        let mut v = Vec::new();
        for row in 0..pic.height {
            for col in 0..pic.width {
                let (x, y) = (col as f64 + 0.5, 0.6 * (row as f64 + 0.5));
                if region_at(x, y, 0.03) == Some(Region::Bore(0)) {
                    v.push(luma(rendered(&rgba, x, y).map(f64::from)));
                }
            }
        }
        v.sort_by(f64::total_cmp);
        v
    };
    let spread = bore[bore.len() * 9 / 10] - bore[bore.len() / 10];
    eprintln!("the bore's luma p10 → p90 spread: {spread:.0}");
    let mut bad = Vec::new();
    for (r, _, p, o) in &means {
        if (0..3).any(|k| (o[k] - p[k]).abs() > 15.0) {
            bad.push(format!(
                "{}: {:?} against {:?}",
                r.name(),
                o.map(|v| v.round()),
                p.map(|v| v.round())
            ));
        }
    }
    for (a, _, pa, oa) in &means {
        for (b, _, pb, ob) in &means {
            if luma(*pa) >= luma(*pb) + 10.0 && luma(*oa) <= luma(*ob) {
                bad.push(format!("{} should be lighter than {}", a.name(), b.name()));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
    assert!(spread >= 40.0, "the thread: {spread}");
}

/// One sample of a letter's floor: its face coordinates `(s, z)`, colour and luma.
struct FloorSample {
    s: f64,
    z: f64,
    colour: [f64; 3],
    luma: f64,
}

/// The samples of each lettered face's letters, at the face points (a 240 × 160 grid) inside a
/// letter by more than its wall and fillets (`nuts::face_pieces` through the fitted poses);
/// `sample` gives the colour at screen units `(x, y)`, or `None` to skip the point. With the
/// face's name and the number of grid points inside its letters (skipped ones too).
fn floor_samples(
    sample: &dyn Fn(f64, f64) -> Option<[u8; 3]>,
) -> Vec<(String, Vec<FloorSample>, usize)> {
    use logos::nuts::{FACES, HEIGHT, face_pieces, face_point, letters_distance, poses, project};
    let ps = poses();
    let lim = (std::f64::consts::PI / 6.0).tan();
    FACES
        .iter()
        .map(|face| {
            let pieces = face_pieces(face);
            let mut v = Vec::new();
            let mut total = 0;
            for j in 0..160 {
                let z = -HEIGHT / 2.0 + HEIGHT * (f64::from(j) + 0.5) / 160.0;
                for i in 0..240 {
                    let s = -lim + 2.0 * lim * (f64::from(i) + 0.5) / 240.0;
                    if letters_distance(&pieces, s, z) > -0.012 {
                        continue;
                    }
                    total += 1;
                    let (x, y) = project(ps[face.nut].world(face_point(face.index, s, z, 0.0)));
                    let Some(c) = sample(x, y) else { continue };
                    let colour = c.map(f64::from);
                    v.push(FloorSample {
                        s,
                        z,
                        colour,
                        luma: luma(colour),
                    });
                }
            }
            (face.letters.iter().map(|l| l.ch).collect(), v, total)
        })
        .collect()
}

/// A face's letters' fill: mean colour, the median and 98th-percentile luma (the brightest
/// streaks), the bright area (samples of luma ≥ 120) as a share of the letters' area (`total`
/// grid points: the painting's points that are not classified as letter fill count as not
/// bright) and its centroid.
struct FaceFill {
    mean: [f64; 3],
    p50: f64,
    p98: f64,
    bright: f64,
    centroid: (f64, f64),
}

fn face_fill(v: &[FloorSample], total: usize) -> FaceFill {
    let n = v.len() as f64;
    let mut lums: Vec<f64> = v.iter().map(|p| p.luma).collect();
    lums.sort_by(f64::total_cmp);
    let bright: Vec<&FloorSample> = v.iter().filter(|p| p.luma >= 120.0).collect();
    let nb = bright.len() as f64;
    FaceFill {
        mean: std::array::from_fn(|k| v.iter().map(|p| p.colour[k]).sum::<f64>() / n),
        p50: lums[lums.len() / 2],
        p98: lums[lums.len() * 98 / 100],
        bright: nb / total as f64,
        centroid: if nb > 0.0 {
            (
                bright.iter().map(|p| p.s).sum::<f64>() / nb,
                bright.iter().map(|p| p.z).sum::<f64>() / nb,
            )
        } else {
            (f64::NAN, f64::NAN)
        },
    }
}

/// A streak: the bright samples (luma ≥ 120) within a box about a lamp's painted streak (0.25
/// along its axis, 0.08 across), weighted by how far over 120 they are: their centroid, the
/// direction of their principal axis (degrees from `+s` toward `+z`), the σ along and across
/// it, their peak (p98 luma) and count.
struct Streak {
    centre: (f64, f64),
    axis: f64,
    along: f64,
    across: f64,
    peak: f64,
    count: usize,
}

fn streak(v: &[FloorSample], lamp: &logos::nuts::Lamp) -> Option<Streak> {
    let (ca, sa) = (lamp.axis.to_radians().cos(), lamp.axis.to_radians().sin());
    let pts: Vec<&FloorSample> = v
        .iter()
        .filter(|p| {
            let (ds, dz) = (p.s - lamp.s, p.z - lamp.z);
            p.luma >= 120.0
                && (ds * ca + dz * sa).abs() <= 0.25
                && (dz * ca - ds * sa).abs() <= 0.08
        })
        .collect();
    if pts.len() < 4 {
        return None;
    }
    let w: Vec<f64> = pts.iter().map(|p| p.luma - 119.0).collect();
    let tw: f64 = w.iter().sum();
    let cs = pts.iter().zip(&w).map(|(p, w)| p.s * w).sum::<f64>() / tw;
    let cz = pts.iter().zip(&w).map(|(p, w)| p.z * w).sum::<f64>() / tw;
    let m = |f: &dyn Fn(&FloorSample) -> f64| {
        pts.iter().zip(&w).map(|(p, w)| f(p) * w).sum::<f64>() / tw
    };
    let sxx = m(&|p| (p.s - cs).powi(2));
    let szz = m(&|p| (p.z - cz).powi(2));
    let sxz = m(&|p| (p.s - cs) * (p.z - cz));
    let (tr, det) = (sxx + szz, sxx * szz - sxz * sxz);
    let l1 = tr / 2.0 + (tr * tr / 4.0 - det).max(0.0).sqrt();
    let mut lums: Vec<f64> = pts.iter().map(|p| p.luma).collect();
    lums.sort_by(f64::total_cmp);
    Some(Streak {
        centre: (cs, cz),
        axis: 0.5 * (2.0 * sxz).atan2(sxx - szz).to_degrees(),
        along: l1.sqrt(),
        across: (tr - l1).max(0.0).sqrt(),
        peak: lums[lums.len() * 98 / 100],
        count: pts.len(),
    })
}

/// The painting's letter samples and the render's at tick 358 (the light at the sweep's
/// centre), at the painting's 4:3 framing.
type Floors = Vec<(String, Vec<FloorSample>, usize)>;

fn painted_and_rendered_floors() -> Option<(Floors, Floors)> {
    let gpu = require_adapter()?;
    let mut effect = Logo::endlogo(Style::Smooth);
    let rgba = render(&gpu, &mut effect, 358.0, 640, 480);
    let pic = picture::endlogo().unwrap();
    let painting = floor_samples(&|x, y| {
        let c = painted(&pic, x, y);
        let [r, g, b] = c.map(i32::from);
        let mint = g - r >= 12 && g >= b - 2 && r >= 120;
        let fill = r < 100 && b - r <= 26;
        (mint || fill).then_some(c)
    });
    let ours = floor_samples(&|x, y| Some(rendered(&rgba, x, y)));
    Some((painting, ours))
}

/// Review round 5, the owner: "The original also has some nice highlights in the text." The
/// painting's letter pixels (its dark fill and mint streaks, as `nuts.rs` classifies them)
/// against the render, face by face. Measured on Dozen after ruling R5-E1 (painting → render;
/// the bright area is the share of the letters' whole area, so the painting's unclassified
/// points count as not bright):
///
/// | face | mean colour                      | luma p98   | bright area   |
/// |------|----------------------------------|------------|---------------|
/// | C R  | (43,45,61) → (39,42,53)          | 101 → 93   | 1.1 → 0.8 %   |
/// | E W  | (64,69,81) → (65,70,80)          | 237 → 224  | 9.1 → 8.0 %   |
/// | F U  | (42,44,61) → (38,44,57)          | 92 → 91    | 0 → 0.6 %     |
/// | T U  | (66,71,85) → (59,63,73)          | 200 → 193  | 8.0 → 7.6 %   |
/// | R E  | (51,55,70) → (53,58,72)          | 92 → 80    | 0 → 0 %       |
///
/// The bounds (ruling R5-E1, tightened from round 5's first pass, which allowed 30 %, 20 and 8
/// points): each face's brightest streaks (p98) within 12 % of the painting's where it has
/// streaks (bright area ≥ 1 %) and 15 % where it has only sheens (F U, R E), its mean within
/// 12 a channel, its bright area within 3 points, and where the painting has streaks their
/// centroid within 0.05 apothems of the painted one.
#[test]
fn the_letters_shine_as_painted() {
    let Some((painting, ours)) = painted_and_rendered_floors() else {
        return;
    };
    let mut bad = Vec::new();
    for ((name, p, pt), (_, o, ot)) in painting.iter().zip(&ours) {
        let (p, o) = (face_fill(p, *pt), face_fill(o, *ot));
        eprintln!(
            "{name}: mean ({:.0},{:.0},{:.0}) → ({:.0},{:.0},{:.0}); luma p50 {:.0} → {:.0}, p98 {:.0} → {:.0}; bright {:.1}% → {:.1}% at ({:+.3},{:+.3}) → ({:+.3},{:+.3})",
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
        let p98_bound = if p.bright >= 0.01 { 0.12 } else { 0.15 };
        if (o.p98 / p.p98 - 1.0).abs() > p98_bound {
            bad.push(format!("{name}: p98 {:.0} against {:.0}", o.p98, p.p98));
        }
        if (0..3).any(|k| (o.mean[k] - p.mean[k]).abs() > 12.0) {
            bad.push(format!("{name}: mean {:?} against {:?}", o.mean, p.mean));
        }
        if (o.bright - p.bright).abs() > 0.03 {
            bad.push(format!(
                "{name}: bright {:.3} against {:.3}",
                o.bright, p.bright
            ));
        }
        if p.bright >= 0.01 {
            let d = (o.centroid.0 - p.centroid.0).hypot(o.centroid.1 - p.centroid.1);
            if d > 0.05 {
                bad.push(format!("{name}: the streaks' centroid {d:.3} apothems off"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Review round 5, ruling R5-E1: the painted highlights are crisp, near-white streaks along
/// their strokes, a fraction of a stroke wide, in a softer glow. Each streak's lamp (peak at
/// least 0.3; the sheens stay under luma 120) whose painted streak reaches luma 120 (`streak`):
/// the render's streak within 0.03 apothems of the painted one, its peak (p98) within 12 % of
/// the painted, and, where the painted one is drawn out (σ along at least 1.5 times σ across),
/// drawn out the same way: along an axis within 20° of the painted and at least 1.5 times as
/// long as wide. Measured on Dozen (painting → render): the R's leg 0.004 apothems off, peak
/// 162 → 148; the E's bar 0.004, 249 → 235, axis 2° → 1°, σ 0.072 × 0.013 → 0.048 × 0.008; the
/// W's stroke 0.001, 249 → 250, 63° → 70°; the T's bar 0.023, 249 → 250, 4° → 5°; the U's stem
/// 0.018, 200 → 199, 78° → 92°.
#[test]
fn the_highlights_are_the_paintings_streaks() {
    let Some((painting, ours)) = painted_and_rendered_floors() else {
        return;
    };
    let mut bad = Vec::new();
    for (k, lamp) in logos::nuts::LAMPS.iter().enumerate() {
        if lamp.peak < 0.3 {
            continue;
        }
        let (name, p, _) = &painting[lamp.face];
        let Some(p) = streak(p, lamp) else {
            continue;
        };
        let o = streak(&ours[lamp.face].1, lamp);
        let Some(o) = o else {
            bad.push(format!("lamp {k} ({name}): no streak"));
            continue;
        };
        let d = (o.centre.0 - p.centre.0).hypot(o.centre.1 - p.centre.1);
        let turn = ((o.axis - p.axis + 90.0).rem_euclid(180.0) - 90.0).abs();
        eprintln!(
            "lamp {k} ({name}): at ({:+.3},{:+.3}) → ({:+.3},{:+.3}), {d:.3} off; axis {:+.0}° → {:+.0}°; σ {:.3} × {:.3} → {:.3} × {:.3}; peak {:.0} → {:.0}; {} → {} samples",
            p.centre.0,
            p.centre.1,
            o.centre.0,
            o.centre.1,
            p.axis,
            o.axis,
            p.along,
            p.across,
            o.along,
            o.across,
            p.peak,
            o.peak,
            p.count,
            o.count
        );
        if d > 0.03 {
            bad.push(format!("lamp {k} ({name}): {d:.3} apothems off"));
        }
        if (o.peak / p.peak - 1.0).abs() > 0.12 {
            bad.push(format!(
                "lamp {k} ({name}): peak {:.0} against {:.0}",
                o.peak, p.peak
            ));
        }
        if p.along >= 1.5 * p.across && (turn > 20.0 || o.along < 1.5 * o.across) {
            bad.push(format!(
                "lamp {k} ({name}): axis {:.0}° against {:.0}°, σ {:.3} × {:.3}",
                o.axis, p.axis, o.along, o.across
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

// ---- Review round 6, task "texture" (ruling R6-E1): the owner, "the nuts are very smooth. I
// think some rough texture could help. Maybe bring back just a little bit of the texture in the
// letters too." ----

/// A frame drawn through the effect at `w × h` and tick `t`, and its pixel at screen units.
struct Frame {
    w: usize,
    h: usize,
    view: [f32; 4],
    rgba: Vec<u8>,
}

impl Frame {
    fn draw(gpu: &Gpu, t: f64, w: u32, h: u32) -> Frame {
        let mut effect = Logo::endlogo(Style::Smooth);
        let rgba = render(gpu, &mut effect, t, w, h);
        let view = logos::pass::transform(
            logos::timeline::Kind::End,
            &Framing {
                width: w,
                height: h,
            },
            Style::Smooth,
        );
        Frame {
            w: w as usize,
            h: h as usize,
            view,
            rgba,
        }
    }

    /// The pixel whose square holds screen units `(x, y)`.
    fn pixel(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let v = self.view.map(f64::from);
        ((x - v[2]) / v[0], (y - v[3]) / v[1])
    }

    fn luma(&self, x: usize, y: usize) -> f64 {
        let at = (y.min(self.h - 1) * self.w + x.min(self.w - 1)) * 4;
        luma([0, 1, 2].map(|k| f64::from(self.rgba[at + k])))
    }

    /// The `n × n` patch of lumas whose top left corner is `(x, y)`.
    fn patch(&self, x: usize, y: usize, n: usize) -> Vec<f64> {
        (0..n * n)
            .map(|i| self.luma(x + i % n, y + i / n))
            .collect()
    }
}

/// A patch's fine-scale relief: every value less the mean of its `k × k` neighbourhood, inside
/// the patch's border.
fn high_pass(p: &[f64], n: usize, k: usize) -> Vec<f64> {
    let r = k / 2;
    let mut out = Vec::new();
    for y in r..n - r {
        for x in r..n - r {
            let mut s = 0.0;
            for j in y - r..=y + r {
                for i in x - r..=x + r {
                    s += p[j * n + i];
                }
            }
            out.push(p[y * n + x] - s / (k * k) as f64);
        }
    }
    out
}

fn rms(v: &[f64]) -> f64 {
    (v.iter().map(|x| x * x).sum::<f64>() / v.len() as f64).sqrt()
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// The normalised correlation of two equal-length series.
fn correlation(a: &[f64], b: &[f64]) -> f64 {
    let (ma, mb) = (mean(a), mean(b));
    let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
    for (x, y) in a.iter().zip(b) {
        ab += (x - ma) * (y - mb);
        aa += (x - ma) * (x - ma);
        bb += (y - mb) * (y - mb);
    }
    ab / (aa * bb).sqrt().max(1e-9)
}

/// Points on the nuts' plain metal, away from letters, edges and chamfers: (name, nut, object
/// point). The lit E W face above and below its letters, the dark C R face above its letters,
/// FUTURE's T U face above its letters, and the CREW nut's top end face between the bore and the
/// chamfer, toward the camera.
fn plain_points() -> Vec<(&'static str, usize, [f64; 3])> {
    use logos::nuts::{HEIGHT, face_point};
    let a = 210f64.to_radians();
    vec![
        ("E W above", 0, face_point(4, 0.0, 0.275, 0.0)),
        ("E W below", 0, face_point(4, 0.0, -0.295, 0.0)),
        ("C R above", 0, face_point(3, 0.0, 0.275, 0.0)),
        ("T U above", 1, face_point(4, -0.05, 0.275, 0.0)),
        (
            "CREW end face",
            0,
            [0.78 * a.cos(), 0.78 * a.sin(), HEIGHT / 2.0],
        ),
    ]
}

/// The side of the patches `the_bodies_are_rough_metal` measures, in 4K pixels.
const PATCH: usize = 40;

/// The frames at 3840 × 2160 the texture tests share (tick → frame), drawn once.
fn frame_4k(gpu: &Gpu, t: f64) -> std::sync::Arc<Frame> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static FRAMES: OnceLock<Mutex<HashMap<u64, Arc<Frame>>>> = OnceLock::new();
    let mut m = FRAMES.get_or_init(Default::default).lock().unwrap();
    m.entry(t.to_bits())
        .or_insert_with(|| Arc::new(Frame::draw(gpu, t, 3840, 2160)))
        .clone()
}

/// The top left corner of the `n × n` patch about the projection of nut `nut`'s object point
/// `q` through the camera at tick `t`.
fn patch_at(f: &Frame, t: f64, nut: usize, q: [f64; 3], n: usize) -> (usize, usize) {
    let cam = logos::nuts::Camera::at(t);
    let (x, y) = f.pixel(cam.project(logos::nuts::poses()[nut].world(q)));
    (
        (x - n as f64 / 2.0).round() as usize,
        (y - n as f64 / 2.0).round() as usize,
    )
}

/// The nuts' bodies are rough metal at 4K: inside a plain face, under the lights, the
/// fine-scale relief (each pixel against its 5 × 5 neighbourhood) has an rms of `GRAIN` luma
/// levels, where the smooth round-5 metal had almost none; it stays a texture, never noise
/// louder than the face (at most `GRAIN.1`). And the texture does not shift the faces' tones:
/// the same patch's mean at 960 × 540, where the finest grain has faded out to its mean (and
/// into the highlights' roughness), is the 4K one's within 2.5 levels. (The faces' means against
/// the painting: `the_faces_take_the_paintings_tones`.)
#[test]
fn the_bodies_are_rough_metal() {
    let Some(gpu) = require_adapter() else { return };
    let t = logos::nuts::FIT_TICK;
    let big = frame_4k(&gpu, t);
    let small = Frame::draw(&gpu, t, 960, 540);
    let mut bad = Vec::new();
    for (name, nut, q) in plain_points() {
        let (x, y) = patch_at(&big, t, nut, q, PATCH);
        let p = big.patch(x, y, PATCH);
        let grain = rms(&high_pass(&p, PATCH, 5));
        let (sx, sy) = patch_at(&small, t, nut, q, PATCH / 4);
        let coarse = mean(&small.patch(sx, sy, PATCH / 4));
        let m = mean(&p);
        eprintln!(
            "{name}: 4K patch at ({x},{y}) mean {m:.1}, grain rms {grain:.2}; at 960x540 mean {coarse:.1}"
        );
        if !(GRAIN.0..=GRAIN.1).contains(&grain) {
            bad.push(format!("{name}: grain rms {grain:.2}"));
        }
        if (coarse - m).abs() > 2.5 {
            bad.push(format!("{name}: mean {m:.1} at 4K, {coarse:.1} at 960x540"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The bounds on [`the_bodies_are_rough_metal`]'s grain (rms luma levels at 4K).
const GRAIN: (f64, f64) = (0.6, 6.0);

/// The grain is fixed to the nut, not to the screen: on the lit E W face, the patch tracked by
/// its projection from tick 300 to tick 416 (the camera has moved it many pixels) correlates
/// strongly with the first in its fine-scale relief, and the patch left where the first was
/// does not.
#[test]
fn the_grain_is_fixed_to_the_nut() {
    let Some(gpu) = require_adapter() else { return };
    let (ta, tb) = (300.0, 416.0);
    let (fa, fb) = (frame_4k(&gpu, ta), frame_4k(&gpu, tb));
    let q = logos::nuts::face_point(4, 0.05, 0.275, 0.0);
    let n = PATCH;
    let (ax, ay) = patch_at(&fa, ta, 0, q, n);
    let (bx, by) = patch_at(&fb, tb, 0, q, n);
    let moved = (ax as f64 - bx as f64).hypot(ay as f64 - by as f64);
    let a = high_pass(&fa.patch(ax, ay, n), n, 5);
    // The best within a pixel of the projection (its rounding, the face's slight turn).
    let best = |x0: usize, y0: usize| {
        let mut best = -1f64;
        for j in -1i32..=1 {
            for i in -1i32..=1 {
                let (x, y) = ((x0 as i32 + i) as usize, (y0 as i32 + j) as usize);
                best = best.max(correlation(&a, &high_pass(&fb.patch(x, y, n), n, 5)));
            }
        }
        best
    };
    let tracked = best(bx, by);
    let still = best(ax, ay);
    eprintln!(
        "moved {moved:.1} px; relief correlation tracked {tracked:.3}, left in place {still:.3}"
    );
    assert!(
        moved >= 8.0,
        "the camera moved the patch only {moved:.1} px"
    );
    assert!(tracked >= 0.6, "tracked {tracked:.3}");
    assert!(still <= 0.3, "left in place {still:.3}");
}

/// The letters keep a faint marbling (the owner: "just a little bit of the texture in the
/// letters"): on the floors of C R and T U (away from the streaks), at 4K, the mottling and veins
/// (each pixel's 3 × 3 mean against its 21 × 21 neighbourhood) have an rms of `MARBLE` luma
/// levels: there, but low in contrast (round 4's veins measured about 3–5 times that), and never
/// a streak's brightness. The streaks themselves stay as painted
/// (`the_highlights_are_the_paintings_streaks`, `the_letters_shine_as_painted`).
#[test]
fn the_letters_keep_a_faint_marbling() {
    use logos::nuts::{FACES, LAMPS, face_pieces, face_point, letters_distance, poses};
    let Some(gpu) = require_adapter() else { return };
    let t = logos::nuts::FIT_TICK;
    let f = frame_4k(&gpu, t);
    let cam = logos::nuts::Camera::at(t);
    let mut bad = Vec::new();
    for fi in [0usize, 3] {
        let face = &FACES[fi];
        let pieces = face_pieces(face);
        let mut vals = Vec::new();
        let mut peak = 0f64;
        let mut seen = std::collections::HashSet::new();
        for j in 0..200 {
            for i in 0..300 {
                let s = -0.55 + 1.1 * f64::from(i) / 300.0;
                let z = -0.3 + 0.6 * f64::from(j) / 200.0;
                // Deep in a stroke (its 21 × 21 neighbourhood on the floor) and far from any
                // streak.
                if letters_distance(&pieces, s, z) > -0.03
                    || LAMPS
                        .iter()
                        .any(|l| l.face == fi && (s - l.s).hypot(z - l.z) < 0.15)
                {
                    continue;
                }
                let (x, y) = f.pixel(cam.project(poses()[face.nut].world(face_point(
                    face.index,
                    s,
                    z,
                    logos::nuts::ENGRAVE_DEPTH,
                ))));
                let (x, y) = (x as usize, y as usize);
                if !seen.insert((x, y)) {
                    continue;
                }
                let p = f.patch(x - 10, y - 10, 21);
                let near = mean(&p);
                let mut c = 0.0;
                for b in 9..12 {
                    for a in 9..12 {
                        c += p[b * 21 + a];
                    }
                }
                vals.push(c / 9.0 - near);
                peak = peak.max(p[10 * 21 + 10]);
            }
        }
        let marble = rms(&vals);
        let name: String = face.letters.iter().map(|l| l.ch).collect();
        eprintln!(
            "{name}: {} floor pixels, marbling rms {marble:.2}, brightest {peak:.0}",
            vals.len()
        );
        if !(MARBLE.0..=MARBLE.1).contains(&marble) {
            bad.push(format!("{name}: marbling rms {marble:.2}"));
        }
        if peak >= 120.0 {
            bad.push(format!(
                "{name}: a floor pixel as bright as a streak ({peak:.0})"
            ));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The bounds on [`the_letters_keep_a_faint_marbling`]'s marbling (rms luma levels at 4K).
const MARBLE: (f64, f64) = (1.5, 5.0);

// ---- Review round 6, task "fix" (ruling R6-E1): the CREW bore's right tip twinkled as the
// camera moved. ----

/// A run of frames as lumas, one `Vec` a frame.
type Lumas = std::sync::Arc<Vec<Vec<u8>>>;

/// The frames the twinkle tests count over, as lumas (rounded to levels): 24 frames from tick 330
/// at 120 frames a second (the 31st to the 54th, as the export draws them), at `w × h`, drawn
/// once and shared.
fn frames_from_330(gpu: &Gpu, w: u32, h: u32) -> Lumas {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static RUNS: OnceLock<Mutex<HashMap<(u32, u32), Lumas>>> = OnceLock::new();
    let mut m = RUNS.get_or_init(Default::default).lock().unwrap();
    m.entry((w, h))
        .or_insert_with(|| {
            let mut effect = Logo::endlogo(Style::Smooth);
            Arc::new(
                (30..54)
                    .map(|k| {
                        let t = 330.0 + f64::from(k) * srr_core::TICK_HZ / 120.0;
                        render(gpu, &mut effect, t, w, h)
                            .chunks(4)
                            .map(|p| luma([0, 1, 2].map(|k| f64::from(p[k]))).round() as u8)
                            .collect()
                    })
                    .collect(),
            )
        })
        .clone()
}

/// Counts a window's bounces over a run of frames (lumas): a pixel's luma changing by 10 levels
/// or more one way and then, at its next change of 3 or more, by 10 or more back (a shimmer or a
/// twinkle; a moving camera changes a pixel one way).
fn bounces(frames: &[Vec<u8>], w: usize, (x0, y0, ww, wh): (usize, usize, usize, usize)) -> usize {
    let mut count = 0;
    for y in y0..y0 + wh {
        for x in x0..x0 + ww {
            let at = y * w + x;
            let mut last = 0i32;
            let mut prev = i32::from(frames[0][at]);
            for f in &frames[1..] {
                let v = i32::from(f[at]);
                let d = v - prev;
                prev = v;
                if d.abs() >= 3 {
                    if last.abs() >= 10 && d.abs() >= 10 && d.signum() != last.signum() {
                        count += 1;
                    }
                    last = d;
                }
            }
        }
    }
    count
}

/// The CREW bore's lip does not twinkle as the camera moves: bounces (`bounces`) over the frames
/// from tick 330 (`frames_from_330`), in a window at 3840 × 2160 about the bore's right tip,
/// where the lip, seen almost edge on, is narrower than a pixel, and at 1920 × 1080 about the
/// whole bore, where it is narrower than a pixel all round. Its polished reflection of the sky
/// caught one of a pixel's five samples in one frame and none in the next (`nuts.wgsl`'s
/// `lip_keep`). On Dozen: 100 and 360 before the fix, 2 and 10 after.
#[test]
fn the_bore_lip_does_not_twinkle() {
    let Some(gpu) = require_adapter() else { return };
    let mut bad = Vec::new();
    for (w, h, window, most) in [
        (3840u32, 2160u32, (2000, 1000, 300, 250), LIP_BOUNCES.0),
        (1920, 1080, (400, 480, 700, 150), LIP_BOUNCES.1),
    ] {
        let n = bounces(&frames_from_330(&gpu, w, h), w as usize, window);
        eprintln!("{w}x{h}: {n} bounces in 24 frames in {window:?}");
        if n > most {
            bad.push(format!("{w}x{h}: {n} bounces"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The most [`the_bore_lip_does_not_twinkle`] allows at 3840 × 2160 and at 1920 × 1080.
const LIP_BOUNCES: (usize, usize) = (20, 40);

// ---- Review round 6, task "stability" (ruling R6-E1): the FUTURE bore's thread and the
// letters' rims still twinkled as the camera moved. ----

/// The FUTURE nut's bore, seen from below by the E W face's right edge, does not twinkle: its
/// thread's crests drew thin bright lines, each the polished reflection of the sky on a corner of
/// the profile that the normal's finite differences round by one pixel, so narrower than a pixel
/// at any size, caught by a sample in one frame and missed in the next (`nuts.wgsl`'s
/// `thread_normal`, `bore_light_soft`). Bounces over the frames from tick 330 in that window at
/// 3840 × 2160 and at 1920 × 1080. On Dozen: 306 and 131 before the fix, 24 and 11 after.
#[test]
fn the_future_bore_does_not_twinkle() {
    let Some(gpu) = require_adapter() else { return };
    let mut bad = Vec::new();
    for (w, h, window, most) in [
        (3840u32, 2160u32, (2400, 1100, 500, 250), THREAD_BOUNCES.0),
        (1920, 1080, (1200, 550, 250, 125), THREAD_BOUNCES.1),
    ] {
        let n = bounces(&frames_from_330(&gpu, w, h), w as usize, window);
        eprintln!("{w}x{h}: {n} bounces in 24 frames in {window:?}");
        if n > most {
            bad.push(format!("{w}x{h}: {n} bounces"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The most [`the_future_bore_does_not_twinkle`] allows at 3840 × 2160 and at 1920 × 1080.
const THREAD_BOUNCES: (usize, usize) = (60, 30);

/// The letters' outlines do not crawl: as an outline passes a pixel, its value moves one way.
/// Two faults made it dip and spike instead, and so bounce: the engraving's top fillet changed
/// its shading where its material turns from the body to the letter, two pixels of key-lit
/// satin's terminator against the wall's lighter rim (E W); and an edge pixel's floor samples
/// took the lamps' lobe widened by the normals' spread of its wall samples, a step brighter than
/// the floor beside it (C R). Bounces over the frames from tick 330 at 3840 × 2160 in windows on
/// the E W letters and on C R's R. On Dozen: 961, 703 and 500 before the fix, 38, 11 and 0 after.
#[test]
fn the_letters_outlines_do_not_crawl() {
    let Some(gpu) = require_adapter() else { return };
    let frames = frames_from_330(&gpu, 3840, 2160);
    let mut bad = Vec::new();
    for window in [
        (2000, 1350, 500, 250),
        (1950, 1600, 500, 250),
        (1400, 1625, 500, 250),
    ] {
        let n = bounces(&frames, 3840, window);
        eprintln!("{n} bounces in 24 frames in {window:?}");
        if n > OUTLINE_BOUNCES {
            bad.push(format!("{window:?}: {n} bounces"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The most [`the_letters_outlines_do_not_crawl`] allows in a window.
const OUTLINE_BOUNCES: usize = 60;

/// No part of the frame twinkles: over the frames from tick 330 at 3840 × 2160, every 500 × 250
/// window (at steps of half a window) holds at most [`WINDOW_BOUNCES`] bounces. On Dozen: 974
/// (E W's letters) before the fixes of task "stability", 46 after.
#[test]
fn no_part_of_the_frame_twinkles() {
    let Some(gpu) = require_adapter() else { return };
    let frames = frames_from_330(&gpu, 3840, 2160);
    let mut worst = (0, (0, 0));
    for y in (0..=2160 - 250).step_by(125) {
        for x in (0..=3840 - 500).step_by(250) {
            let n = bounces(&frames, 3840, (x, y, 500, 250));
            worst = worst.max((n, (x, y)));
        }
    }
    eprintln!("the most bounces in a window: {} at {:?}", worst.0, worst.1);
    assert!(worst.0 <= WINDOW_BOUNCES, "{} at {:?}", worst.0, worst.1);
}

/// The most [`no_part_of_the_frame_twinkles`] allows in a window.
const WINDOW_BOUNCES: usize = 60;
