//! Golden frames of the GLENZ coverage and composite passes (spec §4.6):
//! ticks 740 (the wipe), 850 (the bounce), 1300 (the solid on the plate),
//! 2000 (the red solid growing) and 2700 (both), in both styles, landscape
//! and portrait, rendered through `GlenzPass` into a 4-sample target, as the
//! player and export create it (the pass draws into its resolved `view`).

use std::sync::{Mutex, MutexGuard, PoisonError};

use glenz::geometry;
use glenz::model::TRIANGLES;
use glenz::pass::{GlenzPass, view_transform};
use glenz::timeline::{GlenzState, Phase, Timeline};
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];

/// Runs this binary's GPU tests one at a time, so no other device in the process allocates while
/// one renders. On Dozen (RTX 3090, WSL2) an identical command stream sometimes reads one wrong
/// coverage sample in one 8-pixel run of one row (6 pixels of row 141 at tick 2700, 320×180),
/// depending on depth textures created elsewhere, on this device or another, that nothing here
/// touches: 10 of 250 parallel runs of this binary failed, 0 of 150 with this lock, never on
/// lavapipe. It works around the driver; it is not a fix. See the rulings, "GLENZ flaky test".
fn one_device_at_a_time() -> MutexGuard<'static, ()> {
    static GPU: Mutex<()> = Mutex::new(());
    GPU.lock().unwrap_or_else(PoisonError::into_inner)
}

fn framing(w: u32, h: u32) -> Framing {
    Framing {
        width: w,
        height: h,
    }
}

fn draw(
    gpu: &Gpu,
    pass: &mut GlenzPass,
    state: &GlenzState,
    style: Style,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let frame = framing(w, h);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, state, &frame, style)
    })
}

fn render(
    gpu: &Gpu,
    pass: &mut GlenzPass,
    timeline: &Timeline,
    ticks: f64,
    style: Style,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let state = timeline.at_in(ticks, style, &framing(w, h));
    draw(gpu, pass, &state, style, w, h)
}

/// The 200-line reference row at the centre of output pixel row `py`.
fn reference_row(py: u32, w: u32, h: u32) -> f64 {
    let (_, eh) = framing(w, h).fit_inside(320.0, 240.0);
    ((f64::from(py) + 0.5) / f64::from(h) * eh + 120.0 - eh / 2.0) / 1.2
}

fn is_black(p: &[u8]) -> bool {
    p[..3] == [0, 0, 0]
}

#[test]
fn glenz_frames_match_their_goldens() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let timeline = Timeline::new();
    let mut pass = GlenzPass::new(&gpu);
    for tick in [740, 850, 1300, 2000, 2700] {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut pass, &timeline, tick as f64, style, w, h);
                golden::check(&format!("glenz-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

/// Ruling G1: once the erase is done, nothing of the plate's front edge
/// survives below the band, down to the output's bottom edge.
#[test]
fn the_erase_reaches_the_bottom_in_portrait() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let timeline = Timeline::new();
    let mut pass = GlenzPass::new(&gpu);
    let (w, h) = (180, 320);
    for (style, _) in STYLES {
        let rgba = render(&gpu, &mut pass, &timeline, 1960.0, style, w, h);
        let mut checked = 0;
        for py in 0..h {
            if reference_row(py, w, h) <= 210.0 {
                continue;
            }
            for px in 0..w {
                let at = ((py * w + px) * 4) as usize;
                assert!(
                    is_black(&rgba[at..at + 4]),
                    "{style:?}: pixel ({px}, {py}) is {:?}",
                    &rgba[at..at + 3]
                );
                checked += 1;
            }
        }
        assert!(checked > 10_000, "{checked}");
    }
}

#[test]
fn frames_are_black_before_the_wipe_and_after_the_fade() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let timeline = Timeline::new();
    let mut pass = GlenzPass::new(&gpu);
    for tick in [500.0, 3300.0] {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut pass, &timeline, tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(is_black),
                    "{tick} {style:?} {w}x{h}: not black"
                );
            }
        }
    }
}

