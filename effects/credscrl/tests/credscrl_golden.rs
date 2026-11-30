//! Golden frames and golden-free checks of CRED's and ENDSCRL's passes (spec §5), rendered
//! through `CredPass` and `EndscrlPass` into a 4-sample target as the player and export
//! create it (the passes draw single-sample into the resolved `view`).

use credscrl::cred::{self, Credits};
use credscrl::endscrl::{self, GREYS, Scroller};
use credscrl::pass::{ArtBytes, CredPass, EndscrlPass, bundled_art, endscrl_height_rows};
use srr_core::{Framing, Style};
use srr_gpu::{Gpu, SAMPLES, golden, render_to_rgba_samples, require_adapter, srgb};

const SHAPES: [(u32, u32); 2] = [(320, 180), (180, 320)];
const STYLES: [(Style, &str); 2] = [(Style::Smooth, "smooth"), (Style::Classic, "classic")];
const CRED_TICKS: [i64; 4] = [50, 200, 330, 3417];
const ENDSCRL_TICKS: [i64; 4] = [183, 1000, 5000, 21900];

struct Rig {
    gpu: Gpu,
    credits: Credits,
    scroller: Scroller,
    cred: CredPass,
    endscrl: EndscrlPass,
}

impl Rig {
    /// With the bundled art, as the player draws CRED.
    fn new() -> Option<Rig> {
        Rig::with_art(bundled_art())
    }

    /// With the screens' own pictures and no art (the index path).
    fn without_art() -> Option<Rig> {
        Rig::with_art(vec![None; 21])
    }

    fn with_art(art: Vec<ArtBytes>) -> Option<Rig> {
        let gpu = require_adapter()?;
        let credits = Credits::new().expect("credits");
        let scroller = Scroller::new().expect("scroller");
        let cred = CredPass::with_art(&gpu, &credits, art);
        let endscrl = EndscrlPass::new(&gpu, &scroller);
        Some(Rig {
            gpu,
            credits,
            scroller,
            cred,
            endscrl,
        })
    }

