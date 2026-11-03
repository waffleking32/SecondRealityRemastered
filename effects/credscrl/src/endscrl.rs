//! ENDSCRL's text, row table, scroll and classic CPU frame (spec §3.2, §4.3).
//!
//! Adapted from the port (`SecondRealityRust`, `bins/secondreality/src/parts/endscrl.rs`:
//! `read_text_mode` (verbatim), `line_rows`, `read_line`, `put_textline`, `render_line`,
//! `do_scroll`, `init`'s control-line refusal, and the tick map `MODE_TICK` 1,
//! `FIRST_SCROLL_TICK` 3), which translate the shipped `ENDSCRL.EXE`'s `main`, `do_scroll` and
//! `init` (`ENDSCRL/MAIN.C:57-124` where the two agree), and `shell/sequence.rs`'s
//! `EXIT_FADE_TICKS` and `EXIT_BLANK_TICKS`.
//!
//! The port writes each `do_scroll` row into a 400-line ring and moves the display start; here
//! the rows are rendered once, in order, into one long column of **global rows**, and the
//! frame after `n` scroll steps shows global row `n − 400 + j` on screen row j.

use anyhow::ensure;

use crate::image::{self, ENDSCRL_FONT_WIDTH, ENDSCROL_TXT};
use crate::strip::{self, ENDSCRL_SCAN, Metrics};

/// 640 × 400 at 4:3 (mode 0eh with CRTC 9 = 0).
pub const FRAME_WIDTH: usize = 640;
pub const FRAME_HEIGHT: usize = 400;

/// `push 0ea60h` at `0x16c3`: `read(fd, text, 60000)`.
const TEXT_READ_MAX: usize = 0xea60;
/// Borland's text-mode `read` (`0xc62`): a carriage return is dropped and a `^Z` ends the file.
const CR: u8 = b'\r';
const CTRL_Z: u8 = 0x1a;
/// The text is line-delimited; the newline is copied into `textline` and never drawn.
const LINE_END: u8 = b'\n';
/// `tstart = (639 - width) / 2` (`0x13b3-0x13be`, `MAIN.C:73`), a truncating `idiv`.
const TEXT_CENTRE: i32 = 0x27f;
/// A line whose first byte is `[` is a control line; `%` ends the part.
const CONTROL: u8 = b'[';
const END: u8 = b'%';
/// `mov bx,19h` at `0x165a`: every other line lasts 25 rows.
const LINE_ROWS: i32 = 0x19;
/// `MAIN.C:57`'s `char textline[100]`.
const TEXTLINE_LEN: usize = 100;
/// `int mtau[8]={128,64,32,16,8,4,2,1}`: `x & 7` picks bit `7 - (x & 7)`.
const MTAU: [u8; 8] = [128, 64, 32, 16, 8, 4, 2, 1];
/// `scanbuf[4][80]`: four planes, 80 bytes a line.
const PLANES: usize = 4;
const LINE_BYTES: usize = FRAME_WIDTH / 8;

/// The tick of the first `do_scroll`; one every two ticks after it.
pub const FIRST_SCROLL_TICK: i64 = 3;
/// The `do_scroll` that reads the `%` line: `3 + 2·11,482`.
pub const END_TICK: i64 = 22_967;
/// The shell's exit stage after the part ends: the 64-tick music fade, then 20 blank ticks.
pub const FADE_TICKS: i64 = 64;
pub const BLANK_TICKS: i64 = 20;
/// The effect: the part's 22,968 ticks and the 84-tick exit stage (ruling ES1).
pub const TICKS: i64 = END_TICK + 1 + FADE_TICKS + BLANK_TICKS;
/// The scroll steps at the `%`: they stay there.
pub const END_STEPS: i64 = (END_TICK - 1) / 2;

/// The grey DAC (`0x122a-0x1326`): value 1 = 20, 2 = 40, 3 and above = 60 (6-bit); 0 black.
pub const GREYS: [u8; 4] = [0, 20, 40, 60];