#[test]
fn the_plate_shows_under_the_solid() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let timeline = Timeline::new();
    let mut pass = GlenzPass::new(&gpu);
    let (w, h) = (320, 180);
    for (style, _) in STYLES {
        let rgba = render(&gpu, &mut pass, &timeline, 1300.0, style, w, h);
        let row = |py: u32| &rgba[(py * w * 4) as usize..((py + 1) * w * 4) as usize];
        let lit = |rows: std::ops::Range<u32>| {
            rows.flat_map(|py| row(py).chunks(4))
                .filter(|p| !is_black(p))
                .count()
        };
        let fifth = h / 5;
        let bottom = lit(h - fifth..h);
        assert!(
            bottom * 10 > (fifth * w) as usize * 3,
            "{style:?}: {bottom} lit of {}",
            fifth * w
        );
        assert_eq!(lit(0..fifth), 0, "{style:?}: the sky is lit");
    }
}

/// The 6-bit display value `c` as the 8-bit sRGB value the target reads
/// back: `/63`, decoded to linear, encoded again by the tonemap.
fn display(c: f32) -> u8 {
    (srgb::encode(srgb::decode(c / 63.0)) * 255.0).round() as u8
}

/// A state with only the first solid's face 0 (vertices 0, 1, 8) and its
/// mirror face 17 (1, 0, 13) on: every other vertex sits on vertex 8, so
/// every other triangle is degenerate. Face 0's group is base A, face 17's
/// base 0; `backpal[4]` is the back faces' tint, and the low palette is
/// black.
fn one_triangle(reversed: bool) -> GlenzState {
    let (a, b, c) = (
        [100.0, 60.0, 5000.0],
        [220.0, 60.0, 5000.0],
        [160.0, 160.0, 5000.0],
    );
    let (a, b) = if reversed { (b, a) } else { (a, b) };
    let mut points = [c; 14];
    points[0] = a;
    points[1] = b;
    let mut base = [[0.0; 3]; 24];
    base[0] = [40.0, 20.0, 50.0];
    let mut backpal = [[0.0; 3]; 16];
    backpal[4] = [60.0, 32.0, 0.0];
    GlenzState {
        phase: Phase::Main,
        wipe: (0.0, 0.0, 0.0),
        band: (153.0, 200.0),
        erase_row: f64::INFINITY,
        pal: [[0.0; 3]; 16],
        backpal,
        solids: [Some(points), None],
        base,
        group_fade: 1.0,
    }
}

/// Decides the `FrontFace` setting: a triangle whose original `cross` is
/// positive is a front face and shows its group; reversed, it is a back face
/// (bit 2, `backpal[4]/4` under face 17's black group).
#[test]
fn a_front_triangle_is_counted_as_front() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let mut pass = GlenzPass::new(&gpu);
    let (w, h) = (320, 240);
    for (style, _) in STYLES {
        for reversed in [false, true] {
            let state = one_triangle(reversed);
            let cross = geometry::cross(state.solids[0].as_ref().unwrap(), TRIANGLES[0]);
            assert_eq!(cross > 0.0, !reversed);
            let rgba = draw(&gpu, &mut pass, &state, style, w, h);
            // The centroid (160, 93.3) in rows is (160, 112) in pixels at 4:3.
            let at = ((112 * w + 160) * 4) as usize;
            let want = if reversed {
                [display(15.0), display(8.0), display(0.0)]
            } else {
                [display(40.0), display(20.0), display(50.0)]
            };
            let got = &rgba[at..at + 3];
            assert!(
                got.iter().zip(want).all(|(&g, w)| g.abs_diff(w) <= 2),
                "{style:?} reversed {reversed}: {got:?}, want {want:?}"
            );
            // Outside the triangle: black sky.
            assert!(is_black(&rgba[0..4]));
        }
    }
}

#[test]
fn the_coverage_texture_follows_the_target() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let timeline = Timeline::new();
    let mut pass = GlenzPass::new(&gpu);
    for (style, _) in STYLES {
        let builds = pass.coverage_builds();
        let first = render(&gpu, &mut pass, &timeline, 2700.0, style, 320, 180);
        render(&gpu, &mut pass, &timeline, 2700.0, style, 180, 320);
        let third = render(&gpu, &mut pass, &timeline, 2700.0, style, 320, 180);
        assert_eq!(pass.coverage_builds() - builds, 3, "{style:?}");
        assert_eq!(first, third, "{style:?}");
        // Same size and style again: kept.
        render(&gpu, &mut pass, &timeline, 2000.0, style, 320, 180);
        assert_eq!(pass.coverage_builds() - builds, 3, "{style:?}");
    }
}