    fn cred(&mut self, t: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
        let frame = Framing {
            width: w,
            height: h,
        };
        let state = match style {
            Style::Classic => cred::classic_state(t.floor() as i64),
            Style::Smooth => cred::smooth_state(t),
        };
        let (gpu, pass) = (&self.gpu, &mut self.cred);
        render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(gpu, enc, target, &state, &frame, style)
        })
    }

    fn endscrl(&mut self, t: f64, style: Style, w: u32, h: u32) -> Vec<u8> {
        let frame = Framing {
            width: w,
            height: h,
        };
        let steps = match style {
            Style::Classic => endscrl::steps(t.floor() as i64) as f64,
            Style::Smooth => endscrl::smooth_steps(t),
        };
        let (gpu, pass) = (&self.gpu, &mut self.endscrl);
        render_to_rgba_samples(gpu, w, h, SAMPLES, |enc, target| {
            pass.draw(gpu, enc, target, steps, &frame, style)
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
fn the_goldens() {
    let Some(mut rig) = Rig::new() else { return };
    for (style, style_name) in STYLES {
        for (w, h) in SHAPES {
            for tick in CRED_TICKS {
                let rgba = rig.cred(tick as f64, style, w, h);
                golden::check(&format!("cred-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
            for tick in ENDSCRL_TICKS {
                let rgba = rig.endscrl(tick as f64, style, w, h);
                golden::check(&format!("endscrl-{tick}-{style_name}-{w}x{h}"), w, h, &rgba);
            }
        }
    }
}

/// At 4:3, classic's every original cell centre is the CPU frame's DAC colour: CRED at
/// 1600 × 1200 (5 × 6 output pixels a cell), ENDSCRL at 1920 × 1440 (3 × 3.6).
#[test]
fn classic_cells_are_the_cpu_frame() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (1600, 1200);
    for tick in [50i64, 330, 3417] {
        let rgba = rig.cred(tick as f64, Style::Classic, w, h);
        let frame = cred::classic_frame(&rig.credits, tick);
        let dac = cred::classic_dac(&rig.credits, tick);
        for r in 0..cred::FRAME_HEIGHT {
            for x in 0..cred::FRAME_WIDTH {
                let want = dac[usize::from(frame[r * cred::FRAME_WIDTH + x])];
                let got = pixel(&rgba, w, 5 * x + 2, 6 * r + 3);
                assert_colour(got, want, &format!("cred {tick} cell ({x}, {r})"));
            }
        }
    }
    let (w, h) = (1920, 1440);
    for tick in [1000i64, 5000] {
        let rgba = rig.endscrl(tick as f64, Style::Classic, w, h);
        let frame = endscrl::classic_frame(&rig.scroller, tick);
        for j in 0..endscrl::FRAME_HEIGHT {
            let py = (3.6 * j as f64 + 1.3).floor() as usize;
            for x in 0..endscrl::FRAME_WIDTH {
                let v = frame[j * endscrl::FRAME_WIDTH + x];
                let want = [GREYS[usize::from(v.min(3))]; 3];
                let got = pixel(&rgba, w, 3 * x + 1, py);
                assert_colour(got, want, &format!("endscrl {tick} cell ({x}, {j})"));
            }
        }
    }
}

#[test]
fn the_black_ticks_are_black() {
    let Some(mut rig) = Rig::new() else { return };
    for (style, style_name) in STYLES {
        for (w, h) in SHAPES {
            for tick in [0i64, 1, 2, 3, 7260, 7261, 7262, 7263, 7622] {
                let rgba = rig.cred(tick as f64, style, w, h);
                assert!(
                    rgba.chunks(4).all(|p| p[..3] == [0; 3]),
                    "cred {tick} {style_name} {w}x{h} is not black"
                );
            }
            for tick in [0i64, 1, 2, 22_351, 22_967, 23_051] {
                let rgba = rig.endscrl(tick as f64, style, w, h);
                assert!(
                    rgba.chunks(4).all(|p| p[..3] == [0; 3]),
                    "endscrl {tick} {style_name} {w}x{h} is not black"
                );
            }
        }
    }
}

/// Classic ENDSCRL in portrait (H = 888.9 rows, rate 1.0438): the last ink row still shows at
/// tick 22,350 and is gone from 22,351, as at 4:3 (spec §4.3, ruling ES3).
#[test]
fn classic_portrait_ends_at_the_originals_tick() {
    let Some(mut rig) = Rig::new() else { return };
    for (w, h) in [(2160u32, 3840u32), (1080, 1920)] {
        for tick in 22_350i64..=22_353 {
            let rgba = rig.endscrl(tick as f64, Style::Classic, w, h);
            let ink = ink_rows(&rgba, w, h, 0);
            if tick == 22_350 {
                assert!(!ink.is_empty(), "{w}x{h} {tick}: no ink");
            } else {
                assert!(ink.is_empty(), "{w}x{h} {tick}: ink rows {ink:?}");
            }
        }
    }
}

/// The rows of `rgba` with a pixel brighter than `floor` in any channel.
fn ink_rows(rgba: &[u8], w: u32, h: u32, floor: u8) -> Vec<usize> {
    (0..h as usize)
        .filter(|&y| (0..w as usize).any(|x| pixel(rgba, w, x, y).iter().any(|&c| c > floor)))
        .collect()
}

/// Brighter than smooth CRED's backdrop at screen 0's hold: the backdrop is the screen's gain
/// (up to `backdrop::MAX_GAIN`, 0.5, which this dark night scene gets) times its desaturated
/// blurred picture, which stays below this; above it is the picture and the caption.
const BACKDROP_CEILING: u8 = 52;

#[test]
fn portrait_recomposes() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (180u32, 320u32);
    // ENDSCRL 9:16 at 5000 shows ink above where a 400-row window's top would be.
    let rows = endscrl_height_rows(&Framing {
        width: w,
        height: h,
    });
    let window_top = (rows - 400.0) / rows * f64::from(h);
    for (style, style_name) in STYLES {
        let rgba = rig.endscrl(5000.0, style, w, h);
        let ink = ink_rows(&rgba, w, h, 0);
        assert!(
            ink.iter().any(|&y| (y as f64) < window_top - 1.0),
            "endscrl {style_name}: no ink above row {window_top}"
        );
    }
    // CRED 9:16 at 200 (the hold): the picture and caption lie in the middle 70%, with ink
    // in the top half (the picture).
    for (style, style_name) in STYLES {
        let floor = if style == Style::Smooth {
            BACKDROP_CEILING
        } else {
            0
        };
        let rgba = rig.cred(200.0, style, w, h);
        let ink = ink_rows(&rgba, w, h, floor);
        let (lo, hi) = (0.15 * f64::from(h), 0.85 * f64::from(h));
        assert!(!ink.is_empty(), "cred {style_name}: no ink");
        assert!(
            ink.iter().all(|&y| (y as f64) >= lo && (y as f64) < hi),
            "cred {style_name}: ink rows {}–{} outside {lo}–{hi}",
            ink[0],
            ink[ink.len() - 1]
        );
        assert!(
            ink.iter().any(|&y| (y as f64) < 0.5 * f64::from(h)),
            "cred {style_name}: no ink in the top half"
        );
    }
}

/// The longest run of full-width rows, and of full-height columns, whose every channel is
/// below 4/255, as shares of the height and width.
fn bands(rgba: &[u8], w: u32, h: u32) -> (f64, f64) {
    let dark = |x: usize, y: usize| pixel(rgba, w, x, y).iter().all(|&c| c < 4);
    let longest = |n: usize, f: &dyn Fn(usize) -> bool| {
        let (mut best, mut run) = (0, 0);
        for i in 0..n {
            run = if f(i) { run + 1 } else { 0 };
            best = best.max(run);
        }
        best
    };
    let (wu, hu) = (w as usize, h as usize);
    let rows = longest(hu, &|y| (0..wu).all(|x| dark(x, y)));
    let cols = longest(wu, &|x| (0..hu).all(|y| dark(x, y)));
    (rows as f64 / hu as f64, cols as f64 / wu as f64)
}

/// Ruling CR-M1 (the no-bars rule): every screen's smooth hold, 16:9 and 9:16, has no dark
/// full-width or full-height band over 2%.
#[test]
fn smooth_cred_has_no_bars() {
    let Some(mut rig) = Rig::new() else { return };
    for (w, h) in [(640u32, 360u32), (360, 640)] {
        for screen in 0..21i64 {
            for tau in [cred::HOLD_FIRST, 200, cred::CLOSE_FIRST - 1] {
                let tick = screen * cred::SCREEN_TICKS + tau;
                let rgba = rig.cred(tick as f64, Style::Smooth, w, h);
                let (rows, cols) = bands(&rgba, w, h);
                assert!(
                    rows <= 0.02 && cols <= 0.02,
                    "screen {screen} τ {tau} {w}x{h}: bands {:.1}% rows, {:.1}% columns",
                    rows * 100.0,
                    cols * 100.0
                );
            }
        }
    }
}

/// Sharp pixels (sharp-pixels spec §4.5): screen 5's hold at 1500×1125 (not an integer
/// number of output pixels a picture pixel). Every output pixel whose footprint lies inside
/// one picture pixel shows that pixel's palette colour, where the pixel and its four
/// neighbours are artwork (so the backdrop cannot show through a cut-out edge). This is the
/// path of a screen without art (review round 4 bundles art for all 21).
#[test]
fn the_smooth_picture_is_its_pixels() {
    let Some(mut rig) = Rig::without_art() else {
        return;
    };
    let (w, h) = (1500u32, 1125u32);
    let tick = 5 * cred::SCREEN_TICKS + 200;
    let state = cred::smooth_state(tick as f64);
    assert!(state.dx == 0.0 && !state.parked, "a hold tick");
    let rgba = rig.cred(tick as f64, Style::Smooth, w, h);
    let screen = &rig.credits.screens[state.screen];
    let background = credscrl::backdrop::background(screen);
    let (pw, ph) = (cred::PICTURE_WIDTH as i64, cred::PICTURE_HEIGHT as i64);
    let artwork = |x: i64, y: i64| {
        (0..pw).contains(&x) && (0..ph).contains(&y) && !background[(y * pw + x) as usize]
    };
    let k = credscrl::pass::cred_transform(&Framing {
        width: w,
        height: h,
    })
    .map(f64::from);
    // The picture's left edge at the hold is unit 80; a row is 1.2 units.
    let (fx, fy) = (k[0], k[1] / cred::ROW_UNITS);
    let interior = |s: f64, f: f64| {
        let fr = s - s.floor();
        fr >= f / 2.0 + 0.02 && fr <= 1.0 - f / 2.0 - 0.02
    };
    let (mut area, mut checked) = (0usize, 0usize);
    for py in 0..h as usize {
        for px in 0..w as usize {
            let sx = (px as f64 + 0.5) * k[0] + k[2] - 80.0;
            let sy = ((py as f64 + 0.5) * k[1] + k[3]) / cred::ROW_UNITS;
            let (x, y) = (sx.floor() as i64, sy.floor() as i64);
            let whole = artwork(x, y)
                && artwork(x - 1, y)
                && artwork(x + 1, y)
                && artwork(x, y - 1)
                && artwork(x, y + 1);
            if !whole {
                continue;
            }
            area += 1;
            if !interior(sx, fx) || !interior(sy, fy) {
                continue;
            }
            checked += 1;
            let index =
                screen.picture[(y * pw + x) as usize].wrapping_add(cred::PICTURE_COLOUR_OFFSET);
            let want = screen.palette[usize::from(index)];
            let got = pixel(&rgba, w, px, py);
            for c in 0..3 {
                let b = byte(want[c]);
                assert!(
                    (f32::from(got[c]) - b).abs() <= 2.0,
                    "({px}, {py}) picture ({sx:.3}, {sy:.3}): {got:?}, want {b} in {c}"
                );
            }
        }
    }
    let art = background.iter().filter(|&&b| !b).count();
    assert!(
        area > 40_000,
        "the artwork ({art} picture pixels) covers {area} output pixels"
    );
    assert!(checked * 10 >= area, "{checked} interior of {area}");
}

/// Not a check: prints the longest dark bands of held frames (CRED, every screen's hold;
/// ENDSCRL, every 500th tick of the scroll), both styles, 16:9, 9:16 and the original's 4:3.
/// Run with
/// `cargo test -p credscrl --release --test credscrl_golden -- --ignored --nocapture bands`.
#[test]
#[ignore]
fn measure_bands() {
    let Some(mut rig) = Rig::new() else { return };
    for (style, style_name) in STYLES {
        for (w, h) in [(640u32, 360u32), (360, 640), (640, 480)] {
            let (mut worst, mut sum) = ((0.0f64, 0.0f64), (0.0, 0.0));
            for screen in 0..21i64 {
                let tick = screen * cred::SCREEN_TICKS + 200;
                let (r, c) = bands(&rig.cred(tick as f64, style, w, h), w, h);
                worst = (worst.0.max(r), worst.1.max(c));
                sum = (sum.0 + r, sum.1 + c);
            }
            println!(
                "cred {style_name} {w}x{h}: rows max {:.1}% mean {:.1}%, columns max {:.1}% \
                 mean {:.1}%",
                worst.0 * 100.0,
                sum.0 / 21.0 * 100.0,
                worst.1 * 100.0,
                sum.1 / 21.0 * 100.0
            );
            let (mut worst, mut sum, mut n) = ((0.0f64, 0.0f64), (0.0, 0.0), 0.0);
            for tick in (1000..=22_000).step_by(500) {
                let (r, c) = bands(&rig.endscrl(f64::from(tick), style, w, h), w, h);
                worst = (worst.0.max(r), worst.1.max(c));
                sum = (sum.0 + r, sum.1 + c);
                n += 1.0;
            }
            println!(
                "endscrl {style_name} {w}x{h}: rows max {:.1}% mean {:.1}%, columns max \
                 {:.1}% mean {:.1}%",
                worst.0 * 100.0,
                sum.0 / n * 100.0,
                worst.1 * 100.0,
                sum.1 / n * 100.0
            );
        }
    }
}

/// Not a check: renders both parts at 3840×2160 and 2160×3840 into `$SRR_CREDSCRL_4K_DIR` for
/// inspection by eye. Run with
/// `SRR_CREDSCRL_4K_DIR=<dir> cargo test -p credscrl --release --test credscrl_golden -- --ignored dump_4k`.
#[test]
#[ignore]
fn dump_4k() {
    let Ok(dir) = std::env::var("SRR_CREDSCRL_4K_DIR") else {
        eprintln!("SRR_CREDSCRL_4K_DIR unset");
        return;
    };
    let Some(mut rig) = Rig::new() else { return };
    let dir = std::path::PathBuf::from(dir);
    let cred_ticks = [20.0, 50.0, 200.0, 330.0, 345.5, 3417.0, 7400.0];
    let endscrl_ticks = [183.0, 1000.0, 5000.0, 21900.0, 22340.5];
    for (style, style_name) in STYLES {
        for (w, h) in [(3840, 2160), (2160, 3840)] {
            for t in cred_ticks {
                if style == Style::Classic && t != 200.0 {
                    continue;
                }
                let rgba = rig.cred(t, style, w, h);
                let name = format!("cred-{t}-{style_name}-{w}x{h}");
                golden::check_in(&dir, &name, w, h, &rgba, true);
            }
            for t in endscrl_ticks {
                if style == Style::Classic && t != 5000.0 {
                    continue;
                }
                let rgba = rig.endscrl(t, style, w, h);
                let name = format!("endscrl-{t}-{style_name}-{w}x{h}");
                golden::check_in(&dir, &name, w, h, &rgba, true);
            }
        }
    }
}

/// Each of the 21 screens has its own enhanced picture (so two screens' holds differ), and
/// a classic draw between two smooth draws of one tick leaves the smooth frame untouched.
#[test]
fn every_screen_has_its_own_enhanced_picture() {
    let Some(mut rig) = Rig::new() else { return };
    assert!(
        rig.cred.resident_screens().is_empty(),
        "nothing loaded before a draw"
    );
    let (w, h) = (320, 180);
    let a = rig.cred((5 * cred::SCREEN_TICKS + 200) as f64, Style::Smooth, w, h);
    let b = rig.cred((6 * cred::SCREEN_TICKS + 200) as f64, Style::Smooth, w, h);
    let differing = a.chunks(4).zip(b.chunks(4)).filter(|(p, q)| p != q).count();
    assert!(
        differing * 100 > (w * h) as usize,
        "screens 5 and 6 differ in {differing} pixels"
    );
    let tick = (5 * cred::SCREEN_TICKS + 200) as f64;
    rig.cred(tick, Style::Classic, w, h);
    let again = rig.cred(tick, Style::Smooth, w, h);
    assert!(a == again, "a classic draw changed the next smooth frame");
}

/// Smooth holds at most the screen on show and the next (review round 4, `cred-stills`): a
/// draw of screen s keeps s (and s + 1 once its prefetch lands), drops the rest, and a
/// screen's art at k = 8 takes 1280 × 800 texels and their mips.
#[test]
fn smooth_keeps_two_screens_resident() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (160, 90);
    for s in [0usize, 1, 2, 9, 4, 20] {
        let tick = s as i64 * cred::SCREEN_TICKS + 200;
        rig.cred(tick as f64, Style::Smooth, w, h);
        let resident = rig.cred.resident_screens();
        assert!(resident.contains(&s), "screen {s}: {resident:?}");
        assert!(
            resident.iter().all(|&r| r == s || r == s + 1),
            "screen {s}: {resident:?}"
        );
    }
    // 1280 × 800 has 11 mip levels, down to 1 × 1.
    let art_bytes: u64 = (0..11u32)
        .map(|l| u64::from((1280u32 >> l).max(1)) * u64::from((800u32 >> l).max(1)) * 8)
        .sum();
    if credscrl::pass::bundled_art()[20].is_some() {
        assert_eq!(
            rig.cred.resident_bytes(),
            art_bytes,
            "screen 20 alone, k = 8"
        );
    }
    assert!(rig.cred.uploads() >= 6);
}

/// Classic reads only the index pictures: a pass whose art is not even a PNG draws every
/// screen in classic byte for byte as the bundled one, and loads nothing.
#[test]
fn classic_never_reads_art() {
    let Some(mut bundled) = Rig::new() else {
        return;
    };
    let junk: Vec<ArtBytes> = (0..21)
        .map(|_| Some(std::borrow::Cow::Borrowed(&b"not a png"[..])))
        .collect();
    let mut junk = Rig::with_art(junk).expect("an adapter");
    for (w, h) in SHAPES {
        for s in 0..21i64 {
            for tau in [1, 60, 200, 330] {
                let tick = (s * cred::SCREEN_TICKS + tau) as f64;
                let a = bundled.cred(tick, Style::Classic, w, h);
                let b = junk.cred(tick, Style::Classic, w, h);
                assert!(a == b, "screen {s} τ {tau} {w}x{h}");
            }
        }
    }
    assert!(junk.cred.resident_screens().is_empty());
    assert_eq!(junk.cred.uploads(), 0);
}

/// Lazy loading changes nothing on screen: frames drawn in sequence across screen changes
/// (with the prefetch) are byte for byte those of a fresh pass for each frame.
#[test]
fn lazy_loading_is_deterministic() {
    let Some(mut rig) = Rig::new() else { return };
    let (w, h) = (180, 320);
    let ticks: Vec<f64> = [
        150.0, 362.0, 363.0, 364.5, 420.25, 725.9, 727.0, 3417.0, 7400.0, 200.0,
    ]
    .to_vec();
    let sequence: Vec<Vec<u8>> = ticks
        .iter()
        .map(|&t| rig.cred(t, Style::Smooth, w, h))
        .collect();
    for (t, got) in ticks.iter().zip(&sequence) {
        let mut fresh = Rig::new().expect("an adapter");
        let want = fresh.cred(*t, Style::Smooth, w, h);
        assert!(*got == want, "tick {t}");
    }
}

/// Smooth draws the bundled art (review round 4): at the hold at 4:3, the mean of a block of
/// output pixels well inside the picture is the art's mean over the same block, in linear
/// light, for screens 0, 9 and 15.
#[test]
fn smooth_draws_the_art() {
    let art = bundled_art();
    if art.iter().any(Option::is_none) {
        eprintln!("skipped: no bundled cred art");
        return;
    }
    let Some(mut rig) = Rig::new() else { return };
    // 4:3 at 1280 × 960: 4 output pixels a unit, so the picture (units 80-240 by 0-120) is
    // output x 320-960, y 0-480, and an art texel (1280 × 800) is 0.5 × 0.6 output pixels.
    let (w, h) = (1280u32, 960u32);
    for s in [0usize, 9, 15] {
        let png = art[s].as_ref().unwrap();
        let image = srr_picture::validate_art(png, (160, 100), true, &[8]).unwrap();
        let tick = s as i64 * cred::SCREEN_TICKS + 200;
        let rgba = rig.cred(tick as f64, Style::Smooth, w, h);
        let mut checked = 0;
        // Blocks of 8 × 10 picture pixels (32 × 48 output pixels), on whole output pixels.
        for (bx, by) in [(40usize, 30usize), (80, 50), (112, 20), (24, 70), (120, 80)] {
            let mut art_mean = [0.0f64; 4];
            for y in by * 8..(by + 10) * 8 {
                for x in bx * 8..(bx + 8) * 8 {
                    let t = image.texels[y * 1280 + x];
                    (0..4).for_each(|c| art_mean[c] += f64::from(t[c]) / 5120.0);
                }
            }
            if art_mean[3] < 0.999 {
                continue; // not wholly artwork: the backdrop shows through
            }
            let mut out_mean = [0.0f64; 3];
            let (x0, y0) = (320 + bx * 4, by * 48 / 10);
            let (bw, bh) = (32usize, 48usize);
            for y in y0..y0 + bh {
                for x in x0..x0 + bw {
                    let p = pixel(&rgba, w, x, y);
                    (0..3).for_each(|c| {
                        out_mean[c] +=
                            f64::from(srgb::decode(f32::from(p[c]) / 255.0)) / (bw * bh) as f64
                    });
                }
            }
            for c in 0..3 {
                let (a, o) = (art_mean[c], out_mean[c]);
                assert!(
                    (srgb::encode(a as f32) - srgb::encode(o as f32)).abs() <= 3.0 / 255.0,
                    "screen {s} block ({bx}, {by}) channel {c}: art {a:.4}, drawn {o:.4}"
                );
            }
            checked += 1;
        }
        assert!(checked >= 2, "screen {s}: only {checked} opaque blocks");
    }
}
