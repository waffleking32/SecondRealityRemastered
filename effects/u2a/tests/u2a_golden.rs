//! Golden frames and golden-free checks of U2A's GPU passes (spec §5).
//! Classic: against the CPU reference on the original's grid, the hold
//! against the port's frame. Both styles: the landscape and ships through
//! `U2aPass` into a 4-sample target as the player and export create it
//! (classic draws into its resolved 1-sample `view`, smooth into the
//! multisampled one).

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};
use u2a::pass::{FULL_GRID, ORIGINAL_GRID, U2aPass};
use u2a::scene::{background, palette};
use u2a::timeline::{Phase, Timeline, U2aState};
use visu::fixed::{DrawConfig, OrderHacks};
use visu::poses::{PoseSource, Stream};
use visu::reference::{self, Clear};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
/// Spec §5's golden ticks: the hold, the Sippi overhead, the Sippi receding,
/// three ships near, the ships banking away, the last specks.
const GOLDEN_TICKS: [u32; 6] = [500, 1100, 1250, 1320, 1400, 1545];
/// Spec §5's twelve oracle states.
const ORACLE_STATES: [u32; 12] = [0, 23, 44, 99, 152, 204, 262, 297, 350, 402, 451, 504];

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

fn setup() -> Option<(Gpu, Timeline, U2aPass)> {
    let gpu = require_adapter()?;
    let tl = Timeline::new();
    let pass = U2aPass::new(&gpu, &tl);
    Some((gpu, tl, pass))
}

/// A 6-bit DAC entry as the 8-bit sRGB value the readback gives.
fn display8(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| {
        let lin = srgb::decode(f32::from(v) / 63.0);
        (srgb::encode(lin) * 255.0).round() as u8
    })
}

/// Classic whole state `s` in Flight, built directly: states 503 and 504
/// lie past the timeline's last Flight tick (s < 503) but are oracle states.
fn whole_state(s: u32) -> U2aState {
    U2aState {
        phase: Phase::Flight,
        s: f64::from(s),
        whole: s,
        overlay: 0.0,
        style: Style::Classic,
    }
}

/// `state` into a `w`×`h` target through `xform`, with `poses`, as RGBA8.
#[allow(clippy::too_many_arguments)]
fn draw_with(
    gpu: &Gpu,
    pass: &mut U2aPass,
    tl: &Timeline,
    poses: &dyn PoseSource,
    state: &U2aState,
    (w, h): (u32, u32),
    xform: [f32; 4],
) -> Vec<u8> {
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw_with(gpu, enc, target, tl, poses, state, xform)
    })
}

/// Classic at `ticks` in a `w`×`h` frame, through the band's view, with the
/// timeline's poses.
fn classic(gpu: &Gpu, pass: &mut U2aPass, tl: &Timeline, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    render(gpu, pass, tl, ticks, w, h, Style::Classic)
}

/// Smooth at `ticks`, as [`classic`].
fn smooth(gpu: &Gpu, pass: &mut U2aPass, tl: &Timeline, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    render(gpu, pass, tl, ticks, w, h, Style::Smooth)
}

fn render(
    gpu: &Gpu,
    pass: &mut U2aPass,
    tl: &Timeline,
    ticks: f64,
    w: u32,
    h: u32,
    style: Style,
) -> Vec<u8> {
    let state = tl.at(ticks, style);
    let xform = landscape::band_transform(&framing(w, h));
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, tl, &state, xform)
    })
}

/// Pixels of two RGBA frames whose RGB differs by more than `tol`.
fn differing(a: &[u8], b: &[u8], tol: u8) -> usize {
    assert_eq!(a.len(), b.len());
    a.chunks(4)
        .zip(b.chunks(4))
        .filter(|(p, q)| {
            p[..3]
                .iter()
                .zip(&q[..3])
                .any(|(x, y)| x.abs_diff(*y) > tol)
        })
        .count()
}

/// An index palette for measuring the objects: entry i shows
/// (i mod 64, i / 64, `blue`), so the readback names the index. The
/// landscape keeps its own colours, so a pixel whose blue is the same with
/// `blue` 0 and 63 is landscape, and its index is the background's.
fn index_palette(blue: u8) -> [[u8; 3]; 256] {
    std::array::from_fn(|i| [(i & 63) as u8, (i >> 6) as u8, blue])
}

