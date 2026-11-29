//! Golden frames of the PANICEND full-screen pass (spec §5): ticks 1.5 (the
//! flash; classic's tick 1), 4 (the collapse), 30 (the eroding line) and 61
//! (the dot), in both styles, landscape and portrait, rendered through
//! `PanicendPass` into a 4-sample target as the player and export create it
//! (the pass draws single-sample into the resolved `view`). Also the
//! golden-free checks: classic's cells, the black tick 60, classic's flash
//! and the seam with TECHNO.

use panicend::pass::{PanicendPass, classic_transform};
use panicend::replay::Replay;
use panicend::timeline;
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};
use techno::pass::TechnoPass;
use techno::timeline::Timeline;
use techno::troll::{Picture, decode};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
const TICKS: [(f64, &str); 4] = [(1.5, "1.5"), (4.0, "4"), (30.0, "30"), (61.0, "61")];

struct Rig {
    gpu: Gpu,
    picture: Picture,
    replay: Replay,
    pass: PanicendPass,
}

impl Rig {
    /// The pass as the player builds it: the bundled art in smooth.
    fn new() -> Option<Rig> {
        let gpu = require_adapter()?;
        let picture: Picture = decode().expect("troll");
        let replay = Replay::new(&picture);
        let pass = PanicendPass::new(&gpu, &picture, &replay);
        Some(Rig {
            gpu,
            picture,
            replay,
            pass,
        })
    }

    /// The pass with smooth's troll decoded from its indices (the path
    /// without art).
    fn index() -> Option<Rig> {
        let mut rig = Rig::new()?;
        rig.use_art(None);
        Some(rig)
    }

    /// Swaps in a pass whose smooth troll is `art`, or decoded when `None`,
    /// on the same device.
    fn use_art(&mut self, art: Option<&[u8]>) {
        self.pass = PanicendPass::with_art(&self.gpu, &self.picture, &self.replay, art);
    }

    fn render(&mut self, t: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
        let frame = Framing {
            width: w,
            height: h,
        };
        let (gpu, pass) = (&self.gpu, &mut self.pass);
        render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(gpu, enc, target, t, &frame, style)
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
fn panicend_frames_match_their_goldens() {
    let Some(mut rig) = Rig::new() else { return };
    for (t, name) in TICKS {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let rgba = rig.render(t, style, w, h);
                golden::check(
                    &format!("panicend-{name}-{style_name}-{w}x{h}"),
                    w,
                    h,
                    &rgba,
                );
            }
        }
    }
}

/// At 4:3 a 320×400 cell is 5 × 3 output pixels and a 320×200 cell 5 × 6;
/// each cell centre is the replay's colour, `dac[index]`.
#[test]
fn classic_cells_are_the_replays_colours() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600, 1200);
    for tick in [0i64, 1, 2, 10, 20, 61] {
        let rgba = rig.render(tick as f64, Style::Classic, w, h);
        let f = rig.replay.frame(tick).clone();
        let cell_h = 1200 / f.height;
        for y in 0..f.height {
            for x in 0..f.width {
                let index = usize::from(f.indices[y * f.width + x]);
                let got = pixel(&rgba, w, 5 * x + 2, cell_h * y + cell_h / 2);
                for c in 0..3 {
                    let want = byte(f.dac[3 * index + c]);
                    assert!(
                        (f32::from(got[c]) - want).abs() <= 1.0,
                        "tick {tick} cell ({x}, {y}): {got:?}, index {index}, want {want} in {c}"
                    );
                }
            }
        }
    }
}

/// The output pixel whose centre is nearest cell (x, y)'s centre in a frame
/// of `rows` rows, through classic's transform; `None` outside the output.
fn cell_pixel(
    k: [f32; 4],
    w: u32,
    h: u32,
    rows: usize,
    x: usize,
    y: usize,
) -> Option<(usize, usize)> {
    let cell_units = 240.0 / rows as f32;
    let ux = x as f32 + 0.5;
    let uy = (y as f32 + 0.5) * cell_units;
    let (px, py) = ((ux - k[2]) / k[0], (uy - k[3]) / k[1]);
    let inside = px >= 0.0 && py >= 0.0 && px < w as f32 && py < h as f32;
    inside.then_some((px as usize, py as usize))
}