/// Borland's `read` on a text-mode handle (port `read_text_mode`, verbatim): the bytes are read
/// into `buffer`, then compacted in place, a carriage return skipped and a `^Z` ending the
/// file; the count kept is returned. The bytes past it are the raw read's own.
pub fn read_text_mode(file: &[u8], buffer: &mut [u8]) -> usize {
    let read = file.len().min(TEXT_READ_MAX).min(buffer.len());
    buffer[..read].copy_from_slice(&file[..read]);
    let mut kept = 0;
    for at in 0..read {
        let byte = buffer[at];
        if byte == CTRL_Z {
            break;
        }
        if byte != CR {
            buffer[kept] = byte;
            kept += 1;
        }
    }
    kept
}

/// How many rows the line in `textline` lasts (port `line_rows`, `0x164f-0x1681`): 25, or a
/// control line's `(t[1] − '0')·10 + t[2] − '0'`, so `[8`, whose third byte is the newline,
/// lasts 42.
pub fn line_rows(textline: &[u8]) -> i32 {
    if textline[0] != CONTROL {
        return LINE_ROWS;
    }
    (i32::from(textline[1]) - i32::from(b'0')) * 10 + i32::from(textline[2]) - i32::from(b'0')
}

/// One text line as `read_line` leaves it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    /// The characters `render_line` draws: `textline[..chars]`, empty for a control line.
    pub chars: Vec<u8>,
    /// The pen's first column, `(639 − Σ(fonaw + 2))/2`.
    pub tstart: i32,
    /// Its first global row.
    pub start_row: usize,
    /// How many rows it lasts.
    pub rows: usize,
}

/// The scroller's whole column: the lines through the `%`, and every row rendered.
#[derive(Clone, Debug)]
pub struct Scroller {
    /// The lines through the `%` line (538).
    pub lines: Vec<Line>,
    /// The 11,507 rendered rows, values 0–3.
    pub rows: Vec<[u8; FRAME_WIDTH]>,
    pub metrics: Metrics,
    /// The raster, 1,550 × 25 (values 0–3).
    pub raster: Vec<u8>,
    /// The last global row with ink: 10,774.
    pub last_ink_row: usize,
}

/// `read_line` and `render_line`'s state (port `Endscrl`): the text, `tptr` and the reused
/// `textline`.
struct Reader<'a> {
    text: &'a [u8],
    metrics: &'a Metrics,
    tptr: usize,
    textline: Vec<u8>,
    chars: usize,
    tstart: i32,
}

impl Reader<'_> {
    /// Port `read_line` (`0x1351-0x13ca`): characters to the newline, each adding
    /// `fonaw[c] + 2`; the newline copied and stepped over; the line centred; `chars = 0` for a
    /// control line. `textline` is never cleared.
    fn read_line(&mut self) {
        let mut width = 0i32;
        let mut a = 0usize;
        while self.tptr < self.text.len() && self.text[self.tptr] != LINE_END {
            let character = self.text[self.tptr];
            self.put_textline(a, character);
            width += self.metrics.fonaw[usize::from(character)] as i32 + 2;
            self.tptr += 1;
            a += 1;
        }
        let newline = self.text.get(self.tptr).copied().unwrap_or(0);
        self.put_textline(a, newline);
        self.tptr += 1;
        self.chars = a;
        self.tstart = (TEXT_CENTRE - width) / 2;
        if self.textline[0] == CONTROL {
            self.chars = 0;
        }
    }

    fn put_textline(&mut self, at: usize, character: u8) {
        if at >= self.textline.len() {
            self.textline.resize(at + 1, 0);
        }
        self.textline[at] = character;
    }
}

/// Port `render_line` (`0x13d0-0x152a`): the pen walks the line from `tstart`, two columns of
/// gap after each character, and XORs each strip value's four low bits into four planes; the
/// planes are folded back into values.
fn render_line(
    raster: &[u8],
    metrics: &Metrics,
    chars: &[u8],
    tstart: i32,
    row: usize,
) -> [u8; FRAME_WIDTH] {
    let mut scanbuf = [0u8; PLANES * LINE_BYTES];
    let mut x = tstart;
    for &character in chars {
        let (column, width) = metrics.of(character);
        for b in 0..width {
            let value = raster[row * ENDSCRL_FONT_WIDTH + column + b];
            if (0..FRAME_WIDTH as i32).contains(&x) {
                let bit = MTAU[(x & 7) as usize];
                for plane in 0..PLANES {
                    if value & (1 << plane) != 0 {
                        scanbuf[plane * LINE_BYTES + (x / 8) as usize] ^= bit;
                    }
                }
            }
            x += 1;
        }
        x += 2;
    }
    let mut out = [0u8; FRAME_WIDTH];
    for (pixel, value) in out.iter_mut().enumerate() {
        for plane in 0..PLANES {
            if scanbuf[plane * LINE_BYTES + pixel / 8] & MTAU[pixel & 7] != 0 {
                *value |= 1 << plane;
            }
        }
    }
    out
}

