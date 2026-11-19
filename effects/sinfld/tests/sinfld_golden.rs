//! Golden frames of 3DSINFLD (spec §5): ticks 100 (the rise), 500 (the
//! flight), 1046 (the crest's black notch in classic) and 1880 (the sink), in
//! both styles, landscape and portrait, rendered through `SinfldPass` into a
//! 4-sample target, as the player and export create it.

use std::sync::OnceLock;

use sinfld::palette::palette;
use sinfld::pass::{SinfldPass, view_transform};
use sinfld::raster::{Grid, classic};
use sinfld::replay::shown;
use sinfld::timeline::Timeline;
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

fn render(gpu: &Gpu, pass: &mut SinfldPass, tick: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
    let t = timeline();
    let state = t.at(tick, style);
    let frame = framing(w, h);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, t, &state, &frame, style)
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
fn sinfld_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = SinfldPass::new(&gpu, timeline());
    for tick in [100, 500, 1046, 1880] {
        for (style, name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut pass, tick as f64, style, w, h);
                golden::check(&format!("3dsinfld-{tick}-{name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn black_before_the_rise_and_after_the_sink() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = SinfldPass::new(&gpu, timeline());
    for tick in [0.0, 1.5, 20.0, 1990.0, 2014.5, 3000.0] {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let rgba = render(&gpu, &mut pass, tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(is_black),
                    "{tick} {style:?} {w}x{h}: not black"
                );
            }
        }
    }
}

/// At 4:3 (1600×1200) each original cell is 10 × 6 output pixels; its centre
/// is the CPU original mode's palette entry.
#[test]
fn classic_cells_are_the_cpu_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = SinfldPass::new(&gpu, timeline());
    let (w, h) = (1600u32, 1200u32);
    let rgba = render(&gpu, &mut pass, 500.0, Style::Classic, w, h);
    let k = shown(500).unwrap();
    let g = Grid::ORIGINAL;
    let idx = classic(timeline().waves(), &timeline().shots()[k], &g);
    let pal = palette();
    let mut lit = 0;
    for s in 0..200usize {
        for a in 0..160usize {
            let index = idx[s * 160 + a];
            lit += usize::from(index != 0);
            let entry = pal[usize::from(index)];
            let (px, py) = (10 * a + 5, 6 * s + 3);
            let p = &rgba[(py * w as usize + px) * 4..][..3];
            for c in 0..3 {
                let want = display(f32::from(entry[c]));
                assert!(
                    (f32::from(p[c]) - want).abs() <= 1.0,
                    "cell ({a}, {s}) index {index} channel {c}: {} not {want}",
                    p[c]
                );
            }
        }
    }
    assert!(lit > 10_000, "{lit} cells lit");
}

/// 9:16 at tick 500: below reference row 300 is the near foreground (rows
/// to 337), terrain in both styles.
#[test]
fn portrait_shows_foreground_below_the_frame() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = SinfldPass::new(&gpu, timeline());
    let (w, h) = (180u32, 320u32);
    let frame = framing(w, h);
    let (_, eh) = frame.fit_inside(320.0, 240.0);
    let top = 120.0 - eh / 2.0;
    for (style, _) in STYLES {
        let rgba = render(&gpu, &mut pass, 500.0, style, w, h);
        let (mut checked, mut black) = (0usize, 0usize);
        for py in 0..h {
            let row = (top + (f64::from(py) + 0.5) * eh / f64::from(h)) / 1.2;
            if row < 300.0 {
                continue;
            }
            for px in 0..w {
                let p = &rgba[((py * w + px) * 4) as usize..][..3];
                checked += 1;
                black += usize::from(is_black(p));
            }
        }
        assert!(checked > 0);
        match style {
            Style::Classic => assert_eq!(black, 0, "classic: {black} of {checked} black"),
            Style::Smooth => assert!(black * 100 < checked, "smooth: {black} of {checked} black"),
        }
    }
}