/// Ruling PE-M2: at ticks 4–20, classic 9:16 shows every lit column of the
/// band and the line (x 40–276), each lit cell in its replay colour.
#[test]
fn classic_9_16_crops_no_lit_column() {
    let Some(mut rig) = Rig::new() else { return };
    // 9:16, wide enough that a cell is about 2 × 2.4 output pixels.
    let (w, h) = (468, 832);
    let k = classic_transform(&Framing {
        width: w,
        height: h,
    });
    let mut span = (usize::MAX, 0);
    for tick in 4..=20i64 {
        let rgba = rig.render(tick as f64, Style::Classic, w, h);
        let f = rig.replay.frame(tick).clone();
        for y in 0..f.height {
            for x in 0..f.width {
                let index = usize::from(f.indices[y * f.width + x]);
                if index == 0 {
                    continue;
                }
                span = (span.0.min(x), span.1.max(x));
                let (px, py) = cell_pixel(k, w, h, f.height, x, y)
                    .unwrap_or_else(|| panic!("tick {tick} cell ({x}, {y}) is cropped"));
                let got = pixel(&rgba, w, px, py);
                for c in 0..3 {
                    let want = byte(f.dac[3 * index + c]);
                    assert!(
                        (f32::from(got[c]) - want).abs() <= 1.0,
                        "tick {tick} cell ({x}, {y}): {got:?}, want {want} in {c}"
                    );
                }
            }
        }
    }
    assert_eq!(span, (40, 276), "the lit span");
}

/// Classic 9:16 at a size where a cell is at least one pixel wide: tick
/// 61's one-cell dot shows, in entry 1's colour, and nothing else is lit.
#[test]
fn classic_9_16_shows_the_dot() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (466, 828);
    let k = classic_transform(&Framing {
        width: w,
        height: h,
    });
    assert!(k[0] <= 1.0, "a unit is {} px", 1.0 / k[0]);
    let rgba = rig.render(61.0, Style::Classic, w, h);
    let f = rig.replay.frame(61).clone();
    let (px, py) = cell_pixel(k, w, h, f.height, 160, 100).expect("the dot's cell");
    let want = [0, 1, 2].map(|c| byte(f.dac[3 + c]) as u8);
    assert_eq!(pixel(&rgba, w, px, py), want);
    assert!(want != [0; 3]);
    let lit = rgba.chunks(4).filter(|p| p[..3] != [0; 3]).count();
    assert!((1..=9).contains(&lit), "{lit} lit pixels");
}

#[test]
fn black_at_tick_60() {
    let Some(mut rig) = Rig::new() else { return };
    for (style, _) in STYLES {
        for (w, h) in SHAPES {
            let rgba = rig.render(60.0, style, w, h);
            assert!(
                rgba.chunks(4).all(|p| p[..3] == [0; 3]),
                "{style:?} {w}x{h}: not all black"
            );
        }
    }
}

/// Classic's tick 1: entry 0 is white, so outside the decimated troll at
/// rows 150–249 the whole output is white (the clamp repeats index 0).
#[test]
fn classic_flash_is_white_outside_the_band() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (320, 180);
    let rgba = rig.render(1.0, Style::Classic, w, h);
    let k = classic_transform(&Framing {
        width: w,
        height: h,
    });
    let mut outside = 0;
    for py in 0..h as usize {
        let row = (((py as f32 + 0.5) * k[1] + k[3]) / 0.6 + 1.0 / 256.0).floor() as i64;
        if (150..250).contains(&row) {
            continue;
        }
        for px in 0..w as usize {
            outside += 1;
            assert_eq!(pixel(&rgba, w, px, py), [255; 3], "({px}, {py}) row {row}");
        }
    }
    assert!(outside > 0);
}

/// Spec success criterion 4: smooth at t = 0 is TECHNO's smooth last frame
/// (tick 3967) within the golden tolerance; also at 1500×1125, where the
/// troll is magnified and both draw its sharp pixels.
#[test]
fn smooth_starts_where_techno_ends() {
    let Some(rig) = Rig::new() else { return };
    let tl = Timeline::new().expect("timeline");
    let techno = TechnoPass::new(&rig.gpu, tl.picture());
    assert_the_seam(rig, techno, &tl, "bundled");
}

