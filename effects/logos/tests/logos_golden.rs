//! Golden frames of the LOGOS full-screen pass (spec §5): BEGLOGO 20, 100,
//! 171; JPLOGO 40, 100, 235, 300, 635, in both styles; ENDLOGO 96, 300, 576
//! in classic (smooth ENDLOGO is the nuts, `nuts_3d.rs`); landscape and portrait, rendered
//! through `LogoPass` into a 4-sample target
//! as the player and export create it (the pass draws single-sample into the
//! resolved `view`). Smooth BEGLOGO and JPLOGO goldens draw the shipped replacement art, as
//! the parts do (`tests/art.rs`); the other tests here drive the sharp-pixel path, which draws
//! them when no art is bundled. Also the golden-free checks: whites and blacks, classic's
//! cells against the CPU model, the transforms, JPLOGO's portrait flight and
//! entry, and the background outside the pictures.

use logos::fade::{self, Part};
use logos::pass::{LogoPass, entry_scale, transform};
use logos::picture::{self, Picture};
use logos::timeline::{Kind, Timeline};
use srr_core::{Framing, Style};
use srr_gpu::golden::{SHAPES, dark_bands, display6, pixel};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const KINDS: [Kind; 3] = [Kind::Beg, Kind::Jp, Kind::End];

fn load(kind: Kind) -> Picture {
    match kind {
        Kind::Beg => picture::beglogo(),
        Kind::Jp => picture::jplogo_strip(),
        Kind::End => picture::endlogo(),
    }
    .expect("picture")
}

struct Part3 {
    kind: Kind,
    style: Style,
    picture: Picture,
    timeline: Timeline,
    pass: LogoPass,
}

/// One pass per part and style the pass draws: ENDLOGO's smooth frames are the nuts
/// (`nuts_3d.rs`), so ENDLOGO's pass draws in classic only. No pass has replacement art, so the
/// smooth pictures take the index path whatever `assets/art` holds
/// (`replacement_art_draws_as_the_picture` checks the art path).
struct Rig {
    gpu: Gpu,
    parts: Vec<Part3>,
}

impl Rig {
    fn new() -> Option<Rig> {
        let gpu = require_adapter()?;
        let mut parts = Vec::new();
        for kind in KINDS {
            for &style in pass_styles(kind) {
                let picture = load(kind);
                let timeline = Timeline::new(kind, &picture);
                let pass = LogoPass::new(&gpu, kind, &picture, style, None);
                parts.push(Part3 {
                    kind,
                    style,
                    picture,
                    timeline,
                    pass,
                });
            }
        }
        Some(Rig { gpu, parts })
    }

    fn part(&mut self, kind: Kind, style: Style) -> &mut Part3 {
        find(&mut self.parts, kind, style)
    }

    fn render(&mut self, kind: Kind, t: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
        let Rig { gpu, parts } = self;
        let part = find(parts, kind, style);
        render_part(gpu, &part.timeline, &mut part.pass, t, style, w, h)
    }
}

fn find(parts: &mut [Part3], kind: Kind, style: Style) -> &mut Part3 {
    parts
        .iter_mut()
        .find(|p| p.kind == kind && p.style == style)
        .unwrap()
}

/// `pass` drawing `timeline` at `t` into a `w`×`h` target.
fn render_part(
    gpu: &Gpu,
    timeline: &Timeline,
    pass: &mut LogoPass,
    t: f64,
    style: Style,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let frame = Framing::new(w, h);
    let state = timeline.at(t, style);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &state, &frame)
    })
}

/// The styles the pass draws `kind` in.
fn pass_styles(kind: Kind) -> &'static [Style] {
    match kind {
        Kind::End => &[Style::Classic],
        _ => &Style::ALL,
    }
}

