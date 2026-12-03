//! U2E's opening over JPLOGO's settled picture (spec §1, §3, §4.2; rulings U16–U18): tick 0 is
//! JPLOGO's last frame, the picture whitens by U2E's fade-in over ticks 0–32 and holds white to
//! 48, the column takes over at 49 (smooth: grows from the picture's rectangle to the column's
//! over 49–67), and from 68 on nothing has changed.
//!
//! The classic reference is adapted from the port: `SecondRealityRust/bins/secondreality/src/`
//! `parts/u2e.rs` (`U2e::prepare`'s DAC capture and `U2e::fade_in_step`, its upload one tick
//! later) over the screen and DAC `parts/jplogo.rs` hands on (the settled jelly, and its
//! 512-byte `setpalarea` upload over a cleared DAC), as the port's whole-demo run has them when
//! U2E starts.

use logos::jelly::Jelly;
use logos::picture::{self, HEIGHT, WIDTH};
use logos::timeline::Kind;
use logos::{JellyPicture, Logo};
use srr_core::{Framing, Style};
use srr_gpu::golden::{
    self, SHAPES, assert_pure_function_of_time, display8, pixel, render_effect, sha256_hex,
};
use srr_gpu::{require_adapter, srgb};
use u2e::U2e;

/// JPLOGO's last tick, as the whole-demo run shows it last (its segment is 785 ticks long, so
/// its last frame is local tick 784 and a fraction).
const JPLOGO_LAST: [f64; 2] = [784.0, 784.999];

/// U2E's tick 0 is JPLOGO's last frame, byte for byte, in both styles and four shapes: the same
/// pass draws the same state, so the change of part does not show. Classic holds it to 0.999.
#[test]
fn u2e_begins_on_jplogos_last_frame() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut jplogo = Logo::jplogo(style);
        let mut u2e = U2e::new(style);
        for (w, h) in SHAPES.into_iter().chain([(400, 300), (192, 108)]) {
            let last = render_effect(&gpu, &mut jplogo, JPLOGO_LAST[0], w, h);
            assert!(!golden::is_flat(&last), "{style} {w}x{h}: flat");
            let held = render_effect(&gpu, &mut jplogo, JPLOGO_LAST[1], w, h);
            assert!(held == last, "{style} {w}x{h}: JPLOGO's last tick moves");
            let ticks: &[f64] = match style {
                Style::Classic => &[0.0, 0.999],
                Style::Smooth => &[0.0],
            };
            for &t in ticks {
                let first = render_effect(&gpu, &mut u2e, t, w, h);
                let off = first
                    .chunks(4)
                    .zip(last.chunks(4))
                    .filter(|(a, b)| a != b)
                    .count();
                assert_eq!(
                    off, 0,
                    "{style} {w}x{h}: U2E {t} differs from JPLOGO's last"
                );
            }
        }
    }
}

/// The DAC JPLOGO hands on (`setpalarea` uploads 512 bytes over a cleared DAC: the file's
/// entries 0–169, entry 170's red and green, 171–255 black; entry 64 blacked), then U2E's
/// `fpal` after `steps` of `for(a=3;a<768-6;a++) fpal[a]=min(63, fpal[a]+2)`.
fn port_dac(steps: u32) -> [[u8; 3]; 256] {
    let strip = picture::jplogo_strip().unwrap();
    let mut fpal: Vec<u8> = strip.palette.iter().flatten().copied().collect();
    for _ in 0..steps {
        for byte in &mut fpal[3..768 - 6] {
            *byte = (*byte + 2).min(63);
        }
    }
    std::array::from_fn(|i| [fpal[3 * i], fpal[3 * i + 1], fpal[3 * i + 2]])
}

/// The port's screen at U2E tick `tick` (< 49): JPLOGO's settled 320×400 screen, and the DAC with
/// the fade-in's step `min(tick, 33)` (the mutation is uploaded on the tick after it is made, so
/// step n shows at tick n).
fn port_screen(tick: u32) -> (Vec<u8>, [[u8; 3]; 256]) {
    let strip = picture::jplogo_strip().unwrap();
    let vram = Jelly::new().classic_indices(&strip, Kind::Jp.last_tick());
    (vram, port_dac(tick.min(33)))
}

/// The port's `.rgb` frame dump of `rows` rows of a 320-wide screen.
fn rgb(vram: &[u8], dac: &[[u8; 3]; 256], rows: usize) -> Vec<u8> {
    vram[..rows * WIDTH]
        .iter()
        .flat_map(|&i| dac[usize::from(i)].map(srgb::widen6))
        .collect()
}

