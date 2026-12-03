//! GLENZ's opening over BEGLOGO's title picture (spec §1, §3, §4.2; ruling G4): the picture
//! BEGLOGO leaves is held through the music wait, then `zoomer2`'s bands close over it while
//! its palette greys.
//!
//! The classic reference is adapted from the port: `SecondRealityRust/bins/secondreality/src/`
//! `parts/glenz/intro.rs` (`Zoomer::new`, `Zoomer::tick`) run over the screen and DAC that
//! `parts/beglogo.rs` hands on (`white_dac`, then `setpalarea(picture_palette, 0, 254)` from
//! `parts/logo.rs`), as the port's whole-demo run has them when GLENZ starts.

mod common;

use common::one_device_at_a_time;
use glenz::Glenz;
use glenz::timeline::WIPE_FIRST;
use logos::Logo;
use logos::picture::{self, HEIGHT, WIDTH};
use srr_core::Style;
use srr_gpu::golden::{SHAPES, display6, display8, is_black, pixel, render_effect, sha256_hex};
use srr_gpu::{require_adapter, srgb};

/// BEGLOGO's last tick, as the whole-demo run shows it last (its segment is 172 ticks long, so
/// its last frame is local tick 171 and a fraction).
const BEGLOGO_LAST: [f64; 2] = [171.0, 171.999];

/// GLENZ's tick 0 and the music wait's last instant are BEGLOGO's last frame, byte for byte:
/// the same pass draws the same state, so the change of part does not show.
#[test]
fn glenz_begins_on_beglogos_last_frame() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    for style in Style::ALL {
        let mut beglogo = Logo::beglogo(style);
        let mut glenz = Glenz::new(style);
        for (w, h) in SHAPES.into_iter().chain([(400, 300), (192, 108)]) {
            let last = render_effect(&gpu, &mut beglogo, BEGLOGO_LAST[0], w, h);
            assert!(!last.chunks(4).all(is_black), "{style} {w}x{h}: black");
            for t in BEGLOGO_LAST {
                let b = render_effect(&gpu, &mut beglogo, t, w, h);
                assert!(b == last, "{style} {w}x{h}: BEGLOGO {t} differs");
            }
            for t in [0.0, 300.0, (WIPE_FIRST as f64) - 0.001] {
                let g = render_effect(&gpu, &mut glenz, t, w, h);
                let off = g
                    .chunks(4)
                    .zip(last.chunks(4))
                    .filter(|(a, b)| a != b)
                    .count();
                assert_eq!(
                    off, 0,
                    "{style} {w}x{h}: GLENZ {t} differs from BEGLOGO's last frame"
                );
            }
        }
    }
}

/// The port's `Zoomer` (`intro.rs`) over the 320×400 screen and the 256-entry DAC.
struct Zoomer {
    pal1: [[u8; 3]; 256],
    frame: i32,
    zy: i32,
    zya: i32,
    zy2: i32,
}

impl Zoomer {
    fn new(dac: &[[u8; 3]; 256]) -> Zoomer {
        Zoomer {
            pal1: *dac,
            frame: 0,
            zy: 0,
            zya: 0,
            zy2: 0,
        }
    }

    /// One body (`ZOOMER.C:38-69`): the bands drawn with index 255, `pal2` into entries
    /// 0..127.
    fn tick(&mut self, vram: &mut [u8], dac: &mut [[u8; 3]; 256]) {
        assert!(self.zy != 260, "the 48th body breaks");
        let zly = self.zy;
        self.zya += 1;
        self.zy = (self.zy + self.zya / 4).min(260);
        for row in zly..=self.zy {
            let at = row as usize * WIDTH;
            vram[at..at + WIDTH].fill(255);
        }
        let zly2 = self.zy2;
        self.zy2 = 125 * self.zy / 260;
        for row in (399 - self.zy2) as usize..=(399 - zly2) as usize {
            vram[row * WIDTH..(row + 1) * WIDTH].fill(255);
        }
        let c = self.frame.min(32);
        let b = 32 - c;
        for (out, src) in dac.iter_mut().zip(self.pal1.iter()).take(128) {
            for (o, &s) in out.iter_mut().zip(src.iter()) {
                *o = ((i32::from(s) * b + 30 * c) >> 5) as u8;
            }
        }
        self.frame += 1;
    }
}

/// The DAC BEGLOGO hands on: `white_dac` (0–254 white, 255 black), then the picture's palette
/// through `setpalarea(.., 0, 254)`, which writes 508 bytes: entries 0–168 and entry 169's red.
fn beglogo_dac(palette: &[[u8; 3]; 256]) -> [[u8; 3]; 256] {
    let mut dac = [[63u8; 3]; 256];
    dac[255] = [0, 0, 0];
    for at in 0..2 * 254 {
        dac[at / 3][at % 3] = palette[at / 3][at % 3];
    }
    dac
}

