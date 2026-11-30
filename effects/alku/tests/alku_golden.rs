//! Golden frames and golden-free checks of ALKU's GPU pass (spec §5).
//!
//! Classic: the pass on the original's 320 × 400 grid against the CPU
//! reference, the end against U2A's page. Smooth: the extended landscape, the
//! continuous pan and the distance-field text, checked against classic's text.
//! Both styles' cards, landscape and credits go through `AlkuPass` into a
//! 4-sample target as the player and export create it (the pass draws
//! single-sample into the resolved `view`).

use alku::Data;
use alku::pass::{AlkuPass, HOLD_GRID, ORIGINAL_GRID};
use alku::reference;
use alku::timeline;
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
/// Spec §5's golden ticks: card 1, card 3 (the Dolby logo), the picture
/// fading in, batches 0, 2 and 3, the bare late pan and the end.
const GOLDEN_TICKS: [i64; 8] = [1296, 2296, 2730, 3550, 4600, 5200, 5420, 5551];
/// Spec §5's 19 oracle ticks, whose reference frames hash to the port's.
const ORACLE_TICKS: [i64; 19] = [
    0, 1138, 1296, 1500, 1526, 1896, 2296, 2672, 2746, 2797, 3096, 3426, 3596, 3696, 4096, 4596,
    5196, 5496, 5548,
];

fn framing(width: u32, height: u32) -> Framing {
    Framing { width, height }
}

fn setup() -> Option<(Gpu, Data, AlkuPass)> {
    let gpu = require_adapter()?;
    let data = Data::load().unwrap();
    let pass = AlkuPass::new(&gpu, &data);
    Some((gpu, data, pass))
}

/// `style` at `ticks` into a `w`×`h` target through `xform`, as RGBA8.
fn draw(
    gpu: &Gpu,
    pass: &mut AlkuPass,
    ticks: f64,
    style: Style,
    (w, h): (u32, u32),
    xform: [f32; 4],
) -> Vec<u8> {
    let state = timeline::at(ticks, style);
    render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
        pass.draw(gpu, enc, target, &state, xform, style)
    })
}

/// Classic at `ticks` in a `w`×`h` frame, through the band's view.
fn classic(gpu: &Gpu, pass: &mut AlkuPass, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let xform = landscape::band_transform(&framing(w, h));
    draw(gpu, pass, ticks, Style::Classic, (w, h), xform)
}

/// Smooth at `ticks` in a `w`×`h` frame, through the band's view.
fn smooth(gpu: &Gpu, pass: &mut AlkuPass, ticks: f64, w: u32, h: u32) -> Vec<u8> {
    let xform = landscape::band_transform(&framing(w, h));
    draw(gpu, pass, ticks, Style::Smooth, (w, h), xform)
}

/// A differing pixel: its index, what the GPU gave and what was wanted.
type Mismatch = (usize, [u8; 3], [u8; 3]);

/// How many pixels of `rgba` (RGBA) have an RGB differing from `rgb` (RGB)
/// by more than `tol`, and the first few.
fn mismatches(rgba: &[u8], rgb: &[u8], tol: u8) -> (usize, Vec<Mismatch>) {
    assert_eq!(rgba.len() / 4, rgb.len() / 3);
    let mut first = Vec::new();
    let mut count = 0;
    for (i, (a, b)) in rgba.chunks(4).zip(rgb.chunks(3)).enumerate() {
        if a[..3].iter().zip(b).any(|(x, y)| x.abs_diff(*y) > tol) {
            count += 1;
            if first.len() < 5 {
                first.push((i, [a[0], a[1], a[2]], [b[0], b[1], b[2]]));
            }
        }
    }
    (count, first)
}

/// Spec §5: classic on the original grid is the CPU reference within 1/255
/// (the shader decodes the 6-bit value and the readback encodes it).
#[test]
fn classic_is_the_reference_on_the_original_grid() {
    let Some((gpu, data, mut pass)) = setup() else {
        return;
    };
    for t in ORACLE_TICKS {
        let rgba = draw(
            &gpu,
            &mut pass,
            t as f64,
            Style::Classic,
            (320, 400),
            ORIGINAL_GRID,
        );
        let (count, first) = mismatches(&rgba, &reference::rgb(&data, t), 1);
        assert_eq!(count, 0, "tick {t}: {count} pixels differ, first {first:?}");
    }
}

