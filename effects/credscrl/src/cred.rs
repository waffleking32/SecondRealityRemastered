//! CRED's data, timeline and classic CPU frame (spec §3.1, §4.2).
//!
//! Adapted from the port (`SecondRealityRust`, `bins/secondreality/src/parts/cred.rs`:
//! `repair_palette`, `open_ramp`, `close_ramp`, `Display`, `split_scanline`, `iris_display`,
//! `show_screen`, `draw_centred`, `draw_line`, `draw_picture`, `init`'s picture checks, and the
//! test `the_three_registers_move_once_a_tick_through_both_wipes`), which follow
//! `CREDITS/MAIN.C:161-317`.
//!
//! A screen k covers ticks 363k to 363k + 362; τ is the tick within it:
//!
//! ```text
//! 0        parked (tw_setsplit(400), tw_clrscr, tw_setstart(160*200)): black
//! 1        the palette, the caption and the picture land; still parked: black
//! 2-103    the open loop, step τ - 2, y = 25,600, then y*12/13
//! 104-303  the hold: the state of y = 1
//! 304-362  the close loop, step τ - 304, y = 15·i(i - 1)/2
//! ```
//!
//! The port's display, resolved into what a 320 × 200 frame shows (spec §3.1): above the split
//! row s, screen column x of row r shows picture column `x + yy - 400` of picture row r (index
//! + 16); below it, row r shows caption-memory logical line `2(r - s)`.

use std::sync::OnceLock;

use anyhow::{Context, ensure};

use crate::image::{self, CRED_FONT_WIDTH, SCREEN_COUNT};
use crate::strip::{self, ADVANCE_GAP, CRED_SCAN, Metrics};

/// The picture's size (`screenin`'s `char (*pic)[160]`, `MAIN.C:174`'s 160 × 100 loop).
pub const PICTURE_WIDTH: usize = 160;
pub const PICTURE_HEIGHT: usize = 100;

/// The picture is drawn at `pic[y][x] + 16` (`MAIN.C:174`).
pub const PICTURE_COLOUR_OFFSET: u8 = 16;

/// The pen's logical line: 320 pixels (`tw_putpixel`'s `y*80 + x/4`, four planes).
pub const LINE_LEN: usize = 320;

/// The logical lines `tw_clrscr` clears each screen (16,384 byte addresses × 4 planes = 65,536
/// pixels, 204.8 lines), which hold the caption: 320 × 205.
pub const CAPTION_LINES: usize = 205;

/// `prtc(160, y, text)` from `y = 16`, `y += FONAY + 10` (`MAIN.C:172`), `FONAY` 32 rows a
/// glyph.
pub const TEXT_CENTRE: usize = 160;
pub const TEXT_FIRST_LINE: usize = 16;
pub const FONT_ROWS: usize = 32;
pub const TEXT_LINE_STEP: usize = FONT_ROWS + 10;

/// The displayed frame: 320 × 200 at 4:3.
pub const FRAME_WIDTH: usize = 320;
pub const FRAME_HEIGHT: usize = 200;

/// `init`'s palette repair (`MAIN.C:273-317`): the `memmove`'s extent and shift, and the
/// grey ramp's.
const REPAIR_COUNT: usize = 240;
const REPAIR_SHIFT: usize = 16;
const RAMP_ENTRIES: usize = 10;
const RAMP_STEP: u8 = 7;

/// `MAIN.C:194`: the hold's 200 waits.
pub const HOLD_TICKS: i64 = 200;
/// The parked tick and the show tick come before the open loop's first step.
pub const OPEN_FIRST: i64 = 2;
/// The open loop's 102 steps are τ 2–103, the hold 104–303, the close loop 304–362.
pub const HOLD_FIRST: i64 = OPEN_FIRST + OPEN_STEPS as i64;
pub const CLOSE_FIRST: i64 = HOLD_FIRST + HOLD_TICKS;
const OPEN_STEPS: usize = 102;
const CLOSE_STEPS: usize = 59;

/// One screen's ticks: 2 + 102 + 200 + 59.
pub const SCREEN_TICKS: i64 = CLOSE_FIRST + CLOSE_STEPS as i64;
/// The part: 21 screens.
pub const TICKS: i64 = SCREEN_TICKS * SCREEN_COUNT as i64;