#[test]
fn logos_frames_match_their_goldens() {
    let Some(mut rig) = Rig::new() else { return };
    let ticks: [(Kind, &[i64]); 3] = [
        (Kind::Beg, &[20, 100, 171]),
        (Kind::Jp, &[40, 100, 235, 300, 635]),
        (Kind::End, &[96, 300, 576]),
    ];
    for (kind, ticks) in ticks {
        // The pass with the bundled art, as the part builds it (`Logo`).
        let picture = load(kind);
        let timeline = Timeline::new(kind, &picture);
        let mut with_art = (kind != Kind::End).then(|| {
            let art = srr_picture::art::lookup(kind.name());
            LogoPass::new(&rig.gpu, kind, &picture, Style::Smooth, art)
        });
        for &tick in ticks {
            for &style in pass_styles(kind) {
                for (w, h) in SHAPES {
                    let rgba = match (style, with_art.as_mut()) {
                        (Style::Smooth, Some(pass)) => {
                            render_part(&rig.gpu, &timeline, pass, tick as f64, style, w, h)
                        }
                        _ => rig.render(kind, tick as f64, style, w, h),
                    };
                    golden::check(
                        &format!("{}-{tick}-{style}-{w}x{h}", kind.name()),
                        w,
                        h,
                        &rgba,
                    );
                }
            }
        }
    }
}

/// Smooth BEGLOGO's enhancer runs once at construction (Held) and again only
/// when the smooth fade's (kind, c) changes.
#[test]
fn smooth_reruns_the_enhancer_only_when_the_fade_changes() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (160, 90);
    let runs = |rig: &mut Rig| rig.part(Kind::Beg, Style::Smooth).pass.runs();
    assert_eq!(runs(&mut rig), 1);
    rig.render(Kind::Beg, 300.0, Style::Smooth, w, h);
    rig.render(Kind::Beg, 300.0, Style::Smooth, w, h);
    assert_eq!(runs(&mut rig), 1, "Held does not re-run");
    rig.render(Kind::Beg, 100.0, Style::Smooth, w, h);
    assert_eq!(runs(&mut rig), 2, "In (c = 58) runs");
    rig.render(Kind::Beg, 100.0, Style::Smooth, w, h);
    assert_eq!(runs(&mut rig), 2, "same fade, no run");
}

/// Only smooth BEGLOGO and JPLOGO decode a smooth picture, once at construction; the classic
/// passes and ENDLOGO's (classic only: smooth ENDLOGO is the nuts) decode none.
#[test]
fn only_the_smooth_pictures_are_decoded() {
    let Some(mut rig) = Rig::new() else { return };
    rig.render(Kind::End, 300.0, Style::Classic, 160, 90);
    rig.render(Kind::Beg, 100.0, Style::Classic, 160, 90);
    for kind in KINDS {
        for &style in pass_styles(kind) {
            let want = u32::from(style == Style::Smooth);
            assert_eq!(
                rig.part(kind, style).pass.runs(),
                want,
                "{kind:?} {style:?}"
            );
        }
    }
}

/// Smooth BEGLOGO with replacement art: its own picture enlarged ×2 as a PNG is drawn where and
/// as the index path draws the picture, held and fading in: every 16 × 16 block of a 640 × 480
/// frame has the same mean within 2/255 (pixel by pixel the two differ at the picture's edges,
/// which art, always filtered, softens). The enhancer never runs for art.
#[test]
fn replacement_art_draws_as_the_picture() {
    let Some(gpu) = require_adapter() else { return };
    let pic = load(Kind::Beg);
    let rgba: Vec<[u8; 4]> = pic
        .pixels
        .iter()
        .map(|&i| {
            let c =
                pic.palette[usize::from(i)].map(|v| (f32::from(v) * 255.0 / 63.0).round() as u8);
            [c[0], c[1], c[2], 255]
        })
        .collect();
    let png = srr_picture::art::nearest_png(320, 400, &rgba, 2);
    let timeline = Timeline::new(Kind::Beg, &pic);
    let mut art = LogoPass::new(&gpu, Kind::Beg, &pic, Style::Smooth, Some(&png));
    let mut index = LogoPass::new(&gpu, Kind::Beg, &pic, Style::Smooth, None);
    let (w, h) = (640, 480);
    for t in [300.0, 100.0] {
        let a = render_part(&gpu, &timeline, &mut art, t, Style::Smooth, w, h);
        let b = render_part(&gpu, &timeline, &mut index, t, Style::Smooth, w, h);
        let block = |rgba: &[u8]| golden::reduce(rgba, w, h, 16, 16);
        let (share, worst) = golden::differ(&block(&a), &block(&b), 2, |_| true);
        assert!(
            worst <= 2,
            "tick {t}: {:.1}% of the blocks over 2/255, worst {worst}",
            share * 100.0
        );
    }
    assert_eq!(art.runs(), 0, "art is not decoded");
}