/// The seam holds on every path: the troll decoded from its indices in
/// both, and art that is the troll itself (4x, nearest) in both.
#[test]
fn the_seam_holds_with_and_without_art() {
    let Some(rig) = Rig::index() else { return };
    let tl = Timeline::new().expect("timeline");
    let techno = TechnoPass::with_art(&rig.gpu, tl.picture(), None);
    assert_the_seam(rig, techno, &tl, "index");
    let Some(mut rig) = Rig::index() else { return };
    let art = nearest_art(&rig.picture);
    rig.use_art(Some(&art));
    let techno = TechnoPass::with_art(&rig.gpu, tl.picture(), Some(&art));
    assert_the_seam(rig, techno, &tl, "nearest art");
}

/// PANICEND's t = 0 against TECHNO's tick 3967, both smooth.
fn assert_the_seam(mut rig: Rig, mut techno: TechnoPass, tl: &Timeline, what: &str) {
    let scene = tl.at(3967.0, Style::Smooth);
    for (w, h) in SHAPES.into_iter().chain([(1500, 1125)]) {
        let frame = Framing {
            width: w,
            height: h,
        };
        let ours = rig.render(0.0, Style::Smooth, w, h);
        let gpu = &rig.gpu;
        let theirs = render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            techno.draw(gpu, enc, target, &scene, &frame, Style::Smooth)
        });
        assert!(
            ours.chunks(4).any(|p| p[..3] != [0; 3]),
            "{what} {w}x{h}: black"
        );
        let differing = golden::differing_pixels(&ours, &theirs);
        let total = (w * h) as usize;
        assert!(
            differing * 1000 <= total * golden::PIXEL_SHARE_PER_MILLE,
            "{what} {w}x{h}: {differing} of {total} pixels differ"
        );
    }
}

/// Review round 3, "Leave the black border on the image. Same for all
/// static images": the screen TECHNO leaves is the painting on its stage,
/// and that is what collapses. In the band, left and right of the painting's
/// columns 44–276 (and, in a portrait frame, above and below its rows), the
/// squeezed frame is the stage, faded toward white with the rest: the CPU's
/// `Stage::display` at the source position, through the fade (tick 4 has no
/// flash). Before, the painting's edge columns and rows were smeared over
/// those parts of the band (rulings TC4, TC6).
#[test]
fn the_band_squeezes_the_border_too() {
    let Some(mut rig) = Rig::new() else { return };
    let stage = techno::troll::stage(&decode().expect("troll"));
    let t = 4.0;
    let f = timeline::fade(t);
    assert_eq!((f, timeline::flash(t)), (37.0, 0.0));
    for (w, h) in [(1600u32, 900u32), (900, 1600)] {
        let frame = Framing {
            width: w,
            height: h,
        };
        let k = techno::pass::troll_transform(&frame).map(f64::from);
        let lo = [k[2], k[3]];
        let hi = [f64::from(w) * k[0] + k[2], f64::from(h) * k[1] + k[3]];
        let r = timeline::half_rows(&frame);
        let (half, centre) = (timeline::band_half(t, r), timeline::centre(t, r));
        let rgba = rig.render(t, Style::Smooth, w, h);
        // The stage's faded 8-bit value at output column px for source row s.
        let want = |px: usize, s: f64| {
            let x = (px as f64 + 0.5) * k[0] + k[2];
            stage
                .display([x, 0.6 * s], [160.5, 120.0], [116.5, 120.0], lo, hi)
                .map(|d| 255.0 * (f * 63.0 + 63.0 * d * (64.0 - f)) / 64.0 / 63.0)
        };
        let mut checked = 0;
        for py in 0..h as usize {
            // The pixel's rows, wholly inside the band.
            let y = ((py as f64 + 0.5) * k[1] + k[3]) / 0.6;
            let dy = 0.51 * k[1] / 0.6;
            if y - dy < centre - half || y + dy > centre + half {
                continue;
            }
            let s = 200.0 + (y - centre) * r / half;
            let ds = dy * r / half;
            // Stage rows (portrait): the pixel's source rows miss the painting.
            let off_rows = s + ds <= 0.0 || s - ds >= 400.0;
            let in_rows = s - ds >= 0.0 && s + ds <= 400.0;
            for px in 0..w as usize {
                let x = (px as f64 + 0.5) * k[0] + k[2];
                let dx = 0.51 * k[0];
                let off_columns = x + dx <= 44.0 || x - dx >= 277.0;
                if !(off_rows || (in_rows && off_columns)) {
                    continue;
                }
                let (got, want) = (pixel(&rgba, w, px, py), want(px, s));
                for c in 0..3 {
                    assert!(
                        (f64::from(got[c]) - want[c]).abs() <= 3.0,
                        "{w}x{h} ({px}, {py}) source row {s:.1}: {got:?}, stage {want:?}"
                    );
                }
                checked += 1;
            }
        }
        assert!(
            checked > 2000,
            "{w}x{h}: {checked} stage pixels in the band"
        );
    }
}

