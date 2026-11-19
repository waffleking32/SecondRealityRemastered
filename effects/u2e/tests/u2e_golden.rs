//! Golden frames and golden-free checks of U2E's GPU passes (spec §5):
//! classic against the CPU reference on the original's grid, and the intro,
//! the city and the fade through `U2ePass` into a 4-sample target, as the
//! player and export create it (classic draws into its resolved `view`,
//! smooth into `msaa_view` with depth).

use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};
use u2e::extended::{Set, set_for};
use u2e::mesh;
use u2e::pass::{DELTA, ORIGINAL_GRID, U2ePass, view_transform};
use u2e::reference;
use u2e::scene::palette;
use u2e::timeline::{Timeline, U2eState};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];

fn framing(w: u32, h: u32) -> Framing {
    Framing {
        width: w,
        height: h,
    }
}

/// A 6-bit DAC entry as the 8-bit sRGB value the readback gives.
fn display8(c: [u8; 3]) -> [u8; 3] {
    c.map(|v| {
        let lin = srgb::decode(f32::from(v) / 63.0);
        (srgb::encode(lin) * 255.0).round() as u8
    })
}

fn draw(
    gpu: &Gpu,
    pass: &mut U2ePass,
    state: &U2eState,
    mesh: &[mesh::Vertex],
    w: u32,
    h: u32,
    xform: [f32; 4],
) -> Vec<u8> {
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, state, mesh, xform)
    })
}

/// Classic at `ticks` in a `w`×`h` target, with the shape's set.
fn render(gpu: &Gpu, pass: &mut U2ePass, tl: &Timeline, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    render_style(gpu, pass, tl, ticks, w, h, Style::Classic)
}

/// `style` at `ticks` in a `w`×`h` target, with the shape's set.
fn render_style(
    gpu: &Gpu,
    pass: &mut U2ePass,
    tl: &Timeline,
    ticks: f64,
    w: u32,
    h: u32,
    style: Style,
) -> Vec<u8> {
    let frame = framing(w, h);
    let state = tl.at(ticks, style);
    let mesh = mesh::build(tl, &state, set_for(&frame));
    draw(gpu, pass, &state, &mesh, w, h, view_transform(&frame))
}

const ORACLE_STATES: [u32; 9] = [1, 151, 451, 951, 1_000, 1_151, 1_451, 1_700, 1_801];

/// An index palette for measuring: entry i shows (i mod 64, i / 64, 63), so
/// the readback names the index, and the cleared void (black, b = 0) reads
/// as the page clear, 255.
fn index_palette() -> [[u8; 3]; 256] {
    std::array::from_fn(|i| [(i & 63) as u8, (i >> 6) as u8, 63])
}

/// The index an [`index_palette`] pixel shows.
fn index_of(p: &[u8], inverse: &[u8; 256]) -> u8 {
    if p[2] < 128 {
        return reference::CLEAR;
    }
    let (lo, hi) = (inverse[usize::from(p[0])], inverse[usize::from(p[1])]);
    (hi << 6) | lo
}

/// One oracle state on the original grid against the reference's rows
/// 25–174: (the share whose colour differs by more than 3/255, the share
/// whose index differs by more than one ramp step).
#[derive(Clone, Copy)]
struct Share {
    colour: f64,
    index: f64,
}