/// One oracle state on the original grid against the reference's rows
/// 25–174: the share whose colour differs by more than 3/255, and the share
/// whose index differs by more than one ramp step.
#[derive(Clone, Copy, Debug)]
struct Share {
    colour: f64,
    index: f64,
}

/// Per oracle state, `(colour %, index %)` ceilings: the shares measured on
/// Mesa Dozen (RTX 3090), 2026-11-02, plus 0.1 points (lavapipe agrees to
/// 0.002 points). U2E's 0.5-point margin is too loose here: a projection
/// shift of δx = ±1 adds at most 0.18 points (+1: 44 0.873/0.842, 99
/// 1.696/1.696, 297 1.400/1.019; −1: 44 0.800, 99 1.723, 152 1.696, 297
/// 1.558), and a Gouraud index + 1 adds 0.52 points at 262 (1.610) and 0.34
/// at 297 (1.608). Measured, colour/index %: 0: 0.000/0.000, 23: 0.213/0.210,
/// 44: 0.698/0.660, 99: 1.519/1.519, 152: 1.465/1.465, 204: 0.508/0.508,
/// 262: 1.092/0.646, 297: 1.267/0.848, 350: 0.283/0.244, 402: 0.146/0.144,
/// 451: 0.058/0.058, 504: 0.037/0.037. The colour share is also held to spec
/// §5's 2%.
const CEILINGS: [(f64, f64); 12] = [
    (0.000 + 0.1, 0.000 + 0.1),
    (0.213 + 0.1, 0.210 + 0.1),
    (0.698 + 0.1, 0.660 + 0.1),
    (1.519 + 0.1, 1.519 + 0.1),
    (1.465 + 0.1, 1.465 + 0.1),
    (0.508 + 0.1, 0.508 + 0.1),
    (1.092 + 0.1, 0.646 + 0.1),
    (1.267 + 0.1, 0.848 + 0.1),
    (0.283 + 0.1, 0.244 + 0.1),
    (0.146 + 0.1, 0.144 + 0.1),
    (0.058 + 0.1, 0.058 + 0.1),
    (0.037 + 0.1, 0.037 + 0.1),
];

/// Spec §4.5, §5: classic on the original's grid against the CPU reference
/// at the twelve oracle states (whole states, the stream's set), rows 25–174
/// through the merged palette, within 3/255 (the colour share), and through
/// an index palette, within one ramp entry (the index share).
///
/// Each state is bounded by [`CEILINGS`] (its measured shares plus 0.1
/// points); spec §5's 2% bound holds for every state's colour share too. The
/// landscape is exact; what differs are object edges (the original truncates
/// projected vertices to whole pixels and never draws a polygon's last row)
/// and the ships' Gouraud pixels (the block filler's quantisation, as U2E's
/// test explains). A projection shift of δx = 1 and a Gouraud index + 1 each
/// fail at least one state (checked by mutation, Task 5 review fix).
#[test]
fn classic_matches_the_reference_on_the_original_grid() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let pal = palette();
    // 8-bit value → nearest 6-bit value, for the index palette's readback.
    let inverse: [u8; 256] = std::array::from_fn(|v| {
        (0..64u8)
            .min_by_key(|&c| display8([c, 0, 0])[0].abs_diff(v as u8))
            .unwrap()
    });
    let picture = background();
    let stream = Stream(tl.replay());
    let mut shares = Vec::new();
    for s in ORACLE_STATES {
        let state = whole_state(s);
        let draw = |pass: &mut U2aPass| {
            draw_with(&gpu, pass, &tl, &stream, &state, (320, 150), ORIGINAL_GRID)
        };
        let rgba = draw(&mut pass);
        pass.set_object_palette(&gpu, &index_palette(63));
        let indices = draw(&mut pass);
        pass.set_object_palette(&gpu, &index_palette(0));
        let unlit = draw(&mut pass);
        pass.set_object_palette(&gpu, &pal);
        let cfg = DrawConfig::at(tl.replay(), s, OrderHacks::None);
        let page = reference::frame(tl.scene(), &stream, s, &cfg, Clear::Picture(&picture));
        let (mut colour, mut index) = (0, 0);
        for row in 0..150 {
            for x in 0..320 {
                let i = (row + 25) * 320 + x;
                let reference = page[i];
                let at = (row * 320 + x) * 4;
                let want = display8(pal[usize::from(reference)]);
                if want
                    .iter()
                    .zip(&rgba[at..at + 3])
                    .any(|(a, b)| a.abs_diff(*b) > 3)
                {
                    colour += 1;
                }
                let p = &indices[at..at + 3];
                let got = if p[2] != unlit[at + 2] {
                    (inverse[usize::from(p[1])] << 6) | inverse[usize::from(p[0])]
                } else {
                    picture[i]
                };
                if got.abs_diff(reference) > 1 {
                    index += 1;
                }
            }
        }
        shares.push(Share {
            colour: f64::from(colour) / 48_000.0,
            index: f64::from(index) / 48_000.0,
        });
    }
    eprintln!(
        "shares (colour/index): {}",
        ORACLE_STATES
            .iter()
            .zip(&shares)
            .map(|(s, sh)| format!("{s}: {:.3}/{:.3}%", sh.colour * 100.0, sh.index * 100.0))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mut over = Vec::new();
    for ((s, share), (colour, index)) in ORACLE_STATES.iter().zip(&shares).zip(CEILINGS) {
        let (c, i) = (share.colour * 100.0, share.index * 100.0);
        if c > colour.min(2.0) {
            over.push(format!(
                "state {s}: colour {c:.3}% > {:.3}%",
                colour.min(2.0)
            ));
        }
        if i > index {
            over.push(format!("state {s}: index {i:.3}% > {index:.3}%"));
        }
    }
    assert!(over.is_empty(), "over the ceilings: {over:?}");
}