/// Spec §1 success criterion 5: the end, through the hold page's grid, is
/// U2A's page.
#[test]
fn classic_ends_on_u2as_page() {
    let Some((gpu, data, mut pass)) = setup() else {
        return;
    };
    let rgba = draw(
        &gpu,
        &mut pass,
        5551.0,
        Style::Classic,
        (320, 200),
        HOLD_GRID,
    );
    let page = landscape::panorama::page_rgb(&data.panorama, 320);
    let (count, first) = mismatches(&rgba, &page, 1);
    assert_eq!(count, 0, "{count} pixels differ, first {first:?}");
}

#[test]
fn alku_classic_frames_match_their_goldens() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    for tick in GOLDEN_TICKS {
        for (w, h) in SHAPES {
            let rgba = classic(&gpu, &mut pass, tick as f64, w, h);
            golden::check(&format!("alku-{tick}-classic-{w}x{h}"), w, h, &rgba);
        }
    }
}

#[test]
fn classic_is_black_before_the_cards_and_between_card_3_and_the_picture() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    for (w, h) in SHAPES {
        for tick in [600.0, 2600.0] {
            let rgba = classic(&gpu, &mut pass, tick, w, h);
            assert!(
                rgba.chunks(4).all(|p| p[..3] == [0; 3]),
                "{tick} {w}x{h}: not black"
            );
        }
    }
}

#[test]
fn classic_holds_the_end() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    for (w, h) in SHAPES {
        let end = classic(&gpu, &mut pass, 5549.0, w, h);
        assert!(end.chunks(4).any(|p| p[..3] != [0; 3]), "{w}x{h}: black");
        for tick in [5551.0, 6000.0] {
            assert!(
                classic(&gpu, &mut pass, tick, w, h) == end,
                "{tick} {w}x{h} differs from 5549"
            );
        }
    }
}

/// Ruling AK3: classic keeps the original's black above and below the band.
#[test]
fn classic_portrait_margins_are_black() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (180u32, 320u32);
    let (_, eh) = framing(w, h).fit_inside(320.0, 180.0);
    let upp = eh / f64::from(h);
    let v_of = |j: u32| 90.0 - eh / 2.0 + (f64::from(j) + 0.5) * upp;
    let rgba = classic(&gpu, &mut pass, 3550.0, w, h);
    let row = |j: u32| &rgba[(j * w * 4) as usize..((j + 1) * w * 4) as usize];
    let (mut above, mut below, mut lit) = (0, 0, false);
    for j in 0..h {
        let v = v_of(j);
        if v < -upp || v > 180.0 + upp {
            assert!(
                row(j).chunks(4).all(|p| p[..3] == [0; 3]),
                "row {j} (v = {v:.1}) is not black"
            );
            if v < 0.0 {
                above += 1;
            } else {
                below += 1;
            }
        } else if (upp..180.0 - upp).contains(&v) {
            lit |= row(j).chunks(4).any(|p| p[..3] != [0; 3]);
        }
    }
    assert!(above > 100 && below > 100, "{above} above, {below} below");
    assert!(lit, "the band is black");
}

/// Classic pans a whole pixel every 9 ticks: o = 37 from 3002 to 3010.
#[test]
fn classic_pans_in_steps() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    let a = classic(&gpu, &mut pass, 3003.0, 320, 180);
    let b = classic(&gpu, &mut pass, 3007.9, 320, 180);
    let c = classic(&gpu, &mut pass, 3011.0, 320, 180);
    assert!(a == b, "3003.0 and 3007.9 differ");
    assert!(a != c, "3011.0 equals 3003.0");
}

/// The cards' one-frame flash: the fade-out's step 0 is the full T₃.
#[test]
fn classic_flashes_at_1500() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    let brightest = |rgba: Vec<u8>| rgba.chunks(4).map(|p| p[0]).max().unwrap();
    let flash = brightest(classic(&gpu, &mut pass, 1500.0, 320, 180));
    let held = brightest(classic(&gpu, &mut pass, 1499.0, 320, 180));
    assert_eq!((flash, held), (255, 251));
}