/// The open loop's start, `y = 200*128` (`MAIN.C:176`).
const Y_FULL: u32 = 200 * 128;
/// The smooth open curve's ratio, the loop's `12/13`.
const OPEN_RATIO: f64 = 12.0 / 13.0;
/// The smooth open curve's last step: y reaches 0 at u = 101.
const OPEN_LAST: f64 = (OPEN_STEPS - 1) as f64;

/// The 4:3 screen in units: 320 × 240, a display row 1.2 units (spec §4.2).
pub const UNITS_WIDTH: f64 = 320.0;
pub const UNITS_HEIGHT: f64 = 240.0;
pub const ROW_UNITS: f64 = 1.2;

/// One screen: its picture, the palette it uploads, its caption memory and lines.
#[derive(Clone, Debug)]
pub struct Screen {
    /// 160 × 100, row-major.
    pub picture: Vec<u8>,
    /// The picture's palette after `init`'s repair (6-bit).
    pub palette: [[u8; 3]; 256],
    /// `prt`'s memory: 320 × [`CAPTION_LINES`] logical lines, the caption drawn into a cleared
    /// screen.
    pub caption: Vec<u8>,
    /// The caption's lines; an empty one draws nothing and still advances `y`.
    pub lines: Vec<Vec<u8>>,
}

/// The 21 screens, the font raster and its metrics.
#[derive(Clone, Debug)]
pub struct Credits {
    pub screens: Vec<Screen>,
    pub metrics: Metrics,
    /// The font raster, 1,500 × 40 (values 0–9).
    pub font: Vec<u8>,
    /// `fonaorder`, up to its NUL: the 47 characters the captions can use.
    pub order: Vec<u8>,
}

impl Credits {
    /// `init` and `main`'s 21 `screenin` calls, from the shipped image (port `Cred::init`).
    pub fn new() -> anyhow::Result<Credits> {
        let image = image::cred()?;
        let (stride, rows, blank) = CRED_SCAN;
        let metrics = strip::scan(&image.font, stride, rows, &image.order, blank);
        let mut screens = Vec::with_capacity(SCREEN_COUNT);
        for (k, (blob, lines)) in image.pictures.iter().zip(&image.captions).enumerate() {
            let picture = sr_assets::load(blob, sr_assets::Format::Origin)
                .with_context(|| format!("CRED picture {k}"))?;
            let (width, height) = (usize::from(picture.width()), usize::from(picture.height()));
            ensure!(
                (width, height) == (PICTURE_WIDTH, PICTURE_HEIGHT),
                "CRED picture {k} is {width}x{height}; this part's pictures are \
                 {PICTURE_WIDTH}x{PICTURE_HEIGHT}"
            );
            let mut palette: [[u8; 3]; 256] =
                std::array::from_fn(|i| picture.palette.entry(i as u8));
            repair_palette(&mut palette);
            let caption = caption_memory(&image.font, &metrics, lines)
                .with_context(|| format!("CRED caption {k}"))?;
            screens.push(Screen {
                picture: picture.pixels().to_vec(),
                palette,
                caption,
                lines: lines.clone(),
            });
        }
        Ok(Credits {
            screens,
            metrics,
            font: image.font,
            order: image.order,
        })
    }
}

/// `MAIN.C:273-317`, port `repair_palette`: entries 0–239 move to 16–255 (0–15 stay), then the
/// grey ramp `7a` (a = 0–9) lands in entries 0–9.
pub fn repair_palette(palette: &mut [[u8; 3]; 256]) {
    let source: [[u8; 3]; REPAIR_COUNT] = std::array::from_fn(|i| palette[i]);
    palette[REPAIR_SHIFT..REPAIR_SHIFT + REPAIR_COUNT].copy_from_slice(&source);
    for (a, entry) in palette.iter_mut().take(RAMP_ENTRIES).enumerate() {
        let grey = RAMP_STEP * a as u8;
        *entry = [grey; 3];
    }
}