/// Spec §4.3, §5: the lead-ins (the Sippi from state 2, ship 1 from 253) stay
/// out of the band: whole states 10, 257, 258 and 259 on the original's grid with
/// `U2aPoses` against the stream's own set differ in at most 0.5% of pixels.
/// Measured on Mesa Dozen and lavapipe, 2026-11-02: 0 of 48,000 pixels at
/// states 10 and 257, and at 258 and 259, where one of ship 1's lead-in
/// vertices is in the band (spec §4.3) but draws no visible pixel.
#[test]
fn the_lead_ins_stay_out_of_the_band() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let stream = Stream(tl.replay());
    for s in [10, 257, 258, 259] {
        let state = whole_state(s);
        let ours = draw_with(
            &gpu,
            &mut pass,
            &tl,
            tl.poses(),
            &state,
            (320, 150),
            ORIGINAL_GRID,
        );
        let theirs = draw_with(
            &gpu,
            &mut pass,
            &tl,
            &stream,
            &state,
            (320, 150),
            ORIGINAL_GRID,
        );
        let count = differing(&ours, &theirs, 3);
        eprintln!("state {s}: {count} of 48000 pixels differ");
        assert!(count * 200 <= 48_000, "state {s}: {count} pixels differ");
    }
}

/// Spec §5: classic's hold through the whole screen's grid is the port's
/// frame, `reference::rgb(background, palette)` (whose SHA-256 the port
/// oracle pins), within 1/255 in every pixel.
#[test]
fn the_classic_hold_is_the_ports_frame() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let state = tl.at(500.0, Style::Classic);
    assert_eq!(state.phase, Phase::Hold);
    let rgba = render_to_rgba_samples(&gpu, 320, 200, SAMPLES, |enc, target| {
        pass.draw(&gpu, enc, target, &tl, &state, FULL_GRID)
    });
    let want = reference::rgb(&background(), &palette());
    let mut bad = Vec::new();
    for (i, (p, q)) in rgba.chunks(4).zip(want.chunks(3)).enumerate() {
        if p[..3].iter().zip(q).any(|(x, y)| x.abs_diff(*y) > 1) {
            bad.push((i % 320, i / 320, [p[0], p[1], p[2]], [q[0], q[1], q[2]]));
        }
    }
    assert!(
        bad.is_empty(),
        "{} pixels differ, first {:?}",
        bad.len(),
        &bad[..bad.len().min(5)]
    );
}

#[test]
fn u2a_classic_frames_match_their_goldens() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    for tick in GOLDEN_TICKS {
        for (w, h) in SHAPES {
            let rgba = classic(&gpu, &mut pass, &tl, f64::from(tick), w, h);
            golden::check(&format!("u2a-{tick}-classic-{w}x{h}"), w, h, &rgba);
        }
    }
}