/// The port's whole-demo frames, `secondreality --block 3 --headless --no-audio --dump-frames …`
/// (JPLOGO to frame 17417, U2E's tick n at frame 17418 + n): the SHA-256 of their `.rgb` dumps.
/// JPLOGO's is its 320×400 screen; U2E's are 320×200, because the port switches to U2E's
/// 200-line view when the part starts, where the original keeps JPLOGO's 400-line mode until the
/// CRTC 9 write after the first `fadeset` (`U2E.C:302-308`): those hash the screen's rows 0–199.
const PORT_FRAMES: [(u32, u32, &str); 8] = [
    (
        0,
        17418,
        "17eaa8c4c40728916a2d6edd4dd0ce6adcd751108f2567dc2ea9c75389a3170f",
    ),
    (
        1,
        17419,
        "ac01a24a3631ea48132eea4563aa3a15b6dfbc73edf174f6a6f3712adecff851",
    ),
    (
        16,
        17434,
        "751c6f35c43048cdbb20415443efd9b291aab65082104bf79d16da8a79da99ff",
    ),
    (
        31,
        17449,
        "55d628f3816389129480dd4df35188a746a276e3c336d51da372c0ba6e225d44",
    ),
    (
        32,
        17450,
        "6eb4e4cde52af29a4eda297e9ad0fb10b0625ae823106a995976af4968edbe7c",
    ),
    (
        33,
        17451,
        "6eb4e4cde52af29a4eda297e9ad0fb10b0625ae823106a995976af4968edbe7c",
    ),
    (
        48,
        17466,
        "6eb4e4cde52af29a4eda297e9ad0fb10b0625ae823106a995976af4968edbe7c",
    ),
    // Tick 49: `fadeset`'s page, indices 0 and 252–254, the same white column (`6eb4e4cd…` is
    // also the stand-alone run's band at boot 467).
    (
        49,
        17467,
        "6eb4e4cde52af29a4eda297e9ad0fb10b0625ae823106a995976af4968edbe7c",
    ),
];

/// JPLOGO's last frame in the same run, frame 17417 (and every settled JPLOGO frame).
const PORT_JPLOGO_LAST: &str = "ec3de2bb823772bf275387ab122e12e17b1d27a140ec9be8a71faa7d1bd3cb37";

/// The reference is the port's: JPLOGO's settled screen through the inherited DAC hashes to
/// JPLOGO's last frame, and through the fade-in's steps to U2E's frames (their rows 0–199).
#[test]
fn the_reference_screens_are_the_ports_frames() {
    let (vram, dac) = port_screen(0);
    assert_eq!(sha256_hex(&rgb(&vram, &dac, HEIGHT)), PORT_JPLOGO_LAST);
    for (tick, frame, want) in PORT_FRAMES {
        let (vram, dac) = port_screen(tick.min(48));
        assert_eq!(
            sha256_hex(&rgb(&vram, &dac, 200)),
            want,
            "tick {tick}, port frame {frame}"
        );
    }
}

/// What the inherited DAC means here: the screen shows index 0 around the picture and strip
/// indices 1–65 inside it, all of them in the fade-in's 1–253; the entries JPLOGO's short upload
/// left black (171–255) are not on screen, and the one that matters later is 254, which the
/// fade-in skips: it stays black, so `fadeset`'s sides (index 254) are black at tick 49.
#[test]
fn the_inherited_dac_keeps_the_sides_black() {
    let dac = port_dac(33);
    assert_eq!(dac[0], [0; 3]);
    assert!(dac[1..=253].iter().all(|e| *e == [63; 3]));
    assert_eq!(dac[254], [0; 3]);
    assert_eq!(dac[255], [0; 3]);
    let inherited = port_dac(0);
    assert!(inherited[171..].iter().all(|e| *e == [0; 3]));
    let (vram, _) = port_screen(0);
    assert!(vram.iter().all(|&i| i <= 65));
}

/// Classic at 4:3 (1600×1200: a 320×400 cell is 5×3 output pixels) is the reference screen
/// through the reference DAC, every cell within 1/255: the inherited picture (0), whitening
/// steps 1, 8, 16, 24 and 31, white at 32, and the hold (33, 40, 48).
#[test]
fn classic_whitening_is_the_ports() {
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (1600u32, 1200u32);
    let mut effect = U2e::new(Style::Classic);
    for tick in [0u32, 1, 8, 16, 24, 31, 32, 33, 40, 48] {
        let (vram, dac) = port_screen(tick);
        let rgba = render_effect(&gpu, &mut effect, f64::from(tick), w, h);
        let mut worst = 0u8;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let got = pixel(&rgba, w, 5 * x + 2, 3 * y + 1);
                let want = display8(dac[usize::from(vram[y * WIDTH + x])]);
                let d = (0..3).map(|c| got[c].abs_diff(want[c])).max().unwrap();
                assert!(
                    d <= 1,
                    "tick {tick} cell ({x}, {y}): {got:?}, want {want:?}"
                );
                worst = worst.max(d);
            }
        }
        println!("tick {tick}: 128000 cells, worst {worst}/255");
    }
}