#[test]
fn the_view_transform_centres_the_4_3_frame() {
    // 4:3: x 0..320 and rows 0..200 span NDC −1..1, y up.
    let t = view_transform(&framing(320, 240));
    let ndc = |x: f32, y: f32| (x * t[0] + t[2], y * t[1] + t[3]);
    assert_eq!(ndc(0.0, 0.0), (-1.0, 1.0));
    assert_eq!(ndc(320.0, 240.0), (1.0, -1.0));
    // 16:9 widens: the frame's sides sit at ±0.75.
    let t = view_transform(&framing(320, 180));
    assert!((0.0 * t[0] + t[2] + 0.75).abs() < 1e-6);
    assert!((240.0 * t[1] + t[3] + 1.0).abs() < 1e-6);
    // 9:16 heightens: the frame's top and bottom at ±(240/568.9).
    let t = view_transform(&framing(180, 320));
    assert!((0.0 * t[0] + t[2] + 1.0).abs() < 1e-6);
    let top = 0.0 * t[1] + t[3];
    assert!((top - 240.0 / (320.0 * 16.0 / 9.0)).abs() < 1e-6, "{top}");
}

/// Smooth's fall-in as drawn (ruling R5-G1): in a frame narrower than 4:3
/// the first solid's drawn bottom edge enters at the frame's top edge during
/// the plate's rest and follows the timeline's projection down, with no
/// jump, through the main loop's first frame (tick 1160).
#[test]
fn in_a_tall_frame_the_drawn_solid_falls_in_from_the_top_edge() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let timeline = Timeline::new();
    let mut pass = GlenzPass::new(&gpu);
    for (w, h) in [(360, 640), (360, 360), (300, 400)] {
        let frame = framing(w, h);
        let (_, eh) = frame.fit_inside(320.0, 240.0);
        // The output row (from the top, in pixels) of 200-line row `row`.
        let to_px = |row: f64| (row * 1.2 - (120.0 - eh / 2.0)) / eh * f64::from(h);
        // Rows wholly above the reference frame's top: only the solid is lit there.
        let sky = (0..h)
            .take_while(|&py| reference_row(py + 1, w, h) < -2.0)
            .count() as u32;
        let first = (0..)
            .map(|i| 1000.0 + f64::from(i) * 0.25)
            .find(|&t| timeline.at_in(t, Style::Smooth, &frame).solids[0].is_some())
            .expect("the solid falls in");
        assert!(first < 1159.0, "{w}x{h}: the fall starts at {first}");
        let mut previous: Option<u32> = None;
        let mut t = first - 1.0;
        while t <= 1170.0 {
            let state = timeline.at_in(t, Style::Smooth, &frame);
            let expected =
                state.solids[0].map(|p| to_px(p.iter().map(|v| v[1]).fold(f64::MIN, f64::max)));
            let rgba = draw(&gpu, &mut pass, &state, Style::Smooth, w, h);
            let lit_row = |py: u32| {
                rgba[(py * w * 4) as usize..((py + 1) * w * 4) as usize]
                    .chunks(4)
                    .any(|p| !is_black(p))
            };
            // The drawn bottom edge: one past the lowest lit row of the sky.
            let drawn = (0..sky).rev().find(|&py| lit_row(py)).map(|py| py + 1);
            match expected {
                Some(e) if e >= 1.0 && e < f64::from(sky) => {
                    let d = drawn.unwrap_or_else(|| panic!("{w}x{h} at {t}: not drawn"));
                    assert!(
                        (f64::from(d) - e).abs() <= 2.0,
                        "{w}x{h} at {t}: drawn to {d}, projected to {e:.1}"
                    );
                    assert!(lit_row(0), "{w}x{h} at {t}: not from the top edge");
                    if let Some(p) = previous {
                        // The lowest corner can rise a little as the solid spins; the
                        // centre's fall is checked in `fall_in.rs`.
                        assert!(d.abs_diff(p) <= 3, "{w}x{h} at {t}: {p} -> {d}");
                    } else {
                        assert!(d <= 3, "{w}x{h} at {t}: enters {d} rows down");
                    }
                    previous = Some(d);
                }
                Some(e) if e < 0.0 => {
                    assert_eq!(drawn, None, "{w}x{h} at {t}: drawn above the frame");
                }
                None => assert_eq!(drawn, None, "{w}x{h} at {t}: lit sky, no solid"),
                _ => {}
            }
            t += 0.25;
        }
        assert!(previous.is_some(), "{w}x{h}: never seen falling");
    }
}