#[test]
fn whites_and_blacks() {
    let Some(mut rig) = Rig::new() else { return };
    let cases = [
        (Kind::Beg, 10.0, 255u8),
        (Kind::End, 20.0, 255),
        (Kind::End, 607.0, 0),
        (Kind::Jp, 0.0, 0),
    ];
    for (kind, t, want) in cases {
        for &style in pass_styles(kind) {
            for (w, h) in SHAPES {
                let rgba = rig.render(kind, t, style, w, h);
                let bad = rgba
                    .chunks(4)
                    .position(|p| p[..3].iter().any(|&c| c != want));
                assert_eq!(
                    bad,
                    None,
                    "{} {t} {style} {w}x{h}: not all {want}",
                    kind.name()
                );
            }
        }
    }
}

/// At 4:3 (1600×1200) a 320×400 cell is 5 × 3 output pixels; each cell
/// centre is the CPU model's colour.
#[test]
fn classic_cells_are_the_cpu_model() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600u32, 1200u32);
    let cases = [
        (Kind::Beg, 100i64),
        (Kind::End, 576),
        (Kind::Jp, 235),
        (Kind::Jp, 435),
    ];
    for (kind, tick) in cases {
        let rgba = rig.render(kind, tick as f64, Style::Classic, w, h);
        let part = rig.part(kind, Style::Classic);
        let (indices, dac) = match kind {
            Kind::Beg | Kind::End => {
                let p = if kind == Kind::Beg {
                    Part::Beg
                } else {
                    Part::End
                };
                (
                    part.picture.pixels.clone(),
                    fade::classic(p, &part.picture, tick),
                )
            }
            Kind::Jp => {
                let logos::timeline::Timeline::Jelly(jelly) = &part.timeline else {
                    unreachable!()
                };
                (
                    jelly.classic_indices(&part.picture, tick),
                    part.picture.palette,
                )
            }
        };
        for y in 0..400usize {
            for x in 0..320usize {
                let index = usize::from(indices[y * 320 + x]);
                let got = pixel(&rgba, w, 5 * x + 2, 3 * y + 1);
                for c in 0..3 {
                    let want = display6(f32::from(dac[index][c]));
                    assert!(
                        (f32::from(got[c]) - want).abs() <= 1.0,
                        "{} {tick} cell ({x}, {y}): {got:?}, index {index}, want {want} in {c}",
                        kind.name()
                    );
                }
            }
        }
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

/// The output's edges in units: (left, right, top, bottom).
fn edges(kind: Kind, w: u32, h: u32, style: Style) -> (f64, f64, f64, f64) {
    let k = transform(kind, &Framing::new(w, h), style).map(f64::from);
    (
        k[2],
        f64::from(w) * k[0] + k[2],
        k[3],
        f64::from(h) * k[1] + k[3],
    )
}

#[test]
fn the_transforms() {
    // BEGLOGO at 4:3 is exactly the 320×240 units.
    for (w, h) in [(320, 240), (1600, 1200), (640, 480)] {
        let (l, r, t, b) = edges(Kind::Beg, w, h, Style::Smooth);
        assert!(close(l, 0.0) && close(r, 320.0), "{w}x{h}: {l} {r}");
        assert!(close(t, 0.0) && close(b, 240.0), "{w}x{h}: {t} {b}");
    }
    // ENDLOGO 9:16 spans the painted columns 12–306; 16:9 is centred on 160.
    let (l, r, t, b) = edges(Kind::End, 180, 320, Style::Smooth);
    assert!(close(l, 12.0) && close(r, 306.0), "{l} {r}");
    assert!(close((t + b) / 2.0, 120.0), "{t} {b}");
    let (l, r, t, b) = edges(Kind::End, 320, 180, Style::Smooth);
    assert!(close((l + r) / 2.0, 160.0) && close(t, 0.0) && close(b, 240.0));
    // JPLOGO classic: the bottom edge is row 400 (unit 240), the floor;
    // 9:16's top is row −311.11, 16:9's row 0; both centred on x 160.
    let (l, r, t, b) = edges(Kind::Jp, 180, 320, Style::Classic);
    assert!(close(b / 0.6, 400.0), "{b}");
    assert!(close(t / 0.6, -311.111), "{t}");
    assert!(close(l, 40.0) && close(r, 280.0), "{l} {r}");
    // JPLOGO smooth: the picture at rest, rows 0–400, is
    // centred. 9:16 shows rows −155.56 to 555.56, the floor mid-frame.
    let (l, r, t, b) = edges(Kind::Jp, 180, 320, Style::Smooth);
    assert!(
        close(t / 0.6, -155.556) && close(b / 0.6, 555.556),
        "{t} {b}"
    );
    assert!(close((t + b) / 2.0 / 0.6, 200.0));
    assert!(close(l, 40.0) && close(r, 280.0), "{l} {r}");
    // A frame no taller than it is wide shows rows 0–400 in both styles:
    // centred is on the floor there, and smooth's transform is classic's.
    for (w, h) in [(320, 180), (320, 240), (240, 240), (3840, 2160)] {
        for style in [Style::Classic, Style::Smooth] {
            let (l, r, t, b) = edges(Kind::Jp, w, h, style);
            assert!(close(t / 0.6, 0.0) && close(b / 0.6, 400.0), "{t} {b}");
            assert!(close((l + r) / 2.0, 160.0));
            assert!(close(entry_scale(&Framing::new(w, h), style), 1.0));
        }
        assert_eq!(
            transform(Kind::Jp, &Framing::new(w, h), Style::Smooth),
            transform(Kind::Jp, &Framing::new(w, h), Style::Classic)
        );
    }
    // The pictures' transforms do not depend on the style.
    for kind in [Kind::Beg, Kind::End] {
        for (w, h) in [(320, 180), (180, 320)] {
            assert_eq!(
                transform(kind, &Framing::new(w, h), Style::Smooth),
                transform(kind, &Framing::new(w, h), Style::Classic)
            );
        }
    }
    // Square output units in every case.
    for kind in KINDS {
        for (w, h) in [(320, 180), (180, 320), (3840, 2160), (2160, 3840)] {
            for style in [Style::Classic, Style::Smooth] {
                let k = transform(kind, &Framing::new(w, h), style);
                assert!((k[0] - k[1]).abs() < 1e-6, "{kind:?} {w}x{h}");
            }
        }
    }
    // The entry's scale: the rows from the frame's top to the floor, over
    // the picture's 400. Classic 9:16: 711.11/400. Smooth 9:16: 555.56/400.
    assert!(close(
        entry_scale(&Framing::new(180, 320), Style::Classic),
        1.778
    ));
    assert!(close(
        entry_scale(&Framing::new(180, 320), Style::Smooth),
        1.389
    ));
}

/// The first and last output rows holding a pixel of the picture (brighter
/// than the stage can be), and the same for columns.
fn picture_box(rgba: &[u8], w: u32, h: u32) -> (usize, usize, usize, usize) {
    let lit = |x: usize, y: usize| pixel(rgba, w, x, y).iter().any(|&c| c > 64);
    let rows: Vec<usize> = (0..h as usize)
        .filter(|&y| (0..w as usize).any(|x| lit(x, y)))
        .collect();
    let columns: Vec<usize> = (0..w as usize)
        .filter(|&x| (0..h as usize).any(|y| lit(x, y)))
        .collect();
    (
        rows[0],
        *rows.last().unwrap(),
        columns[0],
        *columns.last().unwrap(),
    )
}

/// Once smooth's jelly has settled (from tick 464) its picture is centred in
/// a portrait frame, as far from the top edge as from the bottom, within a
/// pixel, rather than standing on the bottom edge with the frame empty above.
#[test]
fn the_settled_picture_is_centred_in_portrait() {
    let Some(mut rig) = Rig::new() else { return };
    for (w, h) in [(180u32, 320u32), (360, 640), (300, 400)] {
        for tick in [464.0, 700.0] {
            let rgba = rig.render(Kind::Jp, tick, Style::Smooth, w, h);
            let (top, bottom, left, right) = picture_box(&rgba, w, h);
            let (above, below) = (top as i64, i64::from(h) - 1 - bottom as i64);
            assert!(
                (above - below).abs() <= 1,
                "{w}x{h} tick {tick}: {above} rows above the picture, {below} below"
            );
            assert!(above > 20, "{w}x{h}: only {above} rows above");
            // Still the whole picture at the fit's scale: 400 rows of 0.6
            // units and 185 columns, centred on x 160.5.
            let k = f64::from(transform(Kind::Jp, &Framing::new(w, h), Style::Smooth)[0]);
            let tall = (bottom - top + 1) as f64;
            assert!((tall - 240.0 / k).abs() <= 1.5, "{w}x{h}: {tall} rows");
            let wide = (right - left + 1) as f64;
            assert!((wide - 185.0 / k).abs() <= 1.5, "{w}x{h}: {wide} columns");
            let (beside_l, beside_r) = (left as i64, i64::from(w) - 1 - right as i64);
            assert!((beside_l - beside_r).abs() <= 2, "{beside_l} {beside_r}");
        }
    }
}

/// Classic keeps the original's floor: at rest in 9:16 its picture stands on
/// the frame's bottom edge.
#[test]
fn the_classic_picture_rests_on_the_bottom_edge() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (180u32, 320u32);
    let rgba = rig.render(Kind::Jp, 700.0, Style::Classic, w, h);
    let (top, bottom, ..) = picture_box(&rgba, w, h);
    assert_eq!(bottom, h as usize - 1);
    assert!((139..=141).contains(&top), "top row {top}");
}