/// The stage takes the flash as the original's border does (its index 0 is
/// white for tick 1): at 1.5, with the flash full, every pixel of the band
/// outside the painting's columns is white, like the frame around the band.
#[test]
fn the_border_flashes_white_in_the_band() {
    let Some(mut rig) = Rig::new() else { return };
    let t = 1.5;
    assert_eq!(timeline::flash(t), 1.0);
    let (w, h) = (1600u32, 900u32);
    let frame = Framing {
        width: w,
        height: h,
    };
    let k = techno::pass::troll_transform(&frame).map(f64::from);
    let r = timeline::half_rows(&frame);
    let (half, centre) = (timeline::band_half(t, r), timeline::centre(t, r));
    let rgba = rig.render(t, Style::Smooth, w, h);
    let py = ((centre * 0.6 - k[3]) / k[1]) as usize;
    assert!(half * 0.6 / k[1] > 20.0, "the band is {half} rows tall");
    let (mut border, mut painted) = (0, 0);
    for px in 0..w as usize {
        let x = (px as f64 + 0.5) * k[0] + k[2];
        if x + k[0] <= 44.0 || x - k[0] >= 277.0 {
            assert_eq!(pixel(&rgba, w, px, py), [255; 3], "({px}, {py})");
            border += 1;
        } else if (45.0..276.0).contains(&x) {
            painted += usize::from(pixel(&rgba, w, px, py) != [255; 3]);
        }
    }
    assert!(
        border > 500 && painted > 500,
        "{border} border, {painted} painted"
    );
}

/// Sharp pixels in the squeeze (sharp-pixels spec §4.4, ruling SP7): once
/// the band is all box average (m = 1) its columns are still the troll's own.
/// At 1500×1125 a column is 4.6875 output pixels wide; on the band's centre
/// row, two neighbouring output pixels whose footprints both lie inside the
/// same source column are equal. (Catmull-Rom columns vary inside a column.)
#[test]
fn the_squeezed_band_keeps_its_columns() {
    let Some(mut rig) = Rig::index() else { return };
    let (w, h) = (1500u32, 1125u32);
    let frame = Framing {
        width: w,
        height: h,
    };
    let k = techno::pass::troll_transform(&frame).map(f64::from);
    let r = timeline::half_rows(&frame);
    // The first half tick at which the box mix is 1 with a band still at
    // least three output pixels tall.
    let t = (4..=26)
        .map(|i| f64::from(i) * 0.5)
        .find(|&t| {
            let half = timeline::band_half(t, r);
            timeline::mix(half, r) == 1.0 && 2.0 * half * 0.6 / k[1] >= 3.0
        })
        .expect("a time with m = 1 and a band three pixels tall");
    let rgba = rig.render(t, Style::Smooth, w, h);
    let py = ((timeline::centre(t, r) * 0.6 - k[3]) / k[1]).floor() as usize;
    let fx = k[0];
    let column = |px: usize| {
        let sx = (px as f64 + 0.5) * k[0] + k[2];
        let fr = sx - sx.floor();
        let inside = fr >= fx / 2.0 + 0.02 && fr <= 1.0 - fx / 2.0 - 0.02;
        (inside && (45.0..276.0).contains(&sx)).then_some(sx.floor() as i64)
    };
    let mut took_part = vec![false; w as usize];
    for px in 0..w as usize - 1 {
        let (Some(a), Some(b)) = (column(px), column(px + 1)) else {
            continue;
        };
        if a != b {
            continue;
        }
        took_part[px] = true;
        took_part[px + 1] = true;
        let (p, q) = (pixel(&rgba, w, px, py), pixel(&rgba, w, px + 1, py));
        for c in 0..3 {
            assert!(
                p[c].abs_diff(q[c]) <= 1,
                "t {t} row {py}: pixels {px} and {} of column {a} differ: {p:?} vs {q:?}",
                px + 1
            );
        }
    }
    let n = took_part.iter().filter(|&&b| b).count();
    assert!(n * 10 >= w as usize * 4, "{n} of {w} pixels took part");
}