/// The caption memory `show_screen` leaves (port `show_screen`, `draw_centred`, `draw_line`):
/// each line `prtc`'d at x = 160 − ⌊w/2⌋ from logical line 16 in steps of 42, `fonaw[ch]`
/// columns of [`FONT_ROWS`] rows a glyph, then the two-column gap. A write past the cleared
/// lines is refused (the shipped captions end at line 173).
fn caption_memory(font: &[u8], metrics: &Metrics, lines: &[Vec<u8>]) -> anyhow::Result<Vec<u8>> {
    let mut memory = vec![0u8; LINE_LEN * CAPTION_LINES];
    let mut y = TEXT_FIRST_LINE;
    for line in lines {
        let width = metrics.line_width(line);
        ensure!(
            width / 2 <= TEXT_CENTRE,
            "a {width}-pixel line does not fit"
        );
        let mut x = TEXT_CENTRE - width / 2;
        for &ch in line {
            let (column, glyph_width) = metrics.of(ch);
            for b in 0..glyph_width {
                for row in 0..FONT_ROWS {
                    let at = (y + row) * LINE_LEN + x + b;
                    ensure!(
                        at < memory.len(),
                        "the caption writes past the {CAPTION_LINES} cleared lines"
                    );
                    memory[at] = font[row * CRED_FONT_WIDTH + column + b];
                }
            }
            x += glyph_width + ADVANCE_GAP;
        }
        y += TEXT_LINE_STEP;
    }
    Ok(memory)
}

/// `MAIN.C:176`'s `for(y=200*128; y>0; y=y*12L/13)`, as its `y` values (port `open_ramp`).
pub fn open_ramp() -> &'static [u32] {
    static RAMP: OnceLock<Vec<u32>> = OnceLock::new();
    RAMP.get_or_init(|| {
        let mut y = Y_FULL;
        let mut steps = Vec::new();
        while y > 0 {
            steps.push(y);
            y = y * 12 / 13;
        }
        steps
    })
}

/// `MAIN.C:196`'s `for(y=0,v=0; y<128*200; y=y+v,v+=15)`, as its `y` values (port
/// `close_ramp`).
pub fn close_ramp() -> &'static [u32] {
    static RAMP: OnceLock<Vec<u32>> = OnceLock::new();
    RAMP.get_or_init(|| {
        let (mut y, mut v) = (0u32, 0u32);
        let mut steps = Vec::new();
        while y < Y_FULL {
            steps.push(y);
            y += v;
            v += 15;
        }
        steps
    })
}

/// Where a screen's iris is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct State {
    /// Which screen, 0–20.
    pub screen: usize,
    /// The picture's offset in pixels, + right: `320 − yy` (0 at the hold).
    pub dx: f64,
    /// The caption's rise in display rows: `s − 100` (0 at the hold).
    pub rise: f64,
    /// τ < 2: the display is parked on the empty line 400.
    pub parked: bool,
}

impl State {
    /// The port's `yy` (the display start's pixel offset): `320 − dx`.
    pub fn yy(&self) -> f64 {
        320.0 - self.dx
    }

    /// The split row: `100 + rise`.
    pub fn split(&self) -> f64 {
        100.0 + self.rise
    }
}

/// The parked state's offsets: nothing on screen.
const PARKED_DX: f64 = 320.0;
const PARKED_RISE: f64 = 100.0;

fn screen_and_tau(tick: i64) -> (usize, i64) {
    let tick = tick.clamp(0, TICKS - 1);
    ((tick / SCREEN_TICKS) as usize, tick % SCREEN_TICKS)
}

/// The integer state of tick `tick` (port `iris_display` and `Display`): `yy = 320 ∓ y/80`,
/// `s = (y/128 + 201)/2`, integer divisions; parked for τ < 2.
pub fn classic_state(tick: i64) -> State {
    let (screen, tau) = screen_and_tau(tick);
    if tau < OPEN_FIRST {
        return State {
            screen,
            dx: PARKED_DX,
            rise: PARKED_RISE,
            parked: true,
        };
    }
    let (y, opening) = if tau < CLOSE_FIRST {
        let step = ((tau - OPEN_FIRST) as usize).min(OPEN_STEPS - 1);
        (open_ramp()[step], true)
    } else {
        (close_ramp()[(tau - CLOSE_FIRST) as usize], false)
    };
    let offset = f64::from(y / 80);
    let split = (y / 128 + 201) / 2;
    State {
        screen,
        dx: if opening { offset } else { -offset },
        rise: f64::from(split) - 100.0,
        parked: false,
    }
}