/// In a frame no taller than it is wide the settled picture fills the
/// height in both styles.
#[test]
fn the_settled_picture_fills_a_landscape_frame() {
    let Some(mut rig) = Rig::new() else { return };
    for (w, h) in [(320u32, 180u32), (320, 240), (240, 240)] {
        for style in Style::ALL {
            let rgba = rig.render(Kind::Jp, 700.0, style, w, h);
            let (top, bottom, ..) = picture_box(&rgba, w, h);
            assert_eq!((top, bottom), (0, h as usize - 1), "{style:?} {w}x{h}");
        }
    }
}

/// The portrait entry keeps its timing with the floor mid-frame: at tick 0
/// the picture is wholly above a portrait frame, it is all inside the frame
/// and on the floor by tick 84, and the spring then lifts its top above row
/// 0 without leaving the frame (the top reaches row −132 at tick 175, the
/// frame's top edge is row −155.56).
#[test]
fn the_portrait_entry_lands_on_the_centred_floor() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (180u32, 320u32);
    let rgba = rig.render(Kind::Jp, 0.0, Style::Smooth, w, h);
    let lit = rgba.chunks(4).filter(|p| p[..3].iter().any(|&c| c > 64));
    assert_eq!(lit.count(), 0, "the picture shows at tick 0");
    let rest = picture_box(&rig.render(Kind::Jp, 700.0, Style::Smooth, w, h), w, h);
    let landed = picture_box(&rig.render(Kind::Jp, 84.0, Style::Smooth, w, h), w, h);
    assert_eq!(landed, rest, "tick 84 is the rest position");
    let (above, below) = (landed.0 as i64, i64::from(h) - 1 - landed.1 as i64);
    assert!(
        (above - below).abs() <= 1,
        "landed {above} above, {below} below"
    );
    // The floor holds through the bounce: the picture never passes it.
    for tick in (84..=464).step_by(10) {
        let (_, bottom, ..) = picture_box(
            &rig.render(Kind::Jp, f64::from(tick), Style::Smooth, w, h),
            w,
            h,
        );
        assert!(bottom <= rest.1, "tick {tick}: bottom row {bottom}");
    }
    let (top, bottom, ..) = picture_box(&rig.render(Kind::Jp, 175.0, Style::Smooth, w, h), w, h);
    assert!(top > 0 && top < rest.0 - 40, "top row {top} at tick 175");
    assert!(bottom < rest.1 - 30, "bottom row {bottom} at tick 175");
}

