//! Golden frames of the TECHNO full-screen pass (spec §4.7, §5): ticks 100
//! (first pass), 1000 (interference), 1248 (the flash), 1320 (a wipe), 1480
//! (doit1), 2750 (doit3's spiral), 3370 (the scroll) and 3505 (the troll's
//! ripple), in both styles, landscape and portrait, rendered through
//! `TechnoPass` into a 4-sample target as the player and export create it
//! (the pass draws single-sample into the resolved `view`).

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};
use techno::pass::{TechnoPass, troll_transform, view_transform};
use techno::rings;
use techno::timeline::{Scene, Timeline};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
const TICKS: [i64; 8] = [100, 1000, 1248, 1320, 1480, 2750, 3370, 3505];

/// The golden's tick: smooth's wipe at 1320.5, between whole ticks, so the
/// two styles' wipe goldens differ.
fn golden_tick(tick: i64, style: Style) -> (f64, String) {
    match (tick, style) {
        (1320, Style::Smooth) => (1320.5, "1320.5".into()),
        _ => (tick as f64, tick.to_string()),
    }
}

struct Rig {
    gpu: Gpu,
    timeline: Timeline,
    pass: TechnoPass,
}

impl Rig {
    fn new() -> Option<Rig> {
        let gpu = require_adapter()?;
        let timeline = Timeline::new().expect("timeline");
        let pass = TechnoPass::new(&gpu, timeline.picture());
        Some(Rig {
            gpu,
            timeline,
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
        self.pass = TechnoPass::with_art(&self.gpu, self.timeline.picture(), art);
    }

    /// `scene` drawn in smooth.
    fn render_scene(&mut self, scene: &Scene, w: u32, h: u32) -> Vec<u8> {
        let frame = Framing {
            width: w,
            height: h,
        };
        let (gpu, pass) = (&self.gpu, &mut self.pass);
        render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(gpu, enc, target, scene, &frame, Style::Smooth)
        })
    }