/// Spec §4.4: from the teardown on, classic is the bare landscape.
#[test]
fn the_classic_end_is_the_hold() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    for (w, h) in SHAPES {
        let hold = classic(&gpu, &mut pass, &tl, 500.0, w, h);
        for tick in [1551.0, 3000.0] {
            let end = classic(&gpu, &mut pass, &tl, tick, w, h);
            assert!(end == hold, "tick {tick} {w}x{h} is not the hold");
        }
    }
}

/// Ruling UA5: classic keeps the original's black above and below the band.
#[test]
fn classic_portrait_keeps_the_black_margins() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (180u32, 320u32);
    let rgba = classic(&gpu, &mut pass, &tl, 500.0, w, h);
    let [_, sy, _, oy] = landscape::band_transform(&framing(w, h));
    let (mut above, mut below, mut band) = (0, 0, 0);
    for y in 0..h as usize {
        let ndc_y = 1.0 - (y as f32 + 0.5) / h as f32 * 2.0;
        let v = (ndc_y - oy) / sy;
        let row = &rgba[y * w as usize * 4..][..w as usize * 4];
        let black = row.chunks(4).all(|p| p[..3] == [0; 3]);
        // A margin of a hundredth of a unit keeps clear of the tie bias.
        if v < -0.01 {
            assert!(black, "row {y} (v {v}) above the band is not black");
            above += 1;
        } else if v >= 180.01 {
            assert!(black, "row {y} (v {v}) below the band is not black");
            below += 1;
        } else if (0.01..179.99).contains(&v) {
            assert!(!black, "row {y} (v {v}) in the band is black");
            band += 1;
        }
    }
    // 194.4 units above and below at 16/9 units a pixel: 109 rows each.
    assert_eq!((above, below), (109, 109), "margin rows");
    assert!(band >= 100, "{band} band rows");
}

/// Ruling UA5: wider than 16:9, classic's left margin shows the panorama's
/// real columns 270–319, its right margin repeats column 639.
#[test]
fn classic_wide_shows_the_panoramas_columns() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (420usize, 180usize);
    let rgba = classic(&gpu, &mut pass, &tl, 500.0, w as u32, h as u32);
    let column = |x: usize| -> Vec<u8> {
        (0..h)
            .flat_map(|y| rgba[(y * w + x) * 4..][..3].to_vec())
            .collect()
    };
    let left: Vec<Vec<u8>> = (0..50).map(column).collect();
    let mut distinct = left.clone();
    distinct.sort();
    distinct.dedup();
    assert!(
        distinct.len() > 10,
        "the 50 columns left of the band have {} distinct contents",
        distinct.len()
    );
    // Panorama column 319 against U2A's page's first column, 320: the
    // margin's last column is not a copy of the band's first.
    assert_ne!(left[49], column(50), "column 319 repeats column 320");
    let right = column(w - 1);
    assert!((w - 50..w).all(|x| column(x) == right), "right margin");
}

/// Spec §4.5: classic cuts the last ships at the teardown, so they are still
/// on screen half a tick before.
#[test]
fn classic_cuts_the_last_ships() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let hold = classic(&gpu, &mut pass, &tl, 500.0, 320, 180);
    let last = classic(&gpu, &mut pass, &tl, 1550.5, 320, 180);
    let count = differing(&hold, &last, 0);
    assert!(count >= 5, "{count} pixels differ from the hold");
}

#[test]
fn u2a_smooth_frames_match_their_goldens() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    for tick in GOLDEN_TICKS {
        for (w, h) in SHAPES {
            let rgba = smooth(&gpu, &mut pass, &tl, f64::from(tick), w, h);
            golden::check(&format!("u2a-{tick}-smooth-{w}x{h}"), w, h, &rgba);
        }
    }
}

/// Spec §4.4, §4.6: from the teardown on, smooth is the bare landscape.
#[test]
fn smooth_ends_on_the_landscape() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    for (w, h) in SHAPES {
        let hold = smooth(&gpu, &mut pass, &tl, 500.0, w, h);
        for tick in [1551.0, 3000.0] {
            let end = smooth(&gpu, &mut pass, &tl, tick, w, h);
            assert!(end == hold, "tick {tick} {w}x{h} is not the hold");
        }
    }
}