/// The pixels wholly inside `r` (output pixels) are white and those wholly outside black.
fn assert_white_rect(rgba: &[u8], w: u32, h: u32, r: [f64; 4], what: &str) {
    let (mut inside, mut outside) = (0, 0);
    for y in 0..h {
        for x in 0..w {
            let (x0, y0) = (f64::from(x), f64::from(y));
            let p = pixel(rgba, w, x as usize, y as usize);
            if x0 >= r[0] && x0 + 1.0 <= r[2] && y0 >= r[1] && y0 + 1.0 <= r[3] {
                assert_eq!(p, [255; 3], "{what} ({x}, {y}) inside");
                inside += 1;
            } else if x0 + 1.0 <= r[0] || x0 >= r[2] || y0 + 1.0 <= r[1] || y0 >= r[3] {
                assert_eq!(p, [0; 3], "{what} ({x}, {y}) outside");
                outside += 1;
            }
        }
    }
    assert!(
        inside > 0 && outside > 0,
        "{what}: {inside} in, {outside} out"
    );
}

/// Smooth's white rectangle: the whitened picture's to tick 49, then over 49–67 a smoothstep to
/// the column's (in a portrait frame the band's), which it is from 67 as before. At 49 the
/// intro's exact coverage takes over from the picture's four samples a pixel: only the
/// rectangle's edge pixels may change (measured: none at 9:16, 4:3, 1920×1080 and 1080×1920; at
/// 320×180 the 180 pixels of one edge column, by 1/255).
#[test]
fn smooth_grows_the_white_from_the_picture_to_the_column() {
    let Some(gpu) = require_adapter() else { return };
    let mut effect = U2e::new(Style::Smooth);
    for (w, h) in SHAPES
        .into_iter()
        .chain([(320, 240), (1920, 1080), (1080, 1920)])
    {
        let frame = Framing::new(w, h);
        let a = JellyPicture::rect(&frame, Style::Smooth);
        // The column's (band's) rectangle, from the intro's layout: u ∈ [68, 253) of 320.
        let (fw, fh) = (f64::from(w), f64::from(h));
        let b = if h > w {
            // On its side: the frame h × w, fit_inside(320, 180), u down the output.
            let k = (fh / 320.0).min(fw / 180.0);
            let top = (fh - 320.0 * k) / 2.0;
            [0.0, top + 68.0 * k, fw, top + 253.0 * k]
        } else {
            let k = (fw / 320.0).min(fh / 180.0);
            let left = (fw - 320.0 * k) / 2.0;
            [left + 68.0 * k, 0.0, left + 253.0 * k, fh]
        };
        let before = render_effect(&gpu, &mut effect, 48.999, w, h);
        let at = render_effect(&gpu, &mut effect, 49.0, w, h);
        assert_white_rect(&before, w, h, a, &format!("{w}x{h} 48.999"));
        assert_white_rect(&at, w, h, a, &format!("{w}x{h} 49"));
        let (mut changed, mut worst) = (0, 0u8);
        for (p, q) in before.chunks(4).zip(at.chunks(4)) {
            let d = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap();
            changed += usize::from(d > 0);
            worst = worst.max(d);
        }
        println!("{w}x{h}: at 49, {changed} pixels change, worst {worst}/255");
        assert!(
            changed <= 2 * (w + h) as usize,
            "{w}x{h}: {changed} pixels change"
        );
        assert!(worst <= 2, "{w}x{h}: worst {worst}");
        let mid: [f64; 4] = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * 0.5);
        let half = render_effect(&gpu, &mut effect, 58.0, w, h);
        assert_white_rect(&half, w, h, mid, &format!("{w}x{h} 58"));
        let end = render_effect(&gpu, &mut effect, 67.0, w, h);
        assert_white_rect(&end, w, h, b, &format!("{w}x{h} 67"));
    }
}

/// The opening's goldens: the inherited picture (0), half white (16), the white rectangle (32)
/// and smooth's rectangle half-way to the column (58), in both styles and both shapes.
#[test]
fn opening_frames_match_their_goldens() {
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut effect = U2e::new(style);
        for tick in [0, 16, 32, 58] {
            for (w, h) in SHAPES {
                let rgba = render_effect(&gpu, &mut effect, f64::from(tick), w, h);
                golden::check(&format!("u2e-{tick}-{style}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

/// The whitening keeps no history: tick 16 is the same after the city, the hold and tick 0.
#[test]
fn the_opening_is_a_pure_function_of_time() {
    let Some(gpu) = require_adapter() else { return };
    assert_pure_function_of_time(&gpu, U2e::new, 16.0, &[3000.0, 40.0, 0.0, 24.0]);
}