    fn render(&mut self, tick: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
        let frame = Framing {
            width: w,
            height: h,
        };
        let scene = self.timeline.at(tick, style);
        let (gpu, pass) = (&self.gpu, &mut self.pass);
        render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(gpu, enc, target, &scene, &frame, style)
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

fn assert_colour(got: [u8; 3], want: [u8; 3], what: &str) {
    for c in 0..3 {
        let w = byte(want[c]);
        assert!(
            (f32::from(got[c]) - w).abs() <= 1.0,
            "{what}: {got:?}, want 6-bit {want:?} ({w} in channel {c})"
        );
    }
}

#[test]
fn techno_frames_match_their_goldens() {
    let Some(mut rig) = Rig::new() else { return };
    for tick in TICKS {
        for (style, style_name) in STYLES {
            for (w, h) in SHAPES {
                let (t, name) = golden_tick(tick, style);
                let rgba = rig.render(t, style, w, h);
                golden::check(&format!("techno-{name}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

#[test]
fn black_and_white_holds() {
    let Some(mut rig) = Rig::new() else { return };
    for (tick, value) in [(1.0, 0u8), (3420.0, 0), (200.0, 255), (1280.0, 255)] {
        for (style, _) in STYLES {
            for (w, h) in SHAPES {
                let rgba = rig.render(tick, style, w, h);
                assert!(
                    rgba.chunks(4).all(|p| p[..3] == [value; 3]),
                    "{tick} {style:?} {w}x{h}: not all {value}"
                );
            }
        }
    }
}

/// At 4:3 an original pixel is 5 × 6 output pixels; its centre is the CPU
/// model's colour.
#[test]
fn classic_rings_are_the_cpu_model() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600, 1200);
    for tick in [100i64, 1000] {
        let rgba = rig.render(tick as f64, Style::Classic, w, h);
        for y in 0..200usize {
            for x in 0..320usize {
                let want = rings::classic_colour(tick, x as i64, y as i64);
                let got = pixel(&rgba, w, 5 * x + 2, 6 * y + 3);
                assert_colour(got, want, &format!("tick {tick} cell ({x}, {y})"));
            }
        }
    }
}

/// In a 1:5 frame classic reaches virtual pixels about 850 from the mirror's
/// centre, far past 512; every cell is still the CPU model's colour. Pixels whose centre lies within 0.05 of a cell edge are
/// left out (the shader nudges ties, the test does not).
#[test]
fn classic_rings_in_a_tall_frame_are_the_cpu_model() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (240u32, 1200u32);
    let k = view_transform(&Framing {
        width: w,
        height: h,
    });
    for tick in [300i64, 600, 800, 1000, 1100, 1200] {
        let rgba = rig.render(tick as f64, Style::Classic, w, h);
        let mut checked = 0;
        for py in 0..h as usize {
            let row = ((py as f32 + 0.5) * k[1] + k[3]) / 1.2;
            for px in 0..w as usize {
                let x = (px as f32 + 0.5) * k[0] + k[2];
                let inside = |v: f32| (0.05..0.95).contains(&(v - v.floor()));
                if !inside(x) || !inside(row) {
                    continue;
                }
                let want = rings::classic_colour(tick, x.floor() as i64, row.floor() as i64);
                let got = pixel(&rgba, w, px, py);
                assert_colour(got, want, &format!("tick {tick} pixel ({px}, {py})"));
                checked += 1;
            }
        }
        assert!(checked > 150_000, "tick {tick}: {checked} pixels checked");
    }
}

/// The shader's rotated-grid sample offsets, in output pixels.
const RGSS: [[f64; 2]; 4] = [
    [-0.125, -0.375],
    [0.375, -0.125],
    [0.125, 0.375],
    [-0.375, 0.125],
];

/// Smooth's rings are the CPU model (`rings::smooth_point`), four samples a
/// pixel averaged in linear light: the first pass with whole entries, the
/// second pass and its flash with the tables read as continuous ramps
/// (review round 3). At 4:3 a reference cell is 5 × 6 output pixels. Pixels
/// with a sample within 0.02 of a band of a hard edge are left out: there
/// f32 and f64 may put the sample on different sides.
#[test]
fn smooth_rings_are_the_cpu_model() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600u32, 1200u32);
    for tick in [100.5, 350.43, 1000.0, 1248.0] {
        let rgba = rig.render(tick, Style::Smooth, w, h);
        let p = rings::params(tick, Style::Smooth);
        let (mut checked, mut all) = (0usize, 0usize);
        for py in (1..h as usize).step_by(3) {
            for px in (1..w as usize).step_by(3) {
                all += 1;
                let mut linear = [0.0f32; 3];
                let mut margin = f64::MAX;
                for [ox, oy] in RGSS {
                    let q = [
                        (px as f64 + 0.5 + ox) / 5.0 - 0.5,
                        (py as f64 + 0.5 + oy) / 6.0 - 0.5,
                    ];
                    let point = rings::smooth_point(&p, q);
                    margin = margin.min(point.margin);
                    for (sum, v) in linear.iter_mut().zip(point.colour) {
                        *sum += srgb::decode(v.clamp(0.0, 63.0) / 63.0) / 4.0;
                    }
                }
                if margin < 0.02 {
                    continue;
                }
                checked += 1;
                let got = pixel(&rgba, w, px, py);
                for c in 0..3 {
                    let want = (255.0 * srgb::encode(linear[c])).round();
                    assert!(
                        (f32::from(got[c]) - want).abs() <= 2.0,
                        "tick {tick} ({px}, {py}): {got:?}, want {want} in channel {c}"
                    );
                }
            }
        }
        assert!(checked * 10 >= all * 7, "tick {tick}: {checked} of {all}");
    }
}

/// Review round 3, "Maybe smoother color gradients in the first part": the
/// interference's bands were flat, eight levels a ring, 40 8-bit codes
/// apart (two steps of 121 at the ring's edge). Read as ramps, no band is
/// flat: along every eighth row of a 1280×720 frame at tick 350.43, fewer
/// than one neighbouring pair of pixels in 20 is equal. Before, 68% were.
#[test]
fn the_second_pass_has_no_flat_bands() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1280u32, 720u32);
    let rgba = rig.render(350.43, Style::Smooth, w, h);
    let (mut flat, mut pairs) = (0usize, 0usize);
    for y in (4..h as usize).step_by(8) {
        for x in 0..w as usize - 1 {
            pairs += 1;
            flat += usize::from(pixel(&rgba, w, x, y) == pixel(&rgba, w, x + 1, y));
        }
    }
    assert!(
        flat * 20 < pairs,
        "{flat} of {pairs} neighbouring pixels are equal: flat bands"
    );
}

/// The wipe's page colour with no flash (index 15); the cleared part is black.
const PAGE: [u8; 3] = [45, 52, 60];

/// Checks every pixel of a wipe frame with no flash: the strips before
/// `strip` are cleared, `strip` is cleared over `share` of its length, and
/// the rest is the page.
///
/// - Upright: four columns, the first at the left, each cleared from the top.
/// - `turned`: four strips across the frame, the first at the top, each
///   cleared from the right edge.
///
/// The one line of pixels the clearing edge crosses is a blend and is left
/// out.
fn assert_wipe(
    rgba: &[u8],
    (w, h): (u32, u32),
    turned: bool,
    strip: usize,
    share: f64,
    what: &str,
) {
    let (mut cleared, mut page) = (0usize, 0usize);
    for y in 0..h as usize {
        for x in 0..w as usize {
            // The pixel's strip, and its centre's depth into the strip from
            // the strip's start, in pixels.
            let (s, depth, length) = if turned {
                (4 * y / h as usize, f64::from(w) - (x as f64 + 0.5), w)
            } else {
                (4 * x / w as usize, y as f64 + 0.5, h)
            };
            let edge = share * f64::from(length);
            if s == strip && (depth - edge).abs() < 0.5 {
                continue;
            }
            let clear = s < strip || (s == strip && depth < edge);
            let want = if clear { [0; 3] } else { PAGE };
            assert_colour(pixel(rgba, w, x, y), want, &format!("{what} ({x}, {y})"));
            cleared += usize::from(clear);
            page += usize::from(!clear);
        }
    }
    assert!(
        cleared > 0 && page > 0,
        "{what}: {cleared} cleared, {page} page"
    );
}

/// The wipe frames the layout tests read: (tick, the strip being cleared,
/// its cleared share). At 1312 the first band's n is 10, 55 of 200 rows; at
/// 1350 the first band is clear and the second's n is 12, 78 rows. The
/// flash is 0 at both.
const WIPE_FRAMES: [(f64, usize, f64); 2] = [(1312.0, 0, 55.0 / 200.0), (1350.0, 1, 78.0 / 200.0)];

/// Review round 3, "rotate the effect 90 degrees and start the animation
/// with a strip at the top of the screen": in a portrait frame smooth lays
/// the four wipes out on the frame's side (`srr_core::StripLayout`), four
/// strips across the frame, the first at the top, each cleared from the
/// right edge toward the left. Before, they were four columns a quarter of
/// the width each.
#[test]
fn the_portrait_wipe_starts_with_a_strip_at_the_top() {
    let Some(mut rig) = Rig::new() else { return };
    for (w, h) in [(180, 320), (240, 320), (240, 244)] {
        for (tick, strip, share) in WIPE_FRAMES {
            let rgba = rig.render(tick, Style::Smooth, w, h);
            let what = format!("smooth {w}x{h} tick {tick}");
            assert_wipe(&rgba, (w, h), true, strip, share, &what);
        }
    }
}

/// Landscape, 4:3 and square frames keep the four columns, each cleared
/// from the top, and so does classic in every shape.
#[test]
fn landscape_and_classic_wipes_keep_their_columns() {
    let Some(mut rig) = Rig::new() else { return };
    let shapes = [(320, 180), (320, 240), (240, 240), (180, 320)];
    for (style, shapes) in [(Style::Smooth, &shapes[..3]), (Style::Classic, &shapes[..])] {
        for &(w, h) in shapes {
            for (tick, strip, share) in WIPE_FRAMES {
                let rgba = rig.render(tick, style, w, h);
                let what = format!("{style:?} {w}x{h} tick {tick}");
                assert_wipe(&rgba, (w, h), false, strip, share, &what);
            }
        }
    }
}

/// The turned wipe ends as the upright one: all four strips clear (black,
/// tick 1425) and then the white page (1436), the same frame as classic's.
#[test]
fn the_portrait_wipe_ends_as_before() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (180, 320);
    for (tick, value) in [(1425.0, 0u8), (1436.0, 255)] {
        let smooth = rig.render(tick, Style::Smooth, w, h);
        assert!(
            smooth.chunks(4).all(|p| p[..3] == [value; 3]),
            "tick {tick}: not all {value}"
        );
        assert!(
            smooth == rig.render(tick, Style::Classic, w, h),
            "tick {tick}"
        );
    }
}