/// The port's screen and DAC after `bodies` wipe bodies (0: the music wait).
fn port_screen(bodies: u32) -> (Vec<u8>, [[u8; 3]; 256]) {
    let title = picture::beglogo().unwrap();
    let mut vram = title.pixels.clone();
    let mut dac = beglogo_dac(&title.palette);
    let mut zoomer = Zoomer::new(&dac);
    for _ in 0..bodies {
        zoomer.tick(&mut vram, &mut dac);
    }
    (vram, dac)
}

/// The port's `.rgb` frame dump of a 320×400 screen: `widen6(dac[index])` per pixel.
fn rgb(vram: &[u8], dac: &[[u8; 3]; 256]) -> Vec<u8> {
    vram.iter()
        .flat_map(|&i| dac[usize::from(i)].map(srgb::widen6))
        .collect()
}

/// The port's whole-demo frames, `secondreality --block 2 --headless --no-audio
/// --dump-frames …` (BEGLOGO, then GLENZ from frame 576; the music gate opens earlier there, so
/// wipe body n is frame 1116 + n): the SHA-256 of their `.rgb` dumps, by wipe body (0: the held
/// picture, frames 576–1116, the same as BEGLOGO's last, 575).
const PORT_FRAMES: [(u32, u32, &str); 5] = [
    (
        0,
        576,
        "cbdc67eba977d5a58f09e5e14cfd04f04acdee716304ec3f15b830142cae1abc",
    ),
    (
        1,
        1117,
        "da1f9be6c5d02992005f1b083e1f5ac30a950f6fd7b608a848c6e3e0a0bf8967",
    ),
    (
        2,
        1118,
        "354261b436c9aded3e57e24f58301680ca95c1d784ad54d4168e379fbc19178a",
    ),
    (
        23,
        1139,
        "93621cb5bd345cd697bb664da6e4297ffa5ab106a16afbc59ed159e35d4d92f7",
    ),
    (
        47,
        1163,
        "6fff5f34ae5ce313fd3378f593b31932e607b01614b523423bfa0c9c9799da4d",
    ),
];

/// The reference is the port's: the adapted `Zoomer` over BEGLOGO's hand-off hashes to the
/// port's whole-demo frame dumps.
#[test]
fn the_reference_screens_are_the_ports_frames() {
    for (bodies, frame, want) in PORT_FRAMES {
        let (vram, dac) = port_screen(bodies);
        assert_eq!(
            sha256_hex(&rgb(&vram, &dac)),
            want,
            "body {bodies}, port frame {frame}"
        );
    }
}

/// Classic at 4:3 (1600×1200: a 320×400 cell is 5×3 output pixels) is the port's screen
/// through the port's DAC, every cell within 1/255: the held picture, and wipe bodies 1, 2,
/// 23 (the middle) and 47 (the last), their bands' rows and their faded palette.
#[test]
fn classic_wipe_is_the_ports() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let (w, h) = (1600u32, 1200u32);
    let mut effect = Glenz::new(Style::Classic);
    for (bodies, _, _) in PORT_FRAMES {
        let tick = if bodies == 0 {
            300
        } else {
            WIPE_FIRST - 1 + i64::from(bodies)
        };
        let (vram, dac) = port_screen(bodies);
        let rgba = render_effect(&gpu, &mut effect, tick as f64, w, h);
        let mut worst = 0u8;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let got = pixel(&rgba, w, 5 * x + 2, 3 * y + 1);
                let want = display8(dac[usize::from(vram[y * WIDTH + x])]);
                let d = (0..3).map(|c| got[c].abs_diff(want[c])).max().unwrap();
                assert!(
                    d <= 1,
                    "tick {tick} (body {bodies}) cell ({x}, {y}): {got:?}, want {want:?}"
                );
                worst = worst.max(d);
            }
        }
        println!("body {bodies} (tick {tick}): 128000 cells, worst {worst}/255");
    }
}

/// The picture uses palette entries 1–79 only, so `zoomer2`'s rule (entries 0–127 fade,
/// 128–255 keep their colour) fades every pixel of it: at body 47 (step 32) everything
/// between the bands is grey 30, in both styles and shapes, and the bands are black.
#[test]
fn the_title_greys_to_flat_grey_30() {
    let _serial = one_device_at_a_time();
    let Some(gpu) = require_adapter() else { return };
    let grey = display6(30.0);
    for (style, tick) in [(Style::Classic, 755.0), (Style::Smooth, 755.5)] {
        let mut effect = Glenz::new(style);
        for (w, h) in SHAPES {
            let rgba = render_effect(&gpu, &mut effect, tick, w, h);
            let (mut greys, mut other) = (0, 0);
            for p in rgba.chunks(4) {
                if is_black(p) {
                    continue;
                }
                if p[..3].iter().all(|&c| (f32::from(c) - grey).abs() <= 1.0) {
                    greys += 1;
                } else {
                    other += 1;
                }
            }
            assert!(
                greys >= w as usize * 4,
                "{style} {w}x{h}: {greys} grey pixels"
            );
            // Smooth's band edges mix black and grey over one pixel row each.
            let edge = if style == Style::Smooth { 2 * w } else { 0 };
            assert!(
                other <= edge as usize,
                "{style} {w}x{h}: {other} other pixels"
            );
        }
    }
}