/// The enhancer runs once at construction and again only when the smooth
/// draw's (fade, flash) key changes; the count follows the keys themselves.
#[test]
fn the_fade_reruns_the_enhancer_once_per_change() {
    let Some(mut rig) = Rig::index() else { return };
    let key = |t: f64| (timeline::fade(t) as f32, timeline::flash(t) as f32);
    assert_eq!(rig.pass.runs(), 1);
    let mut last = (0.0f32, 0.0f32);
    let mut expected = 1;
    for t in [0.0, 0.0, 10.0, 10.0, 10.5, 61.0] {
        rig.render(t, Style::Smooth, 320, 180);
        if key(t) != last {
            expected += 1;
            last = key(t);
        }
        assert_eq!(rig.pass.runs(), expected, "t {t}");
    }
    // The fade really moves between 10 and 10.5, and the first draws repeat.
    assert_ne!(key(10.0), key(10.5));
    assert_eq!(key(0.0), (0.0, 0.0));
    assert_eq!(expected, 4);
}

/// A classic draw between two smooth draws neither runs the enhancer nor
/// disturbs the key: the second smooth draw at the same time is a no-op.
#[test]
fn classic_draws_leave_the_enhancer_alone() {
    let Some(mut rig) = Rig::index() else { return };
    rig.render(10.0, Style::Smooth, 320, 180);
    let runs = rig.pass.runs();
    let before = rig.render(10.0, Style::Smooth, 320, 180);
    rig.render(30.0, Style::Classic, 320, 180);
    assert_eq!(rig.pass.runs(), runs);
    let after = rig.render(10.0, Style::Smooth, 320, 180);
    assert_eq!(rig.pass.runs(), runs);
    assert_eq!(before, after);
}

/// The troll's own picture as 4x replacement art (`troll::painted_rgba`).
fn nearest_art(picture: &Picture) -> Vec<u8> {
    srr_picture::art::nearest_png(320, 400, &techno::troll::painted_rgba(picture), 4)
}

/// A square frame where a troll column is 10 output pixels and an
/// unsqueezed row 6 (unit 40 at the left edge).
const SQUARE: (u32, u32) = (2400, 2400);

/// `rgba` (w × h) averaged over kx × ky blocks.
fn reduce(rgba: &[u8], w: u32, h: u32, kx: u32, ky: u32) -> Vec<u8> {
    let (rw, rh) = (w / kx, h / ky);
    let mut out = Vec::with_capacity((rw * rh * 4) as usize);
    for y in 0..rh {
        for x in 0..rw {
            let mut sum = [0u32; 4];
            for dy in 0..ky {
                for dx in 0..kx {
                    let at = (((y * ky + dy) * w + x * kx + dx) * 4) as usize;
                    for (c, v) in sum.iter_mut().enumerate() {
                        *v += u32::from(rgba[at + c]);
                    }
                }
            }
            out.extend(sum.map(|v| (v as f32 / (kx * ky) as f32).round() as u8));
        }
    }
    out
}

/// The times the art tests read: the rest frame, the squeeze's start under
/// the fade (0.5), the flash (1, 1.5), the box filter taking over (m from 0
/// to 1 between about 0.6 and 2), the collapse (3, 4, 8, 12) and the line
/// (20, 30).
const SQUEEZE: [f64; 11] = [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 8.0, 12.0, 20.0, 30.0];

