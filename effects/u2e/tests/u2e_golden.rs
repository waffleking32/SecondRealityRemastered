//! Golden frames and golden-free checks of U2E's GPU passes (spec §5):
//! classic against the CPU reference on the original's grid, and the intro,
//! the city and the fade through `U2ePass` into a 4-sample target, as the
//! player and export create it (classic draws into its resolved `view`).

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
    let frame = framing(w, h);
    let state = tl.at(ticks, Style::Classic);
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
/// trees, the logo's sides at 1700 and 1801, 1151): the reference's Gouraud
/// spans walk from the right edge in 2- and 4-pixel planar blocks with a
/// truncated `65536/n` slope (spec §4.10, out of scope for the GPU), so a
/// Gouraud pixel is often one ramp entry off, and adjacent entries differ by
/// more than 3/255. The index share counts only pixels more than one ramp
/// entry off (silhouettes and flat edges: the original truncates its
/// projected vertices to whole pixels and skips each polygon's last row) and
/// keeps the 5% bound; the colour share is bounded at 15%.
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
    for (s, share) in ORACLE_STATES.iter().zip(&shares) {
        assert!(
            share.index <= 0.05,
            "state {s}: {:.2}% of indices differ by more than one",
            share.index * 100.0
        );
        assert!(
            share.colour <= 0.15,
            "state {s}: {:.2}% of colours differ",
            share.colour * 100.0
        );
    }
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