/// At 4:3 a troll pixel is 5 × 3 output pixels, its palette colour.
#[test]
fn classic_troll_is_its_palette() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600, 1200);
    let rgba = rig.render(3600.0, Style::Classic, w, h);
    let picture = rig.timeline.picture().clone();
    for y in 0..400usize {
        for x in 0..320usize {
            let want = picture.palette[usize::from(picture.pixels[y * 320 + x])];
            let got = pixel(&rgba, w, 5 * x + 2, 3 * y + 1);
            assert_colour(got, want, &format!("troll ({x}, {y})"));
        }
    }
}

/// At 3395 the port's first ink is column 280 (offset 40).
#[test]
fn the_doit3_field_slides_right() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (320, 240);
    let rgba = rig.render(3395.0, Style::Classic, w, h);
    let ink = |x: usize| (0..h as usize).any(|y| pixel(&rgba, w, x, y) != [0; 3]);
    for x in 0..280 {
        assert!(!ink(x), "column {x} has ink");
    }
    assert!(ink(280), "column 280 has no ink");
}

/// The texel `troll_transform` puts at output pixel (px, py)'s centre, at rest.
fn texel(w: u32, h: u32, px: usize, py: usize) -> (i64, i64) {
    let k = troll_transform(&Framing {
        width: w,
        height: h,
    });
    let x = (px as f32 + 0.5) * k[0] + k[2];
    let y = ((py as f32 + 0.5) * k[1] + k[3]) / 0.6;
    (x.floor() as i64, y.floor() as i64)
}