/// Ruling AK3: wider shapes show the panorama's real neighbouring columns.
/// At 420 × 180 the 50 columns left of the band are columns 270–319 at the
/// end's pan of 320.
#[test]
fn classic_wide_shows_the_panoramas_columns() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (420u32, 180u32);
    let rgba = classic(&gpu, &mut pass, 5551.0, w, h);
    let mut margin = Vec::new();
    for y in 0..h as usize {
        for x in 0..50usize {
            let at = (y * w as usize + x) * 4;
            margin.push([rgba[at], rgba[at + 1], rgba[at + 2]]);
        }
    }
    assert!(
        margin.iter().any(|p| *p != margin[0]),
        "the left margin is constant"
    );
    assert!(
        margin.iter().filter(|p| **p != [0; 3]).count() > margin.len() / 2,
        "the left margin is mostly black"
    );
}

#[test]
fn alku_smooth_frames_match_their_goldens() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    for tick in GOLDEN_TICKS {
        for (w, h) in SHAPES {
            let rgba = smooth(&gpu, &mut pass, tick as f64, w, h);
            golden::check(&format!("alku-{tick}-smooth-{w}x{h}"), w, h, &rgba);
        }
    }
}

#[test]
fn smooth_is_black_before_the_cards_and_between_card_3_and_the_picture() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    for (w, h) in SHAPES {
        for tick in [600.0, 2600.0] {
            let rgba = smooth(&gpu, &mut pass, tick, w, h);
            assert!(
                rgba.chunks(4).all(|p| p[..3] == [0; 3]),
                "{tick} {w}x{h}: not black"
            );
        }
    }
}

#[test]
fn smooth_holds_the_end() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    for (w, h) in SHAPES {
        let end = smooth(&gpu, &mut pass, 5549.0, w, h);
        assert!(end.chunks(4).any(|p| p[..3] != [0; 3]), "{w}x{h}: black");
        for tick in [5551.0, 6000.0] {
            assert!(
                smooth(&gpu, &mut pass, tick, w, h) == end,
                "{tick} {w}x{h} differs from 5549"
            );
        }
    }
}

/// Spec §5 and ruling AK3: in 9:16 smooth continues the sky above the band
/// and the ground below it. The top and bottom fifths have no pure black
/// pixel, and the top fifth has a star (a channel ≥ 100/255).
#[test]
fn smooth_portrait_extends_sky_and_ground() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (180u32, 320u32);
    let rgba = smooth(&gpu, &mut pass, 3550.0, w, h);
    let rows = |r: std::ops::Range<u32>| {
        rgba[(r.start * w * 4) as usize..(r.end * w * 4) as usize]
            .chunks(4)
            .map(|p| [p[0], p[1], p[2]])
            .collect::<Vec<_>>()
    };
    let (top, bottom) = (rows(0..h / 5), rows(h - h / 5..h));
    let black = |px: &[[u8; 3]]| px.iter().filter(|p| **p == [0; 3]).count();
    assert_eq!(black(&top), 0, "black pixels in the top fifth");
    assert_eq!(black(&bottom), 0, "black pixels in the bottom fifth");
    let star = top.iter().map(|p| *p.iter().max().unwrap()).max().unwrap();
    eprintln!("brightest top-fifth channel: {star}");
    assert!(star >= 100, "no star in the top fifth (brightest {star})");
}

/// Ruling AK4: smooth pans continuously; half a pixel of pan shows.
#[test]
fn smooth_pans_continuously() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    let a = smooth(&gpu, &mut pass, 3003.0, 320, 180);
    let b = smooth(&gpu, &mut pass, 3007.5, 320, 180);
    assert!(a != b, "3003.0 and 3007.5 are equal");
}

/// Ruling AK5: smooth has no flash at the fade-out's start.
#[test]
fn smooth_has_no_flash() {
    let Some((gpu, _, mut pass)) = setup() else {
        return;
    };
    let brightest = |rgba: Vec<u8>| rgba.chunks(4).map(|p| p[0]).max().unwrap();
    let out = brightest(smooth(&gpu, &mut pass, 1500.0, 320, 180));
    let held = brightest(smooth(&gpu, &mut pass, 1499.0, 320, 180));
    eprintln!("brightest: {held} at 1499, {out} at 1500");
    assert!(held > 200, "the card is dim: {held}");
    assert!(out <= held, "{out} at 1500 against {held} at 1499");
}