fn shares(gpu: &Gpu, pass: &mut U2ePass, tl: &Timeline, delta: [f32; 2]) -> Vec<Share> {
    let pal = palette();
    // 8-bit value → nearest 6-bit value, for the index palette's readback.
    let inverse: [u8; 256] = std::array::from_fn(|v| {
        (0..64u8)
            .min_by_key(|&c| display8([c, 0, 0])[0].abs_diff(v as u8))
            .unwrap()
    });
    pass.delta = delta;
    let shares = ORACLE_STATES
        .iter()
        .map(|&s| {
            let state = tl.at(280.0 + 2.0 * f64::from(s), Style::Classic);
            assert_eq!(state.whole, s);
            assert_eq!(state.s, f64::from(s));
            let mesh = mesh::build(tl, &state, Set::Stream);
            let rgba = draw(gpu, pass, &state, &mesh, 320, 150, ORIGINAL_GRID);
            pass.upload_palette(gpu, &index_palette());
            let indices = draw(gpu, pass, &state, &mesh, 320, 150, ORIGINAL_GRID);
            pass.upload_palette(gpu, &pal);
            let page = reference::frame(tl.scene(), tl.extended(), s);
            let (mut colour, mut index) = (0, 0);
            for row in 0..150 {
                for x in 0..320 {
                    let reference = page[(row + 25) * 320 + x];
                    let at = (row * 320 + x) * 4;
                    let want = display8(pal[usize::from(reference)]);
                    if want
                        .iter()
                        .zip(&rgba[at..at + 3])
                        .any(|(a, b)| a.abs_diff(*b) > 3)
                    {
                        colour += 1;
                    }
                    if index_of(&indices[at..at + 3], &inverse).abs_diff(reference) > 1 {
                        index += 1;
                    }
                }
            }
            Share {
                colour: f64::from(colour) / 48_000.0,
                index: f64::from(index) / 48_000.0,
            }
        })
        .collect();
    pass.delta = DELTA;
    shares
}

/// Spec §4.1, §5: classic on the original's grid against the CPU reference
/// at the nine oracle states (whole states, the stream set).
///
/// (δx, δy) is the pair of {0, 0.5}² with the fewest colour differences
/// summed over the nine states; the test re-measures all four and asserts
/// that [`DELTA`] is it. Measured on Mesa Dozen (RTX 3090), 2026-11-02, colour
/// share / index share, states 1, 151, 451, 951, 1000, 1151, 1451, 1700, 1801:
///
/// - (0, 0): 0.98/0.98, 1.87/1.76, 13.38/2.89, 3.47/3.23, 4.10/4.02, 5.42/3.92,
///   4.35/2.95, 7.28/4.46, 6.74/4.01 (%; the sum of colour shares is the lowest, 47.6)
/// - (0.5, 0): 0.98/0.98, 2.04/1.93, 12.93/2.85, 4.07/3.77, 4.34/4.24, 5.77/4.14,
///   4.15/2.67, 7.17/4.26, 6.63/4.00 (sum 48.1)
/// - (0, 0.5): 0.98/0.98, 2.05/1.93, 14.61/3.93, 4.06/3.81, 5.25/5.19, 6.11/4.58,
///   5.31/4.06, 8.35/5.27, 7.45/4.62 (sum 54.2)
/// - (0.5, 0.5): 0.98/0.98, 2.23/2.10, 14.69/3.97, 4.60/4.36, 5.37/5.29, 6.56/4.99,
///   4.98/3.60, 8.15/5.15, 7.13/4.50 (sum 54.7)
///
/// The colour share exceeds the plan's 5% at the Gouraud-heavy states (451's
/// trees, the logo's sides at 1700 and 1801, 1151), for two causes, both
/// named in spec §4.5/§4.10 as differences the GPU does not reproduce:
///
/// - the block filler: the reference's Gouraud spans walk from the right edge
///   in 2- and 4-pixel planar blocks with a truncated `65536/n` slope, so a
///   Gouraud pixel is often one ramp entry off;
/// - the near clip: `ZCLIPADDVX` copies the previous vertex's colour to the
///   clipped vertex instead of interpolating. At state 451, 1,543 of the
///   5,035 pixels one entry off, and 93 of the larger differences, lie in
///   near-clipped faces.
///
/// At 451 the ±1 pixels split +1 (GPU higher) 3,803 against −1 1,232.
/// Adjacent ramp entries differ by more than 3/255, so each counts. The index
/// share counts only pixels more than one ramp entry off: silhouettes and flat
/// edges, because the original truncates its projected vertices to whole
/// pixels and never draws a polygon's last row. State 1's 0.98% (469 pixels)
/// is the window's row 174 (320 pixels, always the clear) plus a 149-pixel
/// column.
///
/// Each state is bounded by [`CEILINGS`]: its measured shares at [`DELTA`]
/// plus 0.5 points. A projection shift of δx = 1 and a Gouraud index + 1 each
/// fail at least one state (checked by mutation, Task 4 fix round 1).
#[test]
fn classic_matches_the_reference_on_the_original_grid() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    let mut best: Option<([f32; 2], f64, Vec<Share>)> = None;
    for delta in [[0.0, 0.0], [0.5, 0.0], [0.0, 0.5], [0.5, 0.5]] {
        let shares = shares(&gpu, &mut pass, &tl, delta);
        let total: f64 = shares.iter().map(|s| s.colour).sum();
        eprintln!(
            "delta {delta:?}: {} (colour sum {total:.4})",
            shares
                .iter()
                .map(|s| format!("{:.2}/{:.2}%", s.colour * 100.0, s.index * 100.0))
                .collect::<Vec<_>>()
                .join(" ")
        );
        if best.as_ref().is_none_or(|(_, t, _)| total < *t) {
            best = Some((delta, total, shares));
        }
    }
    let (delta, _, shares) = best.unwrap();
    assert_eq!(delta, DELTA, "the best (δx, δy) over the nine states");
    let over = over_ceilings(&shares);
    assert!(over.is_empty(), "over the ceilings: {over:?}");
}