impl Scroller {
    /// `init` and every `do_scroll` through the `%` line's 25 rows, from the shipped image and
    /// text (port `Endscrl::init`, `do_scroll`).
    pub fn new() -> anyhow::Result<Scroller> {
        let image = image::endscrl()?;
        let (stride, scan_rows, blank) = ENDSCRL_SCAN;
        let metrics = strip::scan(&image.raster, stride, scan_rows, &image.order, blank);
        let mut text = image.text;
        read_text_mode(ENDSCROL_TXT, &mut text);
        let raster = image.raster;

        let mut reader = Reader {
            text: &text,
            metrics: &metrics,
            tptr: 0,
            textline: vec![0; TEXTLINE_LEN],
            chars: 0,
            tstart: 0,
        };
        let mut lines = Vec::new();
        let mut rows = Vec::new();
        loop {
            ensure!(
                reader.tptr < text.len(),
                "ENDSCROL.TXT has no `%` line within the text buffer"
            );
            reader.read_line();
            let count = line_rows(&reader.textline);
            ensure!(
                count > 0,
                "ENDSCROL.TXT: the control line {:?} lasts no rows",
                String::from_utf8_lossy(&reader.textline[..3])
            );
            let count = count as usize;
            // A control line's `line` counts 0..count but draws nothing; a text line's is the
            // raster row, 0..25.
            ensure!(
                reader.chars == 0 || count <= scan_rows,
                "a {count}-row text line"
            );
            let chars = reader.textline[..reader.chars].to_vec();
            lines.push(Line {
                chars,
                tstart: reader.tstart,
                start_row: rows.len(),
                rows: count,
            });
            let line = lines.last().expect("pushed");
            for row in 0..count {
                rows.push(if line.chars.is_empty() {
                    [0; FRAME_WIDTH]
                } else {
                    render_line(&raster, &metrics, &line.chars, line.tstart, row)
                });
            }
            if reader.textline[0] == END {
                break;
            }
        }
        let last_ink_row = rows
            .iter()
            .rposition(|row| row.iter().any(|v| *v != 0))
            .ok_or_else(|| anyhow::anyhow!("ENDSCROL.TXT draws nothing"))?;
        Ok(Scroller {
            lines,
            rows,
            metrics,
            raster,
            last_ink_row,
        })
    }

    /// The scroll rate for an output `height_rows` tall (spec §4.3, ruling ES3):
    /// `(H + last_ink_row − 1)/(last_ink_row + 400 − 1)`, so global row 0 enters at step 1 and
    /// the last ink row leaves the top at the original's step in every shape.
    pub fn rate(&self, height_rows: f64) -> f64 {
        rate_for(height_rows, self.last_ink_row)
    }
}

/// The rate for an output `height_rows` tall when the last ink row is `last_ink_row`:
/// `(H + last − 1)/(last + 400 − 1)` ([`Scroller::rate`]).
pub fn rate_for(height_rows: f64, last_ink_row: usize) -> f64 {
    let last = last_ink_row as f64;
    (height_rows + last - 1.0) / (last + FRAME_HEIGHT as f64 - 1.0)
}

/// The rate for the shipped text's last ink row, 10,774: `(H + 10773)/11173`.
pub fn rate(height_rows: f64) -> f64 {
    rate_for(height_rows, SHIPPED_LAST_INK_ROW)
}

/// The shipped text's last inked global row ("Second Reality", line 508, font row 17);
/// `Scroller::new` measures it and the tests pin the two equal.
pub const SHIPPED_LAST_INK_ROW: usize = 10_774;

/// The `do_scroll`s run after tick `tick`: 0 before tick 3, then ⌊(tick − 1)/2⌋, frozen at the
/// `%` (11,483 from 22,967).
pub fn steps(tick: i64) -> i64 {
    if tick < FIRST_SCROLL_TICK {
        0
    } else {
        ((tick - 1) / 2).min(END_STEPS)
    }
}