/// The squeeze is coherent with the art: art that is the troll itself (4x,
/// nearest) against the decoded picture through the squeeze, the flash and
/// the fade toward white, in the `SQUARE` frame, both reduced to 10 × 6
/// blocks (a picture pixel at rest). Over the painted columns at most 3 % of
/// the blocks differ by more than 3 levels and none by more than 24, at
/// every time (measured: 2.6 %, worst 18 at rest, where the art is filtered
/// and the index path sharp; worst 21 at 1; from 3 on worst 4 or less): the art's sums are its own texels, so the box filter's band
/// is the art squeezed, and its fade is the palette's. (Before, the sums
/// were the original pixels' and the art was faded in linear light.)
#[test]
fn the_art_path_is_the_index_path() {
    let Some(mut rig) = Rig::index() else { return };
    let (w, h) = SQUARE;
    let index: Vec<Vec<u8>> = SQUEEZE
        .iter()
        .map(|&t| rig.render(t, Style::Smooth, w, h))
        .collect();
    let art = nearest_art(&rig.picture);
    rig.use_art(Some(&art));
    for (&t, index) in SQUEEZE.iter().zip(&index) {
        let rgba = rig.render(t, Style::Smooth, w, h);
        let (a, b) = (reduce(index, w, h, 10, 6), reduce(&rgba, w, h, 10, 6));
        let (mut n, mut off, mut worst) = (0usize, 0usize, 0u8);
        for by in 0..(h / 6) as usize {
            for bx in 0..(w / 10) as usize {
                if !(44..=276).contains(&(bx + 40)) {
                    continue;
                }
                let at = (by * (w / 10) as usize + bx) * 4;
                let d = (0..3).map(|c| a[at + c].abs_diff(b[at + c])).max().unwrap();
                n += 1;
                off += usize::from(d > 3);
                worst = worst.max(d);
            }
        }
        let share = off as f64 / n as f64;
        eprintln!(
            "t {t}: {:.3} % of {n} blocks off by more than 3, worst {worst}",
            100.0 * share
        );
        assert!(
            share <= 0.03 && worst <= 24,
            "t {t}: {share} off, worst {worst}"
        );
    }
}

/// The fade on replacement art is the palette's, `(f·63 + v·(64 − f))/64`
/// on the art's own 6-bit display value (it was a mix toward white in
/// linear light). At t 0.5 (f 1.5, the box filter not yet in) and at rest,
/// every output pixel whose source position is in the middle quarter of a
/// painted pixel on both axes is that pixel's faded palette colour within
/// one 8-bit level, as the index path's is.
#[test]
fn the_art_takes_the_palettes_fade_exactly() {
    let Some(mut rig) = Rig::index() else { return };
    let (w, h) = SQUARE;
    let times = [0.0, 0.5];
    let index: Vec<Vec<u8>> = times
        .iter()
        .map(|&t| rig.render(t, Style::Smooth, w, h))
        .collect();
    let art = nearest_art(&rig.picture);
    rig.use_art(Some(&art));
    let frame = Framing {
        width: w,
        height: h,
    };
    let k = techno::pass::troll_transform(&frame).map(f64::from);
    let r = timeline::half_rows(&frame);
    for (&t, index) in times.iter().zip(&index) {
        let f = timeline::fade(t);
        let (half, centre) = (timeline::band_half(t, r), timeline::centre(t, r));
        assert_eq!(timeline::mix(half, r), 0.0, "t {t}");
        let rgba = rig.render(t, Style::Smooth, w, h);
        let middle = |s: f64| (0.375..0.625).contains(&(s - s.floor()));
        let mut checked = 0;
        for py in (0..h as usize).step_by(2) {
            let y = ((py as f64 + 0.5) * k[1] + k[3]) / 0.6;
            if (y - centre).abs() >= half - 1.0 {
                continue;
            }
            let sy = 200.0 + (y - centre) * r / half;
            if !(0.0..400.0).contains(&sy) || !middle(sy) {
                continue;
            }
            for px in 0..w as usize {
                let sx = (px as f64 + 0.5) * k[0] + k[2];
                if !(44.0..277.0).contains(&sx) || !middle(sx) {
                    continue;
                }
                let index_at = rig.picture.pixels[sy as usize * 320 + sx as usize];
                let entry = rig.picture.palette[usize::from(index_at)];
                let got = pixel(&rgba, w, px, py);
                let theirs = pixel(index, w, px, py);
                for c in 0..3 {
                    let v = (f * 63.0 + f64::from(entry[c]) * (64.0 - f)) / 64.0 / 63.0;
                    let want = (255.0 * srgb::encode(srgb::decode(v as f32))).round();
                    assert!(
                        (f32::from(got[c]) - want).abs() <= 1.0 && got[c].abs_diff(theirs[c]) <= 1,
                        "t {t} ({px}, {py}) source ({sx:.3}, {sy:.3}): art {got:?}, \
                         index {theirs:?}, want {want} in {c}"
                    );
                }
                checked += 1;
            }
        }
        assert!(checked > 20_000, "t {t}: {checked} pixels checked");
    }
}