/// Pixels of output row y brighter than smooth JPLOGO's ambient backdrop
/// can be (its gain is 0.2 of display brightness: at most 51/255), so only
/// the picture counts.
fn ink(rgba: &[u8], w: u32, y: usize) -> usize {
    (0..w as usize)
        .filter(|&x| pixel(rgba, w, x, y).iter().any(|&c| c > 64))
        .count()
}

/// The output row where smooth JPLOGO's row 0 falls in 9:16.
fn row_zero(w: u32, h: u32) -> usize {
    let k = transform(Kind::Jp, &Framing::new(w, h), Style::Smooth);
    (-f64::from(k[3]) / f64::from(k[1])).floor() as usize
}

#[test]
fn the_jelly_flies_above_in_portrait() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (180, 320);
    let rgba = rig.render(Kind::Jp, 175.0, Style::Smooth, w, h);
    let zero = row_zero(w, h);
    let above: usize = (0..zero.saturating_sub(2)).map(|y| ink(&rgba, w, y)).sum();
    assert!(above > 0, "no ink above row 0 (output row {zero})");
}

#[test]
fn the_portrait_entry_reaches_the_top() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (180, 320);
    for style in Style::ALL {
        let rgba = rig.render(Kind::Jp, 40.0, style, w, h);
        assert!(ink(&rgba, w, 0) > 0, "{style}: no ink in the top row");
    }
}