/// The smooth scroll (spec §4.3, ruling ES4): 0 for t ≤ 2, t − 2 on [2, 3], then (t − 1)/2,
/// frozen at 11,483. Continuous, black through t = 2, and equal to [`steps`] at every odd tick
/// from 3.
pub fn smooth_steps(t: f64) -> f64 {
    let first = FIRST_SCROLL_TICK as f64;
    let s = if t <= first - 1.0 {
        0.0
    } else if t <= first {
        t - (first - 1.0)
    } else {
        (t - 1.0) / 2.0
    };
    s.min(END_STEPS as f64)
}

/// Row g's distance above the output's bottom edge, in rows, after s steps at rate v:
/// `1 + v·(s − 1) − g`. It is drawn when 0 < d ≤ H. Classic uses [`classic_lead`]` − g`.
pub fn distance(g: f64, s: f64, v: f64) -> f64 {
    1.0 + v * (s - 1.0) - g
}

/// Classic's whole-row lead after `n ≥ 1` steps at rate `v`: `⌈1 + v·(n − 1)⌉`, the global
/// row one past the bottom output row's. Row g covers the output rows `[H − d, H − d + 1)` for
/// `d = lead − g`, so it is gone once `d ≥ H + 1`; rounding toward leaving makes the last ink
/// row leave at step 11,175 (tick 22,351) for every H, as the smooth scroll's `d > H` does
/// (spec §4.3). At v = 1 (4:3, 16:9) it is the port's n exactly; row 0 enters at step 1.
pub fn classic_lead(n: i64, v: f64) -> i64 {
    (1.0 + v * (n - 1) as f64).ceil() as i64
}