/// Spec §4.1: classic 9:16 at rest fits the painted columns 44–276 to the
/// width exactly, so its first and last columns are painted, not the asset's
/// black margin, on every row within the picture.
#[test]
fn classic_9_16_troll_has_no_black_side_columns() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (180, 320);
    let rgba = rig.render(3600.0, Style::Classic, w, h);
    let mut rows = 0;
    for py in 0..h as usize {
        let (_, ty) = texel(w, h, 0, py);
        if !(0..400).contains(&ty) {
            continue;
        }
        rows += 1;
        for px in [0, w as usize - 1] {
            assert_ne!(
                pixel(&rgba, w, px, py),
                [0; 3],
                "column {px} row {py} is black"
            );
        }
    }
    assert!(rows > 150, "{rows} rows within the picture");
}

/// Classic keeps the original's picture and rulings TC4 and TC6 as they
/// were: in 9:16 the rows above the picture repeat its top row, and 16:9 at
/// rest shows the asset's black border, clamped beyond the frame.
#[test]
fn the_classic_troll_keeps_the_originals_margins() {
    let Some(mut rig) = Rig::new() else { return };
    let picture = rig.timeline.picture().clone();
    let colour = |x: i64, y: i64| {
        picture.palette[usize::from(picture.pixels[y as usize * 320 + x as usize])]
    };

    let (w, h) = (180, 320);
    let rgba = rig.render(3600.0, Style::Classic, w, h);
    let (tx, ty) = texel(w, h, 90, 0);
    assert!(ty < 0, "row 0 is above the picture: {ty}");
    assert_ne!(
        picture.pixels[tx as usize], 0,
        "column {tx} row 0 is painted"
    );
    assert_colour(pixel(&rgba, w, 90, 0), colour(tx, 0), "9:16 top row");

    let (w, h) = (320, 180);
    let rgba = rig.render(3600.0, Style::Classic, w, h);
    let (tx, ty) = texel(w, h, 0, 90);
    assert!(tx < 0, "column 0 is left of the picture: {tx}");
    assert_ne!(
        picture.pixels[ty as usize * 320 + 44],
        0,
        "row {ty} column 44 is painted"
    );
    assert_eq!(pixel(&rgba, w, 0, 90), [0; 3], "classic 16:9 left column");
    assert_eq!(
        pixel(&rgba, w, 319, 90),
        [0; 3],
        "classic 16:9 right column"
    );
    let rgba = rig.render(3480.0, Style::Classic, w, h);
    assert_eq!(pixel(&rgba, w, 0, 90), [0; 3], "classic 16:9 mid-pan");
}

/// The painting's box in the troll's units (x, 0.6·row): columns 44–276,
/// rows 0–399.
const BOX_LO: [f64; 2] = [44.0, 0.0];
const BOX_HI: [f64; 2] = [277.0, 240.0];

