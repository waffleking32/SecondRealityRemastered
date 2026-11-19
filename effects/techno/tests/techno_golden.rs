//! Golden frames of the TECHNO full-screen pass (spec §4.7, §5): ticks 100
//! (first pass), 1000 (interference), 1248 (the flash), 1320 (a wipe), 1480
//! (doit1), 2750 (doit3's spiral), 3370 (the scroll) and 3505 (the troll's
//! ripple), in both styles, landscape and portrait, rendered through
//! `TechnoPass` into a 4-sample target as the player and export create it
//! (the pass draws single-sample into the resolved `view`).

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};
use techno::pass::{TechnoPass, troll_transform};
use techno::rings;
use techno::timeline::Timeline;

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

/// Ruling TC4: in 9:16 the rows above the picture repeat its top row (no
/// flat band). Ruling TC6: at rest, smooth extends the painted columns 44 and
/// 276 over the asset's index-0 margins in every shape, 4:3 included;
/// classic keeps the original's black margins. Smooth's margins are checked
/// against the pixel at the painted edge columns.
#[test]
fn the_troll_extends_its_edges_at_rest() {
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

    // Classic 16:9 at rest: the original's black margins, clamped beyond.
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

    // Smooth at 4:3: the margins carry columns 44 and 276 on every row
    // (the margin is compared with the pixel at the painted edge).
    let (w, h) = (1600, 1200);
    let rgba = rig.render(3600.0, Style::Smooth, w, h);
    let close = |got: [u8; 3], want: [u8; 3], what: &str| {
        for c in 0..3 {
            assert!(got[c].abs_diff(want[c]) <= 1, "{what}: {got:?} vs {want:?}");
        }
    };
    for y in 20..380usize {
        let py = 3 * y + 1;
        let left = pixel(&rgba, w, 5 * 44 + 2, py);
        let right = pixel(&rgba, w, 5 * 276 + 2, py);
        close(
            pixel(&rgba, w, 5 * 20 + 2, py),
            left,
            &format!("left ({y})"),
        );
        close(
            pixel(&rgba, w, 5 * 300 + 2, py),
            right,
            &format!("right ({y})"),
        );
    }

    // Smooth fades the extension in over 3497–3505: at 3497 (no fade, at
    // rest) the margins are still black.
    let rgba = rig.render(3497.0, Style::Smooth, w, h);
    for y in [100usize, 200, 300] {
        for x in [0usize, 10, 319] {
            assert_eq!(
                pixel(&rgba, w, 5 * x + 2, 3 * y + 1),
                [0; 3],
                "smooth 3497 ({x}, {y})"
            );
        }
    }

    // During the pan the sides stay the picture's own (black) edge.
    let (w, h) = (320, 180);
    for style in [Style::Classic, Style::Smooth] {
        let rgba = rig.render(3480.0, style, w, h);
        assert_eq!(pixel(&rgba, w, 0, 90), [0; 3], "{style:?} 16:9 mid-pan");
    }
}

/// Sharp pixels (sharp-pixels spec §4.3): at rest at 1500×1125 (4.6875 px a
/// column, 2.8125 a row) every output pixel whose footprint lies inside one
/// troll pixel is that pixel's palette colour. Columns 45..=275 only: outside
/// them ruling TC6 extends the painted columns on purpose.
#[test]
fn the_smooth_troll_is_its_pixels() {
    let Some(mut rig) = Rig::new() else { return };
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
    let Some(mut rig) = Rig::new() else { return };
    assert_eq!(rig.pass.runs(), 1, "new runs once");
    for tick in [3000.0, 3000.0, 3500.0, 3500.5, 3600.0] {
        rig.render(tick, Style::Smooth, 320, 180);
    }
    assert_eq!(rig.pass.runs(), 4);
}

/// A classic draw between two smooth draws of one tick changes nothing.
#[test]
fn a_classic_draw_between_smooth_draws_is_harmless() {
    let Some(mut rig) = Rig::new() else { return };
    let first = rig.render(3500.0, Style::Smooth, 320, 180);
    rig.render(3500.0, Style::Classic, 320, 180);
    assert!(rig.render(3500.0, Style::Smooth, 320, 180) == first);
}