/// The smooth open curve (spec §4.2): `y(u) = 25600·(r^u − r^101)/(1 − r^101)`,
/// u clamped to [0, 101], r = 12/13. It is 0 at u = 101.
pub fn smooth_open_y(u: f64) -> f64 {
    let u = u.clamp(0.0, OPEN_LAST);
    let end = OPEN_RATIO.powf(OPEN_LAST);
    f64::from(Y_FULL) * (OPEN_RATIO.powf(u) - end) / (1.0 - end)
}

/// The smooth close curve: `y = 7.5·u(u − 1)` for u ≥ 1, else 0, the closed form of
/// `y += v, v += 15`.
pub fn smooth_close_y(u: f64) -> f64 {
    if u < 1.0 { 0.0 } else { 7.5 * u * (u - 1.0) }
}

/// The continuous state at real tick `t` (spec §4.2): dx = ±y/80, rise = y/256.
pub fn smooth_state(t: f64) -> State {
    let t = t.clamp(0.0, (TICKS - 1) as f64);
    let screen = ((t / SCREEN_TICKS as f64).floor() as usize).min(SCREEN_COUNT - 1);
    let tau = t - (screen as i64 * SCREEN_TICKS) as f64;
    if tau < OPEN_FIRST as f64 {
        return State {
            screen,
            dx: PARKED_DX,
            rise: PARKED_RISE,
            parked: true,
        };
    }
    let (y, sign) = if tau < CLOSE_FIRST as f64 {
        (smooth_open_y(tau - OPEN_FIRST as f64), 1.0)
    } else {
        (smooth_close_y(tau - CLOSE_FIRST as f64), -1.0)
    };
    State {
        screen,
        dx: sign * y / 80.0,
        rise: y / 256.0,
        parked: false,
    }
}

/// The output-anchored motion scales (spec §4.2) for an output of `width_units` ×
/// `height_units`: `k_x = max(1, (W/2 + 160)/320)`, `k_y = max(1, (H/2 − 9.6)/110.4)`.
///
/// The caption's first line top is at `1.2·(100 + (s − 100)·k_y) + 9.6` units, so at s = 192
/// (τ 3) it sits on the output's bottom edge, `120 + H/2`.
pub fn anchors(width_units: f64, height_units: f64) -> (f64, f64) {
    let k_x = ((width_units / 2.0 + 160.0) / 320.0).max(1.0);
    let k_y = ((height_units / 2.0 - 9.6) / 110.4).max(1.0);
    (k_x, k_y)
}

/// The caption's first line top in units for split row `s` and `k_y`: logical line 16 shows at
/// display row s + 8.
pub fn first_line_top(s: f64, k_y: f64) -> f64 {
    ROW_UNITS * (100.0 + (s - 100.0) * k_y) + ROW_UNITS * (TEXT_FIRST_LINE / 2) as f64
}

/// The port's 320 × 200 index frame at tick `tick` (4:3): above the split, the picture (+16)
/// where `0 ≤ x + yy − 400 < 160` and r < 100; below it, `caption[2(r − s)]`; else 0.
pub fn classic_frame(credits: &Credits, tick: i64) -> [u8; FRAME_WIDTH * FRAME_HEIGHT] {
    let mut frame = [0u8; FRAME_WIDTH * FRAME_HEIGHT];
    let state = classic_state(tick);
    if state.parked {
        return frame;
    }
    let screen = &credits.screens[state.screen];
    let yy = state.yy() as i64;
    let split = state.split() as usize;
    for (r, row) in frame
        .as_chunks_mut::<FRAME_WIDTH>()
        .0
        .iter_mut()
        .enumerate()
    {
        if r < split {
            if r >= PICTURE_HEIGHT {
                continue;
            }
            for (x, out) in row.iter_mut().enumerate() {
                let px = x as i64 + yy - 400;
                if (0..PICTURE_WIDTH as i64).contains(&px) {
                    *out = screen.picture[r * PICTURE_WIDTH + px as usize]
                        .wrapping_add(PICTURE_COLOUR_OFFSET);
                }
            }
        } else {
            let line = 2 * (r - split);
            row.copy_from_slice(&screen.caption[line * LINE_LEN..][..FRAME_WIDTH]);
        }
    }
    frame
}