#[test]
fn the_grid_texture_follows_the_target() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = SinfldPass::new(&gpu, timeline());
    let first = render(&gpu, &mut pass, 500.0, Style::Classic, 320, 180);
    let before = pass.grid_builds();
    assert_eq!(before, 1);
    render(&gpu, &mut pass, 500.0, Style::Classic, 180, 320);
    let third = render(&gpu, &mut pass, 500.0, Style::Classic, 320, 180);
    assert_eq!(pass.grid_builds() - before, 2, "recreated twice");
    assert!(first == third, "the third frame is the first");
    // Same size, another picture: kept.
    render(&gpu, &mut pass, 900.0, Style::Classic, 320, 180);
    assert_eq!(pass.grid_builds() - before, 2);
}

/// Smooth renders the same instant the same way after other ticks (no state
/// leaks between frames), and in 16:9 the extra columns are terrain, not bars.
#[test]
fn smooth_is_a_function_of_time_and_fills_the_sides() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = SinfldPass::new(&gpu, timeline());
    let cold = render(&gpu, &mut pass, 700.5, Style::Smooth, 320, 180);
    render(&gpu, &mut pass, 1200.0, Style::Smooth, 180, 320);
    render(&gpu, &mut pass, 300.0, Style::Classic, 320, 180);
    let warm = render(&gpu, &mut pass, 700.5, Style::Smooth, 320, 180);
    assert!(cold == warm);
    for (style, _) in STYLES {
        let rgba = render(&gpu, &mut pass, 700.0, style, 320, 180);
        // The bottom row's outer 20 pixels each side: x_ref < −20 or > 346.
        let y = 179usize;
        for x in (0..20).chain(300..320) {
            let p = &rgba[(y * 320 + x) * 4..][..3];
            assert!(!is_black(p), "{style:?} bottom row x {x}: black");
        }
    }
}

#[test]
fn the_view_transform_centres_the_4_3_frame() {
    let ndc = |t: [f32; 4], x: f32, y: f32| (x * t[0] + t[2], y * t[1] + t[3]);
    let t = view_transform(&framing(320, 240));
    assert_eq!(ndc(t, 0.0, 0.0), (-1.0, 1.0));
    assert_eq!(ndc(t, 320.0, 240.0), (1.0, -1.0));
    for (w, h) in SHAPES {
        let t = view_transform(&framing(w, h));
        assert_eq!(ndc(t, 160.0, 120.0), (0.0, 0.0));
    }
    let t = view_transform(&framing(320, 180));
    assert!((ndc(t, -160.0 / 3.0, 0.0).0 + 1.0).abs() < 1e-5);
}

/// Ruling SF8: smooth's night sky at 9:16, tick 500 (fully risen). The top
/// rows are lit but no brighter than 6-bit 3 a channel; the rows just above
/// the horizon (reference row 79.5) are brighter than the top rows. Classic's
/// sky stays black.
#[test]
fn smooth_has_a_dim_night_sky_classic_stays_black() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = SinfldPass::new(&gpu, timeline());
    let (w, h) = (180u32, 320u32);
    let frame = framing(w, h);
    let (_, eh) = frame.fit_inside(320.0, 240.0);
    let top = 120.0 - eh / 2.0;
    let row_of = |py: u32| (top + (f64::from(py) + 0.5) * eh / f64::from(h)) / 1.2;
    let pixel_row = |row: f64| ((row * 1.2 - top) / eh * f64::from(h)) as u32;
    let at = |rgba: &[u8], py: u32| -> Vec<[u8; 3]> {
        (0..w)
            .map(|px| {
                let p = &rgba[((py * w + px) * 4) as usize..][..3];
                [p[0], p[1], p[2]]
            })
            .collect()
    };
    let sum = |rows: &[Vec<[u8; 3]>]| -> u32 {
        rows.iter()
            .flatten()
            .map(|p| p.iter().map(|&c| u32::from(c)).sum::<u32>())
            .sum()
    };
    let max_top = display(3.0) as u8;
    let smooth = render(&gpu, &mut pass, 500.0, Style::Smooth, w, h);
    let top_rows: Vec<_> = (0..4).map(|py| at(&smooth, py)).collect();
    assert!(
        top_rows.iter().flatten().any(|p| !is_black(p)),
        "the top rows are all black"
    );
    for p in top_rows.iter().flatten() {
        assert!(
            p.iter().all(|&c| c <= max_top),
            "top pixel {p:?} above 6-bit 3"
        );
    }
    // Rows 70..75 in 200-line rows: above the horizon and the far hills.
    let near: Vec<_> = (pixel_row(70.0)..pixel_row(75.0))
        .map(|py| {
            assert!(row_of(py) < 79.5);
            at(&smooth, py)
        })
        .collect();
    assert!(
        sum(&near) / near.len() as u32 > sum(&top_rows) / top_rows.len() as u32,
        "the horizon glow is not brighter than the top"
    );
    let classic = render(&gpu, &mut pass, 500.0, Style::Classic, w, h);
    for py in 0..4 {
        assert!(
            at(&classic, py).iter().all(|p| is_black(p)),
            "classic row {py}"
        );
    }
}