/// What a smooth troll frame must show (review round 3, "Leave the black
/// border on the image", drawn the JPLOGO way): the painting whole, nothing
/// of it extended past its edge, and around it the stage.
///
/// - A pixel wholly outside the painting's box is the stage's display value
///   (`Stage::display`, the CPU twin of `picture_stage`) times `shown`, plus
///   the flash's 6-bit `fade`; so it is at most a fifth of full brightness
///   when there is no flash.
/// - A pixel whose footprint lies inside one painted pixel is that pixel's
///   palette colour plus `fade`.
///
/// The painting's edge is the pixels between the two, at most one a row or
/// column: pixels within two of it on either side are among those checked.
/// `slide` moves the picture right, in units. Every `step`th row is read.
fn assert_troll_on_its_stage(
    rgba: &[u8],
    (w, h): (u32, u32),
    picture: &techno::troll::Picture,
    (slide, fade, shown): (f64, f64, f64),
    step: usize,
    what: &str,
) {
    let stage = techno::troll::stage(picture);
    let k = troll_transform(&Framing {
        width: w,
        height: h,
    })
    .map(f64::from);
    let lo = [k[2], k[3]];
    let hi = [f64::from(w) * k[0] + k[2], f64::from(h) * k[1] + k[3]];
    let centre = [160.5 + slide, 120.0];
    let interior = |s: f64, f: f64| {
        let fr = s - s.floor();
        fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
    };
    let six = |v: f64| 255.0 * (v + fade).min(63.0) / 63.0;
    let (mut outside, mut inside, mut beside_out, mut beside_in) = (0usize, 0usize, 0, 0);
    for py in (0..h as usize).step_by(step) {
        for px in 0..w as usize {
            let r = [
                (px as f64 + 0.5) * k[0] + k[2],
                (py as f64 + 0.5) * k[1] + k[3],
            ];
            // The pixel's footprint against the box, with a small margin.
            let x = [r[0] - slide - 0.51 * k[0], r[0] - slide + 0.51 * k[0]];
            let y = [r[1] - 0.51 * k[1], r[1] + 0.51 * k[1]];
            let out =
                x[1] <= BOX_LO[0] || x[0] >= BOX_HI[0] || y[1] <= BOX_LO[1] || y[0] >= BOX_HI[1];
            let within =
                x[0] >= BOX_LO[0] && x[1] <= BOX_HI[0] && y[0] >= BOX_LO[1] && y[1] <= BOX_HI[1];
            // Within two and a half pixels of the painting's left or right
            // edge: the two pixels on either side of the one it crosses.
            let beside = (r[0] - slide - BOX_LO[0]).abs() < 2.5 * k[0]
                || (r[0] - slide - BOX_HI[0]).abs() < 2.5 * k[0];
            let got = pixel(rgba, w, px, py);
            if out {
                let d = stage.display(r, centre, [116.5, 120.0], lo, hi);
                for c in 0..3 {
                    let want = six(d[c] * shown * 63.0);
                    assert!(
                        (f64::from(got[c]) - want).abs() <= 2.0,
                        "{what} ({px}, {py}): {got:?} outside the painting, stage {want:.1} in {c}"
                    );
                    assert!(
                        fade > 0.0 || got[c] <= 52,
                        "{what} ({px}, {py}): {got:?} is brighter than a stage"
                    );
                }
                outside += 1;
                beside_out += usize::from(beside);
            } else if within {
                let (sx, sy) = (r[0] - slide, r[1] / 0.6);
                if !interior(sx, k[0]) || !interior(sy, k[1] / 0.6) {
                    continue;
                }
                let index = picture.pixels[sy as usize * 320 + sx as usize];
                let entry = picture.palette[usize::from(index)];
                for c in 0..3 {
                    let want = six(f64::from(entry[c]));
                    assert!(
                        (f64::from(got[c]) - want).abs() <= 2.0,
                        "{what} ({px}, {py}) source ({sx:.3}, {sy:.3}): {got:?}, want {want:.1} in {c}"
                    );
                }
                inside += 1;
                beside_in += usize::from(beside);
            }
        }
    }
    assert!(inside > 1000, "{what}: {inside} painted pixels checked");
    if lo[0] < BOX_LO[0] - 2.0 * k[0] || lo[1] < BOX_LO[1] - 2.0 * k[1] {
        assert!(outside > 1000, "{what}: {outside} stage pixels checked");
    }
    if lo[0] < BOX_LO[0] - 2.0 * k[0] {
        assert!(
            beside_out > 0 && beside_in > 0,
            "{what}: {beside_out} stage and {beside_in} painted pixels at the edge"
        );
    }
}

/// Review round 3, "Leave the black border on the image. Same for all
/// static images": smooth showed the troll's painted edge columns smeared
/// over the picture's black border and on to the frame's edge (rulings TC4
/// and TC6), and its top and bottom rows smeared up and down a portrait
/// frame. Now the painting is whole and its edge is an edge, in every
/// shape, and what the original shows black is the stage.
#[test]
fn the_smooth_troll_keeps_its_border() {
    let Some(mut rig) = Rig::index() else { return };
    let picture = rig.timeline.picture().clone();
    for (w, h) in [(1600, 900), (1200, 900), (900, 900), (900, 1600)] {
        let rgba = rig.render(3600.0, Style::Smooth, w, h);
        let what = format!("{w}x{h} at rest");
        assert_troll_on_its_stage(&rgba, (w, h), &picture, (0.0, 0.0, 1.0), 7, &what);
    }
}