/// The DAC at tick `tick`: the screen's repaired palette from τ 1, the previous screen's at
/// τ 0, and screen 0's at tick 0. (τ 0 only shows index 0, black in every screen.)
pub fn classic_dac(credits: &Credits, tick: i64) -> [[u8; 3]; 256] {
    let (screen, tau) = screen_and_tau(tick);
    let shown = if tau == 0 {
        screen.saturating_sub(1)
    } else {
        screen
    };
    credits.screens[shown].palette
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::sync::OnceLock;

    fn credits() -> &'static Credits {
        static CREDITS: OnceLock<Credits> = OnceLock::new();
        CREDITS.get_or_init(|| Credits::new().unwrap())
    }

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The port's dump rule: 6-bit DAC values widened `(v·259 + 33) >> 6`, RGB per pixel.
    fn rgb(frame: &[u8], dac: &[[u8; 3]; 256]) -> Vec<u8> {
        frame
            .iter()
            .flat_map(|&i| dac[usize::from(i)])
            .map(|v| ((u32::from(v) * 259 + 33) >> 6) as u8)
            .collect()
    }

    const BLACK: &str = "4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74";

    #[test]
    fn the_ramps_are_the_sources_loops() {
        let open = open_ramp();
        assert_eq!(open.len(), 102);
        assert_eq!(&open[..4], &[25_600, 23_630, 21_812, 20_134]);
        assert_eq!(open.last(), Some(&1));
        let close = close_ramp();
        assert_eq!(close.len(), 59);
        assert_eq!(&close[..4], &[0, 0, 15, 45]);
        assert_eq!(close.last(), Some(&24_795));
        assert_eq!(SCREEN_TICKS, 2 + 102 + 200 + 59);
        assert_eq!(SCREEN_TICKS, 363);
        assert_eq!(TICKS, 7_623);
        assert_eq!((OPEN_FIRST, HOLD_FIRST, CLOSE_FIRST), (2, 104, 304));
    }

    #[test]
    fn the_classic_states_are_the_ports() {
        // Port `the_three_registers_move_once_a_tick_through_both_wipes`, plus the spec's
        // measured rows.
        let named: &[(i64, (i64, i64))] = &[
            (2, (0, 200)),
            (3, (25, 192)),
            (4, (48, 185)),
            (5, (69, 179)),
            (10, (152, 153)),
            (50, (314, 102)),
            (103, (320, 100)),
            (307, (320, 100)),
            (308, (321, 100)),
            (314, (328, 103)),
            (315, (330, 103)),
            (330, (380, 119)),
            (361, (619, 194)),
            (362, (629, 197)),
        ];
        for screen in [0, 1, 20] {
            let base = screen * SCREEN_TICKS;
            for &(tau, expected) in named {
                let state = classic_state(base + tau);
                assert!(!state.parked);
                assert_eq!(state.screen, screen as usize);
                assert_eq!(
                    (state.yy() as i64, state.split() as i64),
                    expected,
                    "τ {tau}"
                );
            }
            for tau in 102..=305 {
                let state = classic_state(base + tau);
                assert_eq!((state.dx, state.rise), (0.0, 0.0), "τ {tau}: the hold");
            }
            for tau in [0, 1] {
                assert!(classic_state(base + tau).parked);
            }
        }
        assert_eq!(classic_state(-5), classic_state(0));
        assert_eq!(classic_state(TICKS + 40), classic_state(TICKS - 1));
    }

    #[test]
    fn the_palette_repair() {
        let credits = credits();
        for (k, screen) in credits.screens.iter().enumerate() {
            let blob = &image::cred().unwrap().pictures[k];
            let picture = sr_assets::load(blob, sr_assets::Format::Origin).unwrap();
            for a in 0..10u8 {
                assert_eq!(screen.palette[usize::from(a)], [7 * a; 3]);
            }
            for i in 10..16u8 {
                assert_eq!(screen.palette[usize::from(i)], picture.palette.entry(i));
            }
            for i in 0..240u8 {
                assert_eq!(
                    screen.palette[usize::from(i) + 16],
                    picture.palette.entry(i)
                );
            }
            assert_eq!(screen.palette[0], [0; 3], "index 0 is black");
        }
    }

    #[test]
    fn the_screens_are_the_images() {
        let credits = credits();
        let image = image::cred().unwrap();
        assert_eq!(credits.screens.len(), 21);
        for (screen, lines) in credits.screens.iter().zip(&image.captions) {
            assert_eq!(screen.picture.len(), 160 * 100);
            assert_eq!(screen.caption.len(), 320 * 205);
            assert_eq!(&screen.lines, lines);
            // Nothing past logical line 16 + 42·4.
            assert!(screen.caption[320 * 184..].iter().all(|v| *v == 0));
            assert!(screen.caption.iter().all(|v| *v <= 9));
        }
        assert_eq!(credits.metrics.of(b'A'), (7, 11));
    }

    #[test]
    fn the_classic_frame_hashes_to_the_ports_idx() {
        // Spec §5's table, measured from the port's `--block 4` dumps.
        let credits = credits();
        let table: &[(&[i64], &str)] = &[
            (&[0, 1, 2, 3, 361, 362, 363, 364, 365, 7259, 7622], BLACK),
            (
                &[4],
                "261c18fa87851d4651df2fba0aa8323d6beaf34f0f60e899ecf6f69df4fdf2fe",
            ),
            (
                &[50],
                "2252f9fbf75bb3dc1ac33a0596b77cabe604267eb983b72c1450f4244065a9c8",
            ),
            (
                &[200, 102, 103, 104, 303, 304, 305],
                "8f5d0cf4f113820ef703506b8a234e9d4c9e982fa77e4705b2a11c9fb094b6bf",
            ),
            (
                &[330],
                "1ba5982f1d9b596972ccccb1ba50ee1b2b67aaeadb25e608847b5871124c85c5",
            ),
            (
                &[466],
                "c37528da89ff29d1bd4425ea2a0f862ab1fc5fd738c703b4e738468faa1ad656",
            ),
            (
                &[1109],
                "98feb760bfac0e8fa9b161f4e1c3800976d1b50a98c33546eae122fb5091b2f1",
            ),
            (
                &[1239],
                "a5751a1ab97638ea8e7dbe5b32049ef302aa9efae7fa38c78193134f1dc257e2",
            ),
            (
                &[3417],
                "d3d91e984147b67865141d13c03c4d4bef45adafd46a02bae7612863b71c73b6",
            ),
            (
                &[7410],
                "709688029b22dc9edf4c81a1b6af33bc950219d112b24b934e39c499dc11c484",
            ),
            (
                &[7600],
                "e9156b88e64c9e32450f041ad2bdcc890cfdb22610ad6931b1ad25d9fbbb2d1d",
            ),
        ];
        for (ticks, expected) in table {
            for &tick in *ticks {
                assert_eq!(hex(&classic_frame(credits, tick)), *expected, "tick {tick}");
            }
        }
    }

    #[test]
    fn the_classic_dac_hashes_to_the_ports_rgb() {
        let credits = credits();
        let table: &[(i64, &str)] = &[
            (
                50,
                "445427aeb14130c97de35b76525eb3bbd6a13e0775b3cdebc6342b93184bf74b",
            ),
            (
                200,
                "f1ea2ca5bb03fbd170978ea61f81357f5150f4e94e66e68a447d69a8b8d19598",
            ),
            (
                330,
                "0502be5142cb2829a474bf83cd15512632c6d3f5b5ef86e7852ddc3aa4b1c9d0",
            ),
            (
                466,
                "1f4945b0662743055d98d98b022c8d83ea7131b53275da26e11965b95b25f2df",
            ),
            (
                1109,
                "97715286cc7e2a70afdf1b7ffd667c44b306e0a937c76773d4145055f17d2ead",
            ),
            (
                1239,
                "7fc89a389decec8ce9a3651c84bbfdac81a6f25786dbc8400222b2dbc642a10f",
            ),
            (
                3417,
                "250d836afdac9c5aa6160c141e18d4308558a9caf38f2838a8d34996eddb98db",
            ),
            (
                7410,
                "cd5f27a573c90adea0e1a98969b89b57b35b2a170ec014ffbf33d1aa07271797",
            ),
            (
                7600,
                "fae23eea5515986a1dd1a11ec4ee4c8ff3750c827629468db100b711e7d1e7aa",
            ),
        ];
        for &(tick, expected) in table {
            let frame = classic_frame(credits, tick);
            let dac = classic_dac(credits, tick);
            assert_eq!(hex(&rgb(&frame, &dac)), expected, "tick {tick}");
        }
        // τ 0 keeps the previous screen's DAC; tick 0 has screen 0's.
        assert_eq!(classic_dac(credits, 363), credits.screens[0].palette);
        assert_eq!(classic_dac(credits, 364), credits.screens[1].palette);
        assert_eq!(classic_dac(credits, 0), credits.screens[0].palette);
    }

    #[test]
    fn smooth_follows_the_ramps() {
        for (i, &y) in open_ramp().iter().enumerate() {
            let smooth = smooth_open_y(i as f64);
            assert!(
                (smooth - f64::from(y)).abs() <= 2.78,
                "open step {i}: {smooth} against {y}"
            );
        }
        assert_eq!(smooth_open_y(0.0), 25_600.0);
        assert_eq!(smooth_open_y(101.0), 0.0);
        for (i, &y) in close_ramp().iter().enumerate() {
            assert_eq!(smooth_close_y(i as f64), f64::from(y), "close step {i}");
        }
        // The open step's dx agrees with the integer state's to 0.035 px.
        for tau in OPEN_FIRST..HOLD_FIRST {
            let (smooth, classic) = (smooth_state(tau as f64), classic_state(tau));
            assert!((smooth.dx - f64::from(open_ramp()[(tau - 2) as usize]) / 80.0).abs() < 0.035);
            assert!((smooth.dx - classic.dx).abs() < 1.04, "τ {tau}");
        }
        for screen in [0, 7, 20] {
            let base = (screen * SCREEN_TICKS) as f64;
            for edge in [103.0, 303.0, 304.0] {
                for at in [edge - 0.005, edge, edge + 0.005] {
                    let (a, b) = (smooth_state(base + at), smooth_state(base + at + 0.01));
                    assert!((a.dx - b.dx).abs() < 0.05, "τ {at}");
                    assert!((a.rise - b.rise).abs() < 0.05, "τ {at}");
                }
            }
            // The hold.
            assert_eq!(smooth_state(base + 200.0).dx, 0.0);
            assert_eq!(smooth_state(base + 200.0).rise, 0.0);
        }
        // 362/363 is a screen boundary: nothing on the output either side, in every shape.
        for (w, h) in [(320.0, 240.0), (426.0 + 2.0 / 3.0, 240.0), (256.0, 455.11)] {
            let (k_x, k_y) = anchors(w, h);
            let left = UNITS_WIDTH / 2.0 - w / 2.0;
            let bottom = UNITS_HEIGHT / 2.0 + h / 2.0;
            for t in [362.0, 362.5, 362.99] {
                let state = smooth_state(t);
                assert!(!state.parked);
                assert!(
                    240.0 + state.dx * k_x <= left,
                    "t {t}: the picture is past the left edge"
                );
                assert!(first_line_top(state.split(), k_y) >= bottom, "t {t}");
            }
            for t in [363.0, 363.5, 364.99] {
                let state = smooth_state(t);
                assert!(state.parked && state.screen == 1, "t {t}");
            }
        }
        assert_eq!(smooth_state(-3.0), smooth_state(0.0));
        assert_eq!(smooth_state(1e9), smooth_state((TICKS - 1) as f64));
    }

    #[test]
    fn the_anchors() {
        let close = |(a, b): (f64, f64), (c, d): (f64, f64)| {
            assert!((a - c).abs() < 1e-4 && (b - d).abs() < 1e-4, "{a},{b}");
        };
        let shapes = [
            ((320.0, 240.0), (1.0, 1.0)),
            ((1280.0 / 3.0, 240.0), (1.1667, 1.0)),
            ((256.0, 256.0 * 16.0 / 9.0), (1.0, 1.9742)),
        ];
        for ((w, h), expected) in shapes {
            let (k_x, k_y) = anchors(w, h);
            close((k_x, k_y), expected);
            let bottom = UNITS_HEIGHT / 2.0 + h / 2.0;
            // τ 3: classic s = 192 puts the first line on the bottom edge.
            let classic = classic_state(3);
            assert_eq!(classic.split(), 192.0);
            assert!((first_line_top(classic.split(), k_y) - bottom).abs() < 1e-9);
            let smooth = smooth_state(3.0);
            assert!((smooth.split() - 192.31).abs() < 0.01, "{}", smooth.split());
            let top = first_line_top(smooth.split(), k_y);
            assert!(top > bottom && top < bottom + 1.0, "{top} against {bottom}");
        }
    }
}