/// Ruling UA5 (AK-M2): in portrait smooth continues the sky above the band
/// with stars and the ice below it, so no pixel of the top and bottom fifths
/// is black, and some top-fifth pixel is a star.
#[test]
fn smooth_portrait_extends_sky_and_ground() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (180usize, 320usize);
    let rgba = smooth(&gpu, &mut pass, &tl, 500.0, w as u32, h as u32);
    let fifth = h / 5 * w * 4;
    let (top, bottom) = (&rgba[..fifth], &rgba[rgba.len() - fifth..]);
    for (name, part) in [("top", top), ("bottom", bottom)] {
        let black = part.chunks(4).filter(|p| p[..3] == [0; 3]).count();
        assert_eq!(black, 0, "{black} black pixels in the {name} fifth");
    }
    let brightest = top
        .chunks(4)
        .map(|p| p[..3].iter().copied().max().unwrap())
        .max()
        .unwrap();
    assert!(brightest >= 100, "no star in the top fifth: {brightest}");
}

/// Spec §4.3, ruling UA4: at tick 1060 (s 12) the Sippi's lead-in shows
/// above the band in portrait, but in 16:9 it barely reaches the frame.
///
/// Measured on Mesa Dozen and lavapipe, 2026-11-02: in 180×320's top fifth
/// 11,495 pixels differ (lavapipe 11,497); at 320×180, 0 pixels (0.000%) in
/// both styles (the Sippi is still wholly above the band).
#[test]
fn the_sippi_slides_in_above_the_band() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (180usize, 320usize);
    let hold = smooth(&gpu, &mut pass, &tl, 500.0, w as u32, h as u32);
    let sippi = smooth(&gpu, &mut pass, &tl, 1060.0, w as u32, h as u32);
    let fifth = h / 5 * w * 4;
    let top = differing(&hold[..fifth], &sippi[..fifth], 3);
    eprintln!("180x320 top fifth: {top} pixels differ");
    assert!(top > 0, "the top fifth is the hold's");
    for style in [Style::Classic, Style::Smooth] {
        let hold = render(&gpu, &mut pass, &tl, 500.0, 320, 180, style);
        let sippi = render(&gpu, &mut pass, &tl, 1060.0, 320, 180, style);
        let count = differing(&hold, &sippi, 3);
        eprintln!(
            "{style:?} 320x180: {count} pixels ({:.3}%) differ",
            count as f64 / 576.0
        );
        assert!(count * 100 <= 320 * 180, "{style:?}: {count} pixels differ");
    }
}

/// Ruling UA6: smooth's end overlay has faded the last ships by tick 1550.9.
///
/// Measured on Mesa Dozen and lavapipe, 2026-11-02: 12 of 57,600 pixels
/// (0.02%) differ by more than 3/255.
#[test]
fn smooth_fades_the_last_ships() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let hold = smooth(&gpu, &mut pass, &tl, 500.0, 320, 180);
    let last = smooth(&gpu, &mut pass, &tl, 1550.9, 320, 180);
    let count = differing(&hold, &last, 3);
    eprintln!("{count} pixels differ by more than 3/255");
    assert!(
        count * 200 <= 320 * 180,
        "{count} pixels differ from the hold"
    );
}

/// Smooth's decals (`u2a::decals`): at tick 1100 every one of the Sippi's
/// lighter panels shows, as in classic's painter's order, though about half
/// of them lie inside the hull. The panels' pixels (a grey from 125/255 up)
/// in the top 40 rows number at least 90% of classic's.
///
/// Measured on Mesa Dozen, 2026-11-02: classic 1,699 panel pixels, smooth
/// 1,622 (883 without the decal depths).
#[test]
fn smooth_shows_every_sippi_panel() {
    let Some((gpu, tl, mut pass)) = setup() else {
        return;
    };
    let panels = |rgba: &[u8]| {
        rgba[..320 * 40 * 4]
            .chunks(4)
            .filter(|p| p[0] >= 125 && p[0] < 160 && p[0] == p[1] && p[1] == p[2])
            .count()
    };
    let classic = panels(&render(
        &gpu,
        &mut pass,
        &tl,
        1100.0,
        320,
        180,
        Style::Classic,
    ));
    let smooth = panels(&render(
        &gpu,
        &mut pass,
        &tl,
        1100.0,
        320,
        180,
        Style::Smooth,
    ));
    eprintln!("panel pixels: classic {classic}, smooth {smooth}");
    assert!(classic > 1000, "classic shows {classic} panel pixels");
    assert!(
        smooth * 10 >= classic * 9,
        "smooth {smooth} of classic's {classic}"
    );
}