/// Per oracle state, `(colour %, index %)` ceilings: the shares measured at
/// [`DELTA`] (Dozen and lavapipe agree to 0.01 points) plus 0.5 points.
/// Measured: 1: 0.98/0.98, 151: 1.87/1.76, 451: 13.38/2.89, 951: 3.47/3.23,
/// 1000: 4.10/4.02, 1151: 5.42/3.92, 1451: 4.35/2.95, 1700: 7.28/4.46,
/// 1801: 6.74/4.01.
const CEILINGS: [(f64, f64); 9] = [
    (0.98 + 0.5, 0.98 + 0.5),
    (1.87 + 0.5, 1.76 + 0.5),
    (13.38 + 0.5, 2.89 + 0.5),
    (3.47 + 0.5, 3.23 + 0.5),
    (4.10 + 0.5, 4.02 + 0.5),
    (5.42 + 0.5, 3.92 + 0.5),
    (4.35 + 0.5, 2.95 + 0.5),
    (7.28 + 0.5, 4.46 + 0.5),
    (6.74 + 0.5, 4.01 + 0.5),
];

/// The states whose shares exceed [`CEILINGS`], described.
fn over_ceilings(shares: &[Share]) -> Vec<String> {
    let mut over = Vec::new();
    for ((s, share), (colour, index)) in ORACLE_STATES.iter().zip(shares).zip(CEILINGS) {
        let (c, i) = (share.colour * 100.0, share.index * 100.0);
        if c > colour {
            over.push(format!("state {s}: colour {c:.2}% > {colour:.2}%"));
        }
        if i > index {
            over.push(format!("state {s}: index {i:.2}% > {index:.2}%"));
        }
    }
    over
}

#[test]
fn classic_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    for tick in [85, 284, 1400, 2300, 3700, 3890] {
        for (w, h) in SHAPES {
            let rgba = render(&gpu, &mut pass, &tl, f64::from(tick), w, h);
            golden::check(&format!("u2e-{tick}-classic-{w}x{h}"), w, h, &rgba);
        }
    }
}

#[test]
fn classic_is_black_then_white() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    for (w, h) in [(320, 180), (180, 320), (320, 240)] {
        for (tick, rgb) in [(20.0, [0u8; 3]), (200.0, [255; 3]), (3898.0, [255; 3])] {
            let rgba = render(&gpu, &mut pass, &tl, tick, w, h);
            let odd = rgba.chunks(4).filter(|p| p[..3] != rgb).count();
            assert_eq!(odd, 0, "tick {tick} {w}x{h}: {odd} pixels are not {rgb:?}");
        }
    }
}