/// The border flashes with the picture, as the original's black border
/// does (its index 0 takes the fade's offset too): at 3498 every colour is
/// 45 six-bit units up.
#[test]
fn the_smooth_trolls_border_flashes_with_it() {
    let Some(mut rig) = Rig::index() else { return };
    let picture = rig.timeline.picture().clone();
    let (w, h) = (1600, 900);
    let rgba = rig.render(3498.0, Style::Smooth, w, h);
    assert_troll_on_its_stage(&rgba, (w, h), &picture, (0.0, 45.0, 1.0), 7, "the flash");
}

/// During the pan the painting slides in whole, its left edge an edge, and
/// the stage comes up with the square root of the share of the painting
/// that is inside the frame (JPLOGO's entry rule). At 3480 `xpos` is 144.
#[test]
fn the_smooth_troll_slides_in_on_its_stage() {
    let Some(mut rig) = Rig::index() else { return };
    let picture = rig.timeline.picture().clone();
    let (w, h) = (1600, 900);
    let k = troll_transform(&Framing {
        width: w,
        height: h,
    })
    .map(f64::from);
    let right = f64::from(w) * k[0] + k[2];
    let slide = (320.0 - 144.0) / 320.0 * right;
    let shown = ((right - (44.0 + slide)) / 233.0).clamp(0.0, 1.0).sqrt();
    assert!(shown > 0.3 && shown < 0.9, "{shown}");
    let rgba = rig.render(3480.0, Style::Smooth, w, h);
    assert_troll_on_its_stage(&rgba, (w, h), &picture, (slide, 0.0, shown), 7, "the pan");
    // Before the painting reaches the frame the stage is dark.
    let rgba = rig.render(3450.0, Style::Smooth, w, h);
    assert!(
        rgba.chunks(4).all(|p| p[..3] == [0; 3]),
        "3450 is not black"
    );
}

/// Sharp pixels (sharp-pixels spec §4.3): at rest at 1500×1125 (4.6875 px a
/// column, 2.8125 a row) every output pixel whose footprint lies inside one
/// troll pixel is that pixel's palette colour. Columns 45..=275 only: the
/// painting's edge columns are `the_smooth_troll_keeps_its_border`'s.
#[test]
fn the_smooth_troll_is_its_pixels() {
    let Some(mut rig) = Rig::index() else { return };
    let picture = rig.timeline.picture().clone();
    let (w, h) = (1500u32, 1125u32);
    let rgba = rig.render(3600.0, Style::Smooth, w, h);
    let k = troll_transform(&Framing {
        width: w,
        height: h,
    })
    .map(f64::from);
    let (fx, fy) = (k[0], k[1] / 0.6);
    let interior = |s: f64, f: f64| {
        let fr = s - s.floor();
        fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
    };
    let (mut area, mut checked) = (0usize, 0usize);
    for py in 0..h as usize {
        for px in 0..w as usize {
            let sx = (px as f64 + 0.5) * k[0] + k[2];
            let sy = ((py as f64 + 0.5) * k[1] + k[3]) / 0.6;
            if !(45.0..276.0).contains(&sx) || !(0.0..400.0).contains(&sy) {
                continue;
            }
            area += 1;
            if !interior(sx, fx) || !interior(sy, fy) {
                continue;
            }
            checked += 1;
            let want =
                picture.palette[usize::from(picture.pixels[sy as usize * 320 + sx as usize])];
            let got = pixel(&rgba, w, px, py);
            for c in 0..3 {
                let b = byte(want[c]);
                assert!(
                    (f32::from(got[c]) - b).abs() <= 2.0,
                    "({px}, {py}) source ({sx:.3}, {sy:.3}): {got:?}, want {b} in {c}"
                );
            }
        }
    }
    assert!(checked * 10 >= area, "{checked} interior of {area}");
}

/// The enhancer runs at construction, then only when the flash offset
/// changes: 3000 and 3000 (0, no run), 3500 (39), 3500.5 (37.5), 3600 (0).
#[test]
fn the_flash_reruns_the_enhancer_only_while_it_changes() {
    let Some(mut rig) = Rig::index() else { return };
    assert_eq!(rig.pass.runs(), 1, "new runs once");
    for tick in [3000.0, 3000.0, 3500.0, 3500.5, 3600.0] {
        rig.render(tick, Style::Smooth, 320, 180);
    }
    assert_eq!(rig.pass.runs(), 4);
}

/// A classic draw between two smooth draws of one tick changes nothing.
#[test]
fn a_classic_draw_between_smooth_draws_is_harmless() {
    let Some(mut rig) = Rig::index() else { return };
    let first = rig.render(3500.0, Style::Smooth, 320, 180);
    rig.render(3500.0, Style::Classic, 320, 180);
    assert!(rig.render(3500.0, Style::Smooth, 320, 180) == first);
}