/// Replacement art has no palette: the enhancer never runs on it.
#[test]
fn art_never_runs_the_enhancer() {
    let Some(mut rig) = Rig::index() else { return };
    let art = nearest_art(&rig.picture);
    rig.use_art(Some(&art));
    for t in [0.0, 1.5, 10.0, 61.0] {
        rig.render(t, Style::Smooth, 320, 180);
    }
    assert_eq!(rig.pass.runs(), 0);
}

/// The squeeze reads the art, not the original pixels: with art that is a
/// different picture (the troll with its colour channels turned, r g b to
/// b r g), the squeezed band at 2, 4 and 8 (box filter weight 1) is that
/// picture's, as the index path draws it from the turned palette. Over the
/// painted columns, on block rows wholly inside the band, at most 1 % of the
/// 10 × 6 blocks differ by more than 3 levels and none by more than 12 (the
/// art's columns are filtered, the index path's sharp). (When the sums were the original pixels', the band
/// turned back into the original's colours as the box filter took over.)
#[test]
fn the_squeeze_reads_the_art_not_the_pixels() {
    let Some(mut rig) = Rig::index() else { return };
    let (w, h) = SQUARE;
    let frame = Framing {
        width: w,
        height: h,
    };
    let mut turned = rig.picture.clone();
    turned.palette = turned.palette.map(|[r, g, b]| [b, r, g]);
    let art = nearest_art(&turned);
    let times = [2.0, 4.0, 8.0];
    let theirs: Vec<Vec<u8>> = {
        let mut pass = PanicendPass::with_art(&rig.gpu, &turned, &rig.replay, None);
        times
            .iter()
            .map(|&t| {
                let gpu = &rig.gpu;
                render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
                    pass.draw(gpu, enc, target, t, &frame, Style::Smooth)
                })
            })
            .collect()
    };
    rig.use_art(Some(&art));
    let k = techno::pass::troll_transform(&frame).map(f64::from);
    let r = timeline::half_rows(&frame);
    for (&t, theirs) in times.iter().zip(&theirs) {
        let (half, centre) = (timeline::band_half(t, r), timeline::centre(t, r));
        assert_eq!(timeline::mix(half, r), 1.0, "t {t}");
        let ours = rig.render(t, Style::Smooth, w, h);
        let (a, b) = (reduce(&ours, w, h, 10, 6), reduce(theirs, w, h, 10, 6));
        let (mut n, mut off, mut worst) = (0usize, 0usize, 0u8);
        for by in 0..(h / 6) as usize {
            let y0 = (6.0 * by as f64 * k[1] + k[3]) / 0.6;
            let y1 = (6.0 * (by + 1) as f64 * k[1] + k[3]) / 0.6;
            if y0 < centre - half || y1 > centre + half {
                continue;
            }
            for bx in 0..(w / 10) as usize {
                if !(45..=275).contains(&(bx + 40)) {
                    continue;
                }
                let at = (by * (w / 10) as usize + bx) * 4;
                let d = (0..3).map(|c| a[at + c].abs_diff(b[at + c])).max().unwrap();
                n += 1;
                off += usize::from(d > 3);
                worst = worst.max(d);
            }
        }
        let share = off as f64 / n as f64;
        eprintln!(
            "t {t}: {n} blocks in the band, {:.3} % off by more than 3, worst {worst}",
            100.0 * share
        );
        assert!(n >= 231, "t {t}: {n} blocks");
        assert!(
            share <= 0.01 && worst <= 12,
            "t {t}: {share} off, worst {worst}"
        );
    }
}