#[test]
fn the_first_wall_fills_the_view() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    let rgba = render(&gpu, &mut pass, &tl, 284.0, 320, 180);
    let wall = display8(palette()[26]);
    let count = rgba.chunks(4).filter(|p| p[..3] == wall).count();
    assert!(
        count * 100 >= 95 * 320 * 180,
        "{count} of {} pixels are pal[26]",
        320 * 180
    );
}

#[test]
fn the_void_above_the_logo_is_black() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    let (w, h) = (180, 320);
    let rgba = render(&gpu, &mut pass, &tl, 3700.0, w, h);
    for (i, p) in rgba[..(32 * w * 4) as usize].chunks(4).enumerate() {
        assert_eq!(
            p[..3],
            [0, 0, 0],
            "pixel ({}, {})",
            i as u32 % w,
            i as u32 / w
        );
    }
}

/// The golden ticks (spec §5): the band fading, the first wall, roofs and the
/// ship, `s01`'s forced distance, the logo, fade step 8.
const GOLDEN_TICKS: [u32; 6] = [85, 284, 1400, 2300, 3700, 3890];

#[test]
fn smooth_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    for tick in GOLDEN_TICKS {
        for (w, h) in SHAPES {
            let rgba = render_style(&gpu, &mut pass, &tl, f64::from(tick), w, h, Style::Smooth);
            golden::check(&format!("u2e-{tick}-smooth-{w}x{h}"), w, h, &rgba);
        }
    }
}

#[test]
fn smooth_is_white_in_the_hold_and_at_the_end() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    for (w, h) in [(320, 180), (180, 320), (320, 240)] {
        for tick in [200.0, 3898.0] {
            let rgba = render_style(&gpu, &mut pass, &tl, tick, w, h, Style::Smooth);
            let odd = rgba.chunks(4).filter(|p| p[..3] != [255; 3]).count();
            assert_eq!(odd, 0, "tick {tick} {w}x{h}: {odd} pixels are not white");
        }
    }
}

#[test]
fn the_road_fills_the_void_in_portrait() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    let (w, h) = (180usize, 320usize);
    let rgba = render_style(&gpu, &mut pass, &tl, 1400.0, 180, 320, Style::Smooth);
    let bottom = &rgba[(h * 3 / 4) * w * 4..];
    let black = bottom.chunks(4).filter(|p| p[..3] == [0, 0, 0]).count();
    let total = bottom.len() / 4;
    assert!(
        black * 50 < total,
        "{black} of {total} bottom-quarter pixels are black"
    );
}

#[test]
fn smooth_fades_the_column_in() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    let w = 320usize;
    let rgba = render_style(&gpu, &mut pass, &tl, 16.0, 320, 180, Style::Smooth);
    let at = |x: usize, y: usize| &rgba[(y * w + x) * 4..(y * w + x) * 4 + 3];
    // Tick 16: the column is min(63, 2t) = 32 in 6-bit units.
    let (lo, hi) = (display8([31; 3])[0], display8([33; 3])[0]);
    let centre = at(160, 90);
    assert!(
        centre.iter().all(|&c| (lo..=hi).contains(&c)),
        "centre {centre:?}, want {lo}..={hi}"
    );
    assert_eq!(at(10, 90), [0, 0, 0], "a side pixel");
    // The column's edges, u = 68 and 253, cover whole pixels at 320 wide.
    assert_eq!(at(67, 90), [0, 0, 0]);
    assert_eq!(at(68, 90), centre);
    assert_eq!(at(252, 90), centre);
    assert_eq!(at(253, 90), [0, 0, 0]);
}