/// Ruling AK6: smooth's letters are classic's. At 320 × 180, tick 3550
/// (batch 0), where smooth's coverage is above ½ the classic pixel is level 2
/// or 3, and classic's level-3 pixels are covered.
#[test]
fn smooth_text_is_where_classic_text_is() {
    let Some((gpu, data, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (320u32, 180u32);
    let xform = landscape::band_transform(&framing(w, h));
    let state = timeline::at(3550.0, Style::Smooth);
    let coverage = pass.coverage(&gpu, &state, xform, (w, h));
    assert_eq!(coverage.len(), (w * h) as usize);
    let mask = &data.masks[3];
    // At 320 × 180 one output pixel is one unit: pixel (i, j) has its centre at
    // (u, v) = (i + ½, j + ½), on screen pixel (⌊u⌋, ⌊v/0.6 + 50⌋), as classic samples it.
    let level = |i: u32, j: u32| {
        let l = ((f64::from(j) + 0.5) / 0.6 + 50.0).floor() as usize;
        mask[l * alku::text::WIDTH + i as usize]
    };
    let (mut covered, mut covered_on_text, mut level3, mut level3_covered) = (0, 0, 0, 0);
    for j in 0..h {
        for i in 0..w {
            let on = coverage[(j * w + i) as usize] > 0.5;
            let k = level(i, j);
            covered += usize::from(on);
            covered_on_text += usize::from(on && k >= 2);
            level3 += usize::from(k == 3);
            level3_covered += usize::from(on && k == 3);
        }
    }
    let on_text = covered_on_text as f64 / covered as f64;
    let found = level3_covered as f64 / level3 as f64;
    eprintln!(
        "covered {covered}: {covered_on_text} on level ≥ 2 ({:.2}%); level 3 {level3}: \
         {level3_covered} covered ({:.2}%)",
        on_text * 100.0,
        found * 100.0
    );
    assert!(covered > 300, "{covered} covered pixels");
    assert!(on_text >= 0.98, "{:.2}% on classic text", on_text * 100.0);
    assert!(found >= 0.85, "{:.2}% of level 3 covered", found * 100.0);
}

/// In a window narrower than 80 pixels (more than 4 units a pixel, past the atlas field's ±2
/// units) the text still has no coverage away from its ink: at 40 × 22, card 1's held text, every
/// output pixel whose footprint, widened by 2 units, holds no ink is 0, and some pixel is lit.
#[test]
fn a_tiny_window_has_no_coverage_away_from_the_text() {
    let Some((gpu, data, mut pass)) = setup() else {
        return;
    };
    let (w, h) = (40u32, 22u32);
    let frame = framing(w, h);
    let xform = landscape::band_transform(&frame);
    let state = timeline::at(1296.0, Style::Smooth);
    let coverage = pass.coverage(&gpu, &state, xform, (w, h));
    let mask = &data.masks[0];
    let (ew, eh) = frame.fit_inside(320.0, 180.0);
    let (upx, upy) = (ew / f64::from(w), eh / f64::from(h));
    let (u0, v0) = (160.0 - ew / 2.0, 90.0 - eh / 2.0);
    let ink_near = |i: u32, j: u32| {
        let (u, v) = (u0 + f64::from(i) * upx, v0 + f64::from(j) * upy);
        let (x0, x1) = ((u - 2.0).floor(), (u + upx + 2.0).ceil());
        let (l0, l1) = (
            ((v - 2.0) / 0.6 + 50.0).floor(),
            ((v + upy + 2.0) / 0.6 + 50.0).ceil(),
        );
        (l0.max(0.0) as usize..(l1.min(400.0) as usize)).any(|l| {
            (x0.max(0.0) as usize..(x1.min(320.0) as usize))
                .any(|x| mask[l * alku::text::WIDTH + x] > 0)
        })
    };
    let mut stray = Vec::new();
    for j in 0..h {
        for i in 0..w {
            let a = coverage[(j * w + i) as usize];
            if a > 0.0 && !ink_near(i, j) {
                stray.push((i, j, a));
            }
        }
    }
    assert!(stray.is_empty(), "coverage away from the text: {stray:?}");
    assert!(coverage.iter().any(|&a| a > 0.5), "no text at 40x22");
}