/// The port's 640 × 400 index frame at tick `tick` (4:3): row j shows global row
/// `n − 400 + j` where that is in the table, else 0.
pub fn classic_frame(scroller: &Scroller, tick: i64) -> Vec<u8> {
    let mut frame = vec![0u8; FRAME_WIDTH * FRAME_HEIGHT];
    let n = steps(tick);
    for (j, out) in frame
        .as_chunks_mut::<FRAME_WIDTH>()
        .0
        .iter_mut()
        .enumerate()
    {
        let g = n - FRAME_HEIGHT as i64 + j as i64;
        if let Some(row) = usize::try_from(g).ok().and_then(|g| scroller.rows.get(g)) {
            out.copy_from_slice(row);
        }
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::sync::OnceLock;

    fn scroller() -> &'static Scroller {
        static SCROLLER: OnceLock<Scroller> = OnceLock::new();
        SCROLLER.get_or_init(|| Scroller::new().unwrap())
    }

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn rgb(frame: &[u8]) -> Vec<u8> {
        frame
            .iter()
            .flat_map(|&v| [GREYS[usize::from(v.min(3))]; 3])
            .map(|v| ((u32::from(v) * 259 + 33) >> 6) as u8)
            .collect()
    }

    const BLACK: &str = "24a046dc04fefdb652e4077b41162490b344a4dd45f918505477f84c592f3070";

    #[test]
    fn the_text_is_read_in_text_mode() {
        // Port `the_text_is_read_in_text_mode_without_its_carriage_returns`.
        assert_eq!(ENDSCROL_TXT.len(), 6_141);
        assert!(ENDSCROL_TXT.ends_with(b"\r\n"));
        let mut text = image::endscrl().unwrap().text;
        assert_eq!(read_text_mode(ENDSCROL_TXT, &mut text), 5_599);
        let stripped: Vec<u8> = ENDSCROL_TXT.iter().copied().filter(|b| *b != CR).collect();
        assert_eq!(&text[..5_599], &stripped[..]);
        assert_eq!(&text[5_599..6_141], &ENDSCROL_TXT[5_599..], "the raw tail");
        let mut buffer = [9u8; 8];
        assert_eq!(read_text_mode(b"a\r\nb\x1ac", &mut buffer), 3);
        assert_eq!(buffer, [b'a', b'\n', b'b', b'b', CTRL_Z, b'c', 9, 9]);
        for (form, rows) in [
            (&b"[8\n"[..], 42),
            (b"[10\n", 10),
            (b"[12\n", 12),
            (b"[15\n", 15),
            (b"Canada\n", 25),
        ] {
            assert_eq!(line_rows(form), rows);
        }
    }

    #[test]
    fn the_line_table() {
        let scroller = scroller();
        let lines = &scroller.lines;
        assert_eq!(lines.len(), 538);
        assert_eq!(lines[537].start_row, 11_482);
        assert_eq!(lines[537].rows, 25);
        assert_eq!(scroller.rows.len(), 11_507);
        for pair in lines.windows(2) {
            assert_eq!(pair[1].start_row, pair[0].start_row + pair[0].rows);
        }
        let count = |rows: usize| lines.iter().filter(|line| line.rows == rows).count();
        assert_eq!(
            [count(12), count(10), count(15), count(42)],
            [135, 14, 8, 6]
        );
        assert_eq!(count(25), 538 - 135 - 14 - 8 - 6);
        // Line 18, `[15` under "Canada", draws nothing for 15 rows.
        assert_eq!(lines[17].chars, b"Canada");
        assert!(lines[18].chars.is_empty());
        assert_eq!(lines[18].rows, 15);
        let at = lines[18].start_row;
        assert!(scroller.rows[at..at + 15].iter().flatten().all(|v| *v == 0));
        assert!(scroller.rows[at - 25..at].iter().flatten().any(|v| *v != 0));

        let inked_line = |line: &Line| {
            scroller.rows[line.start_row..line.start_row + line.rows]
                .iter()
                .flatten()
                .any(|v| *v != 0)
        };
        assert_eq!(lines.iter().filter(|line| inked_line(line)).count(), 267);
        let glyphs: usize = lines
            .iter()
            .flat_map(|line| &line.chars)
            .filter(|&&ch| ch != b' ' && scroller.metrics.of(ch).1 > 0)
            .count();
        assert_eq!(glyphs, 4_034);
        let (widest, width) = lines
            .iter()
            .enumerate()
            .map(|(i, line)| (i, scroller.metrics.line_width(&line.chars)))
            .max_by_key(|&(i, w)| (w, std::cmp::Reverse(i)))
            .unwrap();
        assert_eq!((widest, width), (367, 592));
        assert_eq!(lines[367].tstart, 23);
        let columns: Vec<usize> = (0..FRAME_WIDTH)
            .filter(|&x| scroller.rows.iter().any(|row| row[x] != 0))
            .collect();
        assert_eq!((columns[0], *columns.last().unwrap()), (23, 612));
        assert_eq!(scroller.last_ink_row, 10_774);
        assert_eq!(scroller.last_ink_row, SHIPPED_LAST_INK_ROW);
        assert!(scroller.rows.iter().flatten().all(|v| *v <= 3));
        // "Second Reality", font row 17.
        let holder = lines
            .iter()
            .rposition(|line| line.start_row <= 10_774)
            .unwrap();
        assert_eq!(holder, 508);
        assert_eq!(10_774 - lines[508].start_row, 17);
        assert_eq!(lines[537].chars, b"%");
    }

    #[test]
    fn steps_are_the_tick_map() {
        for (tick, n) in [
            (0, 0),
            (2, 0),
            (3, 1),
            (4, 1),
            (5, 2),
            (100, 49),
            (183, 91),
            (1000, 499),
            (22_350, 11_174),
            (22_351, 11_175),
        ] {
            assert_eq!(steps(tick), n, "tick {tick}");
        }
        for tick in [22_967, 22_968, 23_031, 23_051, 23_052, 1_000_000] {
            assert_eq!(steps(tick), 11_483, "tick {tick}");
        }
        assert_eq!(steps(-4), 0);
        for (t, s) in [(0.0, 0.0), (2.0, 0.0), (2.5, 0.5), (3.0, 1.0), (4.0, 1.5)] {
            assert_eq!(smooth_steps(t), s, "t {t}");
        }
        assert_eq!(smooth_steps(22_967.0), 11_483.0);
        assert_eq!(smooth_steps(30_000.0), 11_483.0);
        for tick in (3..23_000).step_by(2) {
            assert_eq!(smooth_steps(tick as f64), steps(tick) as f64);
        }
        for t in [2.0, 3.0] {
            assert!((smooth_steps(t - 1e-9) - smooth_steps(t + 1e-9)).abs() < 1e-6);
        }
        assert_eq!(TICKS, 23_052);
        assert_eq!(END_STEPS, 11_483);
    }

    #[test]
    fn the_classic_frame_hashes_to_the_ports_idx() {
        let scroller = scroller();
        let table: &[(&[i64], &str)] = &[
            (&[2, 22_351, 22_966, 22_967, 22_968, 23_031, 23_051], BLACK),
            (
                &[3, 4],
                "b6316a0a8ea6b7edb08400a543838138baf1fb0c9054fa95c30fe9e85a4c62d7",
            ),
            (
                &[183, 184],
                "7a435f91d8e791e12eeb8021f721bc5f1aa5ae2a4af71407b6440710c1f5208c",
            ),
            (
                &[1000],
                "3a9efdb59551fdc7fcda7ba1ce129b98e623a530b15f4a75a8f273f99df5f7f5",
            ),
            (
                &[5000],
                "0d40fd98b73480287ad2d14d296ff0aaafdb3b31eda9eb6636b0bfc5b2bb37fc",
            ),
            (
                &[22_350],
                "3f22b1fba859f8f15fe3494ddc2e796d268cf1ceb376562dc252f6de0f4b2ef5",
            ),
        ];
        for (ticks, expected) in table {
            for &tick in *ticks {
                assert_eq!(
                    hex(&classic_frame(scroller, tick)),
                    *expected,
                    "tick {tick}"
                );
            }
        }
        let rgbs: &[(i64, &str)] = &[
            (
                3,
                "428b5738a698d20fba601ef4aaaa09dcc433dbbd6422a2981b2f512ed02c8368",
            ),
            (
                1000,
                "640c7ea1652f8c007e707f817bf2f9dbc453b1a3dbb87e5ac4ee5327cb507583",
            ),
            (
                5000,
                "4fda6f21b6dee444f71500d29c5f281c114bfc55f4127f14cc49b07a002ff055",
            ),
            (
                22_350,
                "41e181eb78f533adedb5d3e1a954efc3bb1ca83fc9b3f468769d3a8860da5106",
            ),
        ];
        for &(tick, expected) in rgbs {
            assert_eq!(
                hex(&rgb(&classic_frame(scroller, tick))),
                expected,
                "tick {tick}"
            );
        }
    }

    #[test]
    fn the_rate() {
        let scroller = scroller();
        assert_eq!(rate(400.0), 1.0);
        assert_eq!(scroller.rate(400.0), 1.0);
        let portrait = 8000.0 / 9.0;
        assert!(
            (rate(portrait) - 1.043756).abs() < 1e-6,
            "{}",
            rate(portrait)
        );
        let last = scroller.last_ink_row as f64;
        for h in [400.0, 600.0, 888.9, portrait, 1500.0] {
            let v = rate(h);
            let classic = |g: f64, n: i64| classic_lead(n, v) as f64 - g;
            // Row 0 first shows at step 1 (tick 3); nothing at step 0.
            assert_eq!(classic_lead(1, v), 1);
            assert!(classic(0.0, 1) > 0.0 && distance(0.0, 1.0, v) > 0.0);
            assert_eq!(distance(0.0, 1.0, v), 1.0);
            assert!(distance(0.0, 0.0, v) <= 0.0);
            assert_eq!(steps(3), 1);
            // The last ink row's d first exceeds H at step 11,175 (tick 22,351).
            assert!(distance(last, 11_174.0, v) <= h + 1e-9);
            assert!(distance(last, 11_175.0, v) > h);
            // Classic: the last ink row covers output rows [H − d, H − d + 1), so it is gone
            // from step 11,175 (d ≥ H + 1) and still shows at 11,174, for every H.
            assert!(
                classic(last, 11_175) >= h + 1.0,
                "H {h}: {}",
                classic(last, 11_175)
            );
            assert!(
                classic(last, 11_174) < h + 1.0,
                "H {h}: {}",
                classic(last, 11_174)
            );
            if v == 1.0 {
                for n in [1, 2, 400, 11_175, 11_483] {
                    assert_eq!(classic_lead(n, v), n);
                }
            }
            assert_eq!(steps(22_351), 11_175);
        }
    }
}