/// Review round 3, "a similar transition at the beginning of U2E": in a
/// portrait frame smooth lays the intro out on the frame's side
/// (`srr_core::StripLayout`). The column is a band across the frame, the
/// layout's left side at the top: u ∈ [68, 253) runs down the frame, rows 68
/// to 252 of 320, in 9:16 and in 3:4. Before, it was a column 58% of the
/// width. Tick 40: the band is white on black; tick 85: the strips above and
/// below it are at 36; from 99 the frame is white, as it was.
#[test]
fn the_portrait_intro_is_a_band_across_the_frame() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    for (w, h) in [(180u32, 320u32), (240, 320)] {
        for (tick, sides) in [(40.0, 0u8), (85.0, 36), (99.0, 63), (200.0, 63)] {
            let rgba = render_style(&gpu, &mut pass, &tl, tick, w, h, Style::Smooth);
            let sides = display8([sides; 3]);
            for y in 0..h {
                let want = if (68..253).contains(&y) {
                    [255; 3]
                } else {
                    sides
                };
                for x in 0..w {
                    let at = ((y * w + x) * 4) as usize;
                    assert_eq!(rgba[at..at + 3], want, "{w}x{h} tick {tick} ({x}, {y})");
                }
            }
        }
    }
}

/// Landscape, 4:3 and square frames keep the upright column in smooth, and
/// classic keeps it in every shape. Each of these views is 320 units wide,
/// so pixel x spans u ∈ [x, x + 1)·320/w; smooth's pixels the column's edge
/// crosses are blends and are left out, classic tests the pixel's centre.
#[test]
fn landscape_and_classic_intros_keep_their_column() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    let shapes = [(320u32, 180u32), (320, 240), (240, 240), (180, 320)];
    for (style, shapes) in [(Style::Smooth, &shapes[..3]), (Style::Classic, &shapes[..])] {
        for &(w, h) in shapes {
            // Tick 60: the column is 63 and the sides 0 in both styles.
            let rgba = render_style(&gpu, &mut pass, &tl, 60.0, w, h, style);
            let k = 320.0 / f64::from(w);
            let (mut white, mut black) = (0, 0);
            for x in 0..w {
                let (u0, u1) = (f64::from(x) * k, f64::from(x + 1) * k);
                let want = match style {
                    Style::Classic => (68.0..253.0).contains(&((u0 + u1) / 2.0)),
                    Style::Smooth if u0 >= 68.0 && u1 <= 253.0 => true,
                    Style::Smooth if u1 <= 68.0 || u0 >= 253.0 => false,
                    Style::Smooth => continue,
                };
                white += u32::from(want);
                black += u32::from(!want);
                let want = if want { [255; 3] } else { [0; 3] };
                for y in 0..h {
                    let at = ((y * w + x) * 4) as usize;
                    assert_eq!(rgba[at..at + 3], want, "{style:?} {w}x{h} ({x}, {y})");
                }
            }
            assert!(white > w / 2 && black > w / 3, "{style:?} {w}x{h}");
        }
    }
}

/// Smooth's column edges are exact coverage. At 331 × 180 the view is 331
/// units wide, u = x − 5.5 at a pixel's left edge, so pixels 73 and 258 are
/// half covered by the column u ∈ [68, 253).
#[test]
fn smooth_column_edges_are_exact_coverage() {
    let Some(gpu) = require_adapter() else { return };
    let tl = Timeline::new();
    let mut pass = U2ePass::new(&gpu);
    let (w, h) = (331u32, 180u32);
    // Tick 40: the column is 63, the sides 0.
    let state = tl.at(40.0, Style::Smooth);
    let rgba = draw(
        &gpu,
        &mut pass,
        &state,
        &[],
        w,
        h,
        view_transform(&framing(w, h)),
    );
    let at = |x: u32| rgba[((90 * w + x) * 4) as usize];
    // Half of white in linear light.
    let half = (srgb::encode(0.5) * 255.0).round() as u8;
    for (x, want) in [
        (72, 0),
        (73, half),
        (74, 255),
        (257, 255),
        (258, half),
        (259, 0),
    ] {
        assert!(at(x).abs_diff(want) <= 1, "pixel {x}: {} vs {want}", at(x));
    }
}