/// Smooth JPLOGO has no black stage (the backdrop fills it). In held frames no
/// full-width row band over 2% of the height, and no full-height column band
/// over 2% of the width, is uniformly below 4/255, in 16:9 and 9:16. Classic
/// keeps the original's black stage.
#[test]
fn smooth_jplogo_has_no_black_stage() {
    let Some(mut rig) = Rig::new() else { return };
    for (w, h) in [(640u32, 360u32), (360, 640)] {
        for t in [175.0, 300.0, 635.0] {
            let rgba = rig.render(Kind::Jp, t, Style::Smooth, w, h);
            let (rows, cols) = dark_bands(&rgba, w, h);
            assert!(
                rows * 50 <= h as usize && cols * 50 <= w as usize,
                "jplogo {t} smooth {w}x{h}: black rows {rows}, columns {cols}"
            );
        }
        let rgba = rig.render(Kind::Jp, 635.0, Style::Classic, w, h);
        let (rows, cols) = dark_bands(&rgba, w, h);
        assert!(
            rows + cols > 0,
            "jplogo 635 classic {w}x{h}: no black stage"
        );
    }
}

/// The backdrop follows the jelly without a jump, across the
/// entry's landing and the start of doit: a backdrop pixel (the output's
/// top-left corner) changes by at most 2/255 per 1/10 tick over ticks 80–90.
#[test]
fn the_backdrop_is_continuous_in_time() {
    let Some(mut rig) = Rig::new() else { return };
    for (w, h) in SHAPES {
        let mut last: Option<[u8; 3]> = None;
        for i in 0..=100 {
            let t = 80.0 + f64::from(i) / 10.0;
            let p = pixel(&rig.render(Kind::Jp, t, Style::Smooth, w, h), w, 0, 0);
            if let Some(q) = last {
                let d = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap();
                assert!(d <= 2, "{w}x{h} at {t}: {q:?} -> {p:?}");
            }
            last = Some(p);
        }
    }
}