/// A square frame where a troll column is 10 output pixels and a row 6:
/// `troll_transform` maps output pixel (px, py) to unit 40 + px/10, row
/// py/6. Replacement art at 4x is magnified there (level 0), so a pixel well
/// inside a picture pixel reads that pixel's art texels alone.
const SQUARE: (u32, u32) = (2400, 2400);

/// The troll's fade levels the art tests use: none, the first steps, the
/// middle of the fade and its start (45, the flash).
const FADES: [f64; 6] = [0.0, 1.5, 9.0, 24.0, 37.5, 45.0];

fn at_rest(fade: f64) -> Scene {
    Scene::Troll { slide: 0.0, fade }
}

/// The troll's own picture as 4x replacement art (`troll::painted_rgba`).
fn nearest_art(picture: &techno::troll::Picture) -> Vec<u8> {
    srr_picture::art::nearest_png(320, 400, &techno::troll::painted_rgba(picture), 4)
}

/// The source position (column, row) of output pixel (px, py)'s centre in
/// the `SQUARE` frame at rest.
fn square_source(px: usize, py: usize) -> (f64, f64) {
    let k = troll_transform(&Framing {
        width: SQUARE.0,
        height: SQUARE.1,
    })
    .map(f64::from);
    (
        (px as f64 + 0.5) * k[0] + k[2],
        ((py as f64 + 0.5) * k[1] + k[3]) / 0.6,
    )
}

/// The flash on replacement art is the palette's: the 6-bit offset on the
/// art's own display value, `decode6(min(encode6(own) + fade, 63))` (it was
/// added in linear light, an approximation). Art that is the troll itself
/// (4x, nearest) is drawn at rest under each fade level; every output pixel
/// whose centre is in the middle quarter of a painted pixel on both axes
/// (there all the filter's taps read that pixel's art texels) is the
/// palette's colour plus the fade within one 8-bit level, as the index
/// path's own pixel is.
#[test]
fn the_art_takes_the_palettes_fade_exactly() {
    let Some(mut rig) = Rig::index() else { return };
    let picture = rig.timeline.picture().clone();
    let (w, h) = SQUARE;
    let index: Vec<Vec<u8>> = FADES
        .iter()
        .map(|&f| rig.render_scene(&at_rest(f), w, h))
        .collect();
    let art = nearest_art(&picture);
    rig.use_art(Some(&art));
    for (&fade, index) in FADES.iter().zip(&index) {
        let rgba = rig.render_scene(&at_rest(fade), w, h);
        let mut checked = 0;
        for py in (0..h as usize).step_by(2) {
            for px in 0..w as usize {
                let (sx, sy) = square_source(px, py);
                let middle = |s: f64| (0.375..0.625).contains(&(s - s.floor()));
                if !(44.0..277.0).contains(&sx) || !(0.0..400.0).contains(&sy) {
                    continue;
                }
                if !middle(sx) || !middle(sy) {
                    continue;
                }
                let entry =
                    picture.palette[usize::from(picture.pixels[sy as usize * 320 + sx as usize])];
                let got = pixel(&rgba, w, px, py);
                let theirs = pixel(index, w, px, py);
                for c in 0..3 {
                    let v = (f64::from(entry[c]) + fade).min(63.0) / 63.0;
                    let want = (255.0 * srgb::encode(srgb::decode(v as f32))).round();
                    assert!(
                        (f32::from(got[c]) - want).abs() <= 1.0 && got[c].abs_diff(theirs[c]) <= 1,
                        "fade {fade} ({px}, {py}) source ({sx:.3}, {sy:.3}): art {got:?}, \
                         index {theirs:?}, want {want} in {c}"
                    );
                }
                checked += 1;
            }
        }
        assert!(checked > 50_000, "fade {fade}: {checked} pixels checked");
    }
}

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