/// What a line of pixels does in one channel, in 8-bit codes: its ends, how
/// many steps go against its overall direction, its largest step, and how
/// many different codes it takes.
struct Line {
    first: u8,
    last: u8,
    backward: usize,
    step: i32,
    levels: usize,
}

fn line_of(values: &[u8]) -> Line {
    let v: Vec<i32> = values.iter().map(|&c| i32::from(c)).collect();
    let steps: Vec<i32> = v.windows(2).map(|p| p[1] - p[0]).collect();
    let overall = (v[v.len() - 1] - v[0]).signum();
    let mut levels = values.to_vec();
    levels.sort_unstable();
    levels.dedup();
    Line {
        first: values[0],
        last: values[values.len() - 1],
        backward: steps.iter().filter(|&&d| d * overall < 0).count(),
        step: steps.iter().map(|d| d.abs()).max().unwrap_or(0),
        levels: levels.len(),
    }
}

/// Review round 3, "the same color banding issues that were fixed in
/// PLZPART": smooth's colour has no quantisation of its own. Down one
/// column and along one row of a single hillside at tick 700.86, 1280×720
/// (found in a 3840×2160 export, frame 20 at 2 fps), green and blue each
/// cross 39 to 104 codes: never a step back, never a step of more than one
/// 8-bit code, so every code between the ends is there.
///
/// Before, with 6-bit integer palette entries and one slope a word under the
/// light, the same four lines stepped back 18, 28, 39 and 68 times, by up to
/// 6 codes at a time, and took 67 of 105, 63 of 85, 52 of 53 and 43 of 43
/// codes.
#[test]
fn smooth_gradients_have_no_bands() {
    let Some(gpu) = require_adapter() else { return };
    let mut pass = SinfldPass::new(&gpu, timeline());
    let (w, h) = (1280usize, 720usize);
    let rgba = render(&gpu, &mut pass, 700.86, Style::Smooth, w as u32, h as u32);
    let at = |x: usize, y: usize, c: usize| rgba[(y * w + x) * 4 + c];
    let column = |c: usize| -> Vec<u8> { (400..560).map(|y| at(800, y, c)).collect() };
    let row = |c: usize| -> Vec<u8> { (720..1020).map(|x| at(x, 480, c)).collect() };
    for (name, line) in [
        ("column green", column(1)),
        ("column blue", column(2)),
        ("row green", row(1)),
        ("row blue", row(2)),
    ] {
        let l = line_of(&line);
        let span = (i32::from(l.last) - i32::from(l.first)).unsigned_abs() as usize;
        assert!(span >= 35, "{name}: only {span} codes, not the hillside");
        assert_eq!(l.backward, 0, "{name}: steps back");
        assert_eq!(l.step, 1, "{name}: a step of {} codes", l.step);
        assert_eq!(l.levels, span + 1, "{name}: codes skipped");
    }
    // No red on this hillside.
    assert!((400..560).all(|y| at(800, y, 0) == 0));
}