#[test]
fn outside_the_picture_is_its_background() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (320u32, 180u32);
    for style in Style::ALL {
        // BEGLOGO at 171: the leftmost 20 columns are white (no mist streaks).
        let rgba = rig.render(Kind::Beg, 171.0, style, w, h);
        for y in 0..h as usize {
            for x in 0..20 {
                assert_eq!(
                    pixel(&rgba, w, x, y),
                    [255; 3],
                    "beglogo {style} ({x}, {y})"
                );
            }
        }
    }
    // ENDLOGO (classic; smooth is the nuts) at 300: the side columns are black.
    let style = Style::Classic;
    let rgba = rig.render(Kind::End, 300.0, style, w, h);
    let (l, _, _, _) = edges(Kind::End, w, h, style);
    let k = transform(Kind::End, &Framing::new(w, h), style);
    // Output columns left of unit 12 and right of 306.
    let left = ((12.0 - l) / f64::from(k[0])).floor() as usize;
    for y in 0..h as usize {
        for x in (0..left).chain(w as usize - left..w as usize) {
            assert_eq!(pixel(&rgba, w, x, y), [0; 3], "endlogo classic ({x}, {y})");
        }
    }
}

/// Whether a source position's fraction `f` keeps a footprint of `w` source
/// pixels inside one source pixel, with 0.02 to spare (the interior rule).
fn interior(position: f64, w: f64) -> bool {
    let f = position - position.floor();
    f >= w / 2.0 + 0.02 && f <= 1.0 - w / 2.0 - 0.02
}

/// Sharp pixels (sharp-pixels spec §4.1): at 1500×1125 (4.6875 px a column,
/// 2.8125 a row) every output pixel whose footprint lies inside one picture
/// pixel is that pixel's palette colour, in BEGLOGO held.
#[test]
fn smooth_pixels_are_the_picture() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1500u32, 1125u32);
    let (kind, part) = (Kind::Beg, Part::Beg);
    assert_eq!(fade::smooth_c(part, 300.0).kind, fade::Kind::Held);
    let rgba = rig.render(kind, 300.0, Style::Smooth, w, h);
    let pic = &rig.part(kind, Style::Smooth).picture;
    let k = transform(kind, &Framing::new(w, h), Style::Smooth).map(f64::from);
    let (fx, fy) = (k[0], k[1] / 0.6);
    let (mut area, mut checked) = (0usize, 0usize);
    for y in 0..h as usize {
        for x in 0..w as usize {
            let sx = (x as f64 + 0.5) * k[0] + k[2];
            let sy = ((y as f64 + 0.5) * k[1] + k[3]) / 0.6;
            if !(0.0..320.0).contains(&sx) || !(0.0..400.0).contains(&sy) {
                continue;
            }
            area += 1;
            if !interior(sx, fx) || !interior(sy, fy) {
                continue;
            }
            checked += 1;
            let index = usize::from(pic.pixels[sy as usize * 320 + sx as usize]);
            let got = pixel(&rgba, w, x, y);
            for c in 0..3 {
                let want = display6(f32::from(pic.palette[index][c]));
                assert!(
                    (f32::from(got[c]) - want).abs() <= 2.0,
                    "{} ({x}, {y}) source ({sx:.3}, {sy:.3}): {got:?}, want {want} in {c}",
                    kind.name()
                );
            }
        }
    }
    assert!(
        checked * 10 >= area,
        "{}: {checked} interior of {area}",
        kind.name()
    );
}