/// The art path draws the index path's troll (MNTSCRL's art test, for the
/// troll): art that is the picture itself (4x, nearest) against the decoded
/// picture, at rest under every fade level, in the `SQUARE` frame, both
/// reduced to 1x (a 10 × 6 block per picture pixel). Over the painting the
/// blocks agree: at most 3 % differ by more than 3 levels, none by more than
/// 20, and no fade adds more than half a point to the unfaded share. (The art
/// is filtered and the index path sharp, so where neighbouring pixels differ
/// a block's 8-bit average mixes them a little differently: measured 2.6 %,
/// worst 18, at every fade; the fade itself adds nothing.)
#[test]
fn the_art_path_is_the_index_path() {
    let Some(mut rig) = Rig::index() else { return };
    let picture = rig.timeline.picture().clone();
    let (w, h) = SQUARE;
    let index: Vec<Vec<u8>> = FADES
        .iter()
        .map(|&f| rig.render_scene(&at_rest(f), w, h))
        .collect();
    let art = nearest_art(&picture);
    rig.use_art(Some(&art));
    let mut first = None;
    for (&fade, index) in FADES.iter().zip(&index) {
        let rgba = rig.render_scene(&at_rest(fade), w, h);
        let (a, b) = (reduce(index, w, h, 10, 6), reduce(&rgba, w, h, 10, 6));
        let (mut n, mut off, mut worst) = (0usize, 0usize, 0u8);
        for by in 0..(h / 6) as usize {
            for bx in 0..(w / 10) as usize {
                // Block bx is source column 40 + bx.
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
            "fade {fade}: at 1x {:.3} % of {n} blocks off by more than 3, worst {worst}",
            100.0 * share
        );
        let unfaded = *first.get_or_insert(share);
        assert!(
            share <= 0.03 && worst <= 20 && share <= unfaded + 0.005,
            "fade {fade}: {share} off (unfaded {unfaded}), worst {worst}"
        );
    }
}

/// The shipped troll (`assets/art/troll.png`) sits on the stage as the
/// pixel picture does: at rest in 16:9 and 9:16, the stage beside the
/// painting is the index path's (within one level), and the painting's edge
/// is no darker or brighter than the pixel picture's. On every row the two
/// output pixels just inside each edge, averaged over the rows, are within 4
/// luma levels of the index path's (an upscale that took the picture's black
/// border into the painting's edge columns would show a dark seam there).
#[test]
fn the_bundled_troll_sits_on_its_stage() {
    if srr_picture::art::lookup("troll").is_none() {
        return;
    }
    let Some(mut rig) = Rig::new() else { return };
    let mut index = Rig::index().expect("an adapter");
    let luma =
        |p: [u8; 3]| 0.2126 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.0722 * f64::from(p[2]);
    for (w, h) in [(1600u32, 900u32), (900, 1600)] {
        let ours = rig.render(3600.0, Style::Smooth, w, h);
        let theirs = index.render(3600.0, Style::Smooth, w, h);
        let k = troll_transform(&Framing {
            width: w,
            height: h,
        })
        .map(f64::from);
        // Output column of unit x.
        let col = |x: f64| ((x - k[2]) / k[0]) as i64;
        let (left, right) = (col(44.0), col(277.0));
        let mut sums = [[0.0f64; 2]; 2];
        let mut rows = 0;
        for py in 0..h as usize {
            let sy = ((py as f64 + 0.5) * k[1] + k[3]) / 0.6;
            if !(1.0..399.0).contains(&sy) {
                continue;
            }
            rows += 1;
            for (side, inside) in [(0, [left + 1, left + 2]), (1, [right - 2, right - 1])] {
                for px in inside {
                    if !(0..i64::from(w)).contains(&px) {
                        continue;
                    }
                    let px = px as usize;
                    sums[side][0] += luma(pixel(&ours, w, px, py));
                    sums[side][1] += luma(pixel(&theirs, w, px, py));
                }
            }
            for px in [left - 2, left - 1, right + 1, right + 2] {
                if (0..i64::from(w)).contains(&px) {
                    let (a, b) = (
                        pixel(&ours, w, px as usize, py),
                        pixel(&theirs, w, px as usize, py),
                    );
                    for c in 0..3 {
                        assert!(
                            a[c].abs_diff(b[c]) <= 1,
                            "{w}x{h} ({px}, {py}): stage {a:?} vs the index path's {b:?}"
                        );
                    }
                }
            }
        }
        assert!(rows > 100, "{w}x{h}: {rows} rows");
        for (side, [a, b]) in sums.iter().enumerate() {
            let (a, b) = (a / (2 * rows) as f64, b / (2 * rows) as f64);
            eprintln!("{w}x{h} edge {side}: art {a:.2}, pixels {b:.2}");
            assert!(
                (a - b).abs() <= 4.0,
                "{w}x{h} edge {side}: the art's edge luma {a:.2}, the pixels' {b:.2}"
            );
        }
    }
}

/// Replacement art has no palette: the enhancer never runs on it, not even
/// through the flash.
#[test]
fn art_never_runs_the_enhancer() {
    let Some(mut rig) = Rig::index() else { return };
    let art = nearest_art(rig.timeline.picture());
    rig.use_art(Some(&art));
    for tick in [3000.0, 3500.0, 3500.5, 3600.0] {
        rig.render(tick, Style::Smooth, 320, 180);
    }
    assert_eq!(rig.pass.runs(), 0);
}