/// `logos.wgsl`'s `jelly_coord` in `f64`: the strip position (column, row)
/// at output position `p`, from the view `k` and the jelly uniform
/// `[y1, y2, _, xsc]`.
fn jelly_coord(k: &[f64; 4], jelly: &[f64; 4], p: (f64, f64)) -> (f64, f64) {
    let rx = p.0 * k[0] + k[2];
    let ry = p.1 * k[1] + k[3];
    let v = (ry / 0.6 - jelly[0]) * 400.0 / (jelly[1] - jelly[0]).max(1e-3);
    let a = 184.0
        + 256.0 * (2.0 * std::f64::consts::PI * v * 32.0 / 25.0 / 1024.0).sin() * jelly[3] / 64.0;
    ((rx - 160.5) * 185.0 / (a + 1.0).max(1e-3) + 92.5, v)
}

/// Sharp pixels in the jelly (sharp-pixels spec §4.2): at 1500×1125 an
/// output pixel whose four rotated-grid samples all fall well inside one
/// strip pixel is that pixel's palette colour.
#[test]
fn the_jelly_shows_the_strip_pixels() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1500u32, 1125u32);
    let t = 300.0;
    let rgba = rig.render(Kind::Jp, t, Style::Smooth, w, h);
    let frame = Framing::new(w, h);
    let k = transform(Kind::Jp, &frame, Style::Smooth).map(f64::from);
    let logos::timeline::LogoState::Jelly {
        jelly: logos::timeline::JellyState::Smooth(sm),
    } = rig
        .part(Kind::Jp, Style::Smooth)
        .timeline
        .at(t, Style::Smooth)
    else {
        unreachable!()
    };
    // `pass.rs`'s `uniforms`: the entry's offset and xsc.
    let off = sm.s * entry_scale(&frame, Style::Smooth);
    let jelly = [
        sm.y1 - off,
        sm.y2 - off,
        off,
        (400.0 - (sm.y2 - sm.y1)) / 8.0,
    ];
    let whole = picture::jplogo().expect("picture");
    let rgss = [
        (-0.125, -0.375),
        (0.375, -0.125),
        (0.125, 0.375),
        (-0.375, 0.125),
    ];
    let (mut area, mut checked) = (0usize, 0usize);
    for y in 0..h as usize {
        for x in 0..w as usize {
            let p = (x as f64 + 0.5, y as f64 + 0.5);
            let (col, row) = jelly_coord(&k, &jelly, p);
            if !(0.0..184.0).contains(&col) || !(0.0..400.0).contains(&row) {
                continue;
            }
            area += 1;
            // The pixel's footprint: each strip axis's gradient length.
            let dx = {
                let (a, b) = (
                    jelly_coord(&k, &jelly, (p.0 + 0.5, p.1)),
                    jelly_coord(&k, &jelly, (p.0 - 0.5, p.1)),
                );
                (a.0 - b.0, a.1 - b.1)
            };
            let dy = {
                let (a, b) = (
                    jelly_coord(&k, &jelly, (p.0, p.1 + 0.5)),
                    jelly_coord(&k, &jelly, (p.0, p.1 - 0.5)),
                );
                (a.0 - b.0, a.1 - b.1)
            };
            let f = (dx.0.hypot(dy.0), dx.1.hypot(dy.1));
            let inside = rgss.iter().all(|o| {
                let (c, r) = jelly_coord(&k, &jelly, (p.0 + o.0, p.1 + o.1));
                let clear = |v: f64, f: f64| {
                    let fr = v - v.floor();
                    fr >= 0.6 * f && fr <= 1.0 - 0.6 * f
                };
                c.floor() == col.floor()
                    && r.floor() == row.floor()
                    && clear(c, f.0)
                    && clear(r, f.1)
            });
            if !inside {
                continue;
            }
            checked += 1;
            let index = usize::from(whole.pixels[row as usize * 320 + 70 + col as usize]);
            let got = pixel(&rgba, w, x, y);
            for c in 0..3 {
                let want = display6(f32::from(whole.palette[index][c]));
                assert!(
                    (f32::from(got[c]) - want).abs() <= 2.0,
                    "({x}, {y}) strip ({col:.3}, {row:.3}): {got:?}, want {want} in {c}"
                );
            }
        }
    }
    assert!(checked * 10 >= area, "{checked} interior of {area}");
}
