//! Classic's replay (spec §4.2): the port's 121 PANICEND ticks, run once
//! from TECHNO's hand-over, without the engine.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/`
//! `panicend.rs` (`fade_tables`, `pulse_value`, `copyline`, `first_copy`,
//! `collapse`, `line_iteration` and `Part::frame`'s segment order), itself
//! from `PANIC/SHUTDOWN.C` and `PANIC/ASMYT.ASM`. The composition is the
//! port engine's `compose_band` over the view each tick leaves: the frame
//! is sized from the view as the tick starts and read through the view as
//! it then stands.
//!
//! The input is the port's block-2 hand-over: `TROLL.UP`'s indices in the
//! right half (columns 320–639) of a 640×400 surface, an empty left half,
//! and `TROLL.UP`'s 6-bit palette as the DAC.

use techno::troll::{HEIGHT, Picture, WIDTH};

/// The collapse's `a` values: `a = 32; a > 2; a = a*5/6` in C integer
/// arithmetic, which ends at 3 (`SHUTDOWN.C:91`).
pub const COLLAPSE_A: [i32; 11] = [32, 26, 21, 17, 14, 11, 9, 7, 5, 4, 3];
/// The part's last drawing tick: the pulse's last value. Tick 121 is
/// `sleep(1)`, and the shell holds this frame.
pub const LAST_DRAWN_TICK: usize = 120;

/// One memory row: 160 plane bytes, four pixels each.
const PLANE_ROW: usize = 160;
/// The surface's row: 640 pixels.
const LINE_PIXELS: usize = 640;
/// The surface's rows.
const SURFACE_ROWS: usize = 400;
/// The displayed width.
const SCREEN_WIDTH: usize = 320;
/// `copyline`'s count: 80 words.
const COPY_WORDS: usize = 80;
/// `for(x=20;x<=160;x+=3)`.
const LINE_START: i32 = 20;
const LINE_STEP: i32 = 3;
/// Tick numbers (the port's `*_STEP` constants).
const COLLAPSE_FIRST: usize = 3;
const COLLAPSE_LAST: usize = COLLAPSE_FIRST + COLLAPSE_A.len() - 1;
const LINE_FIRST: usize = COLLAPSE_LAST + 1;
const LINE_LAST: usize = LINE_FIRST + ((160 - LINE_START) / LINE_STEP) as usize;
const DOT: usize = LINE_LAST + 1;

/// `SHUTDOWN.C:62`: the 64 fade tables, `(a·63 + pal[b]·(64 − a))/64` for
/// bytes `b = 3..767`. Entry 0 stays black in every table.
pub fn fade_tables(dac: &[u8; 768]) -> Vec<u8> {
    let mut tables = vec![0u8; 64 * 768];
    for a in 0..64usize {
        for b in 3..768usize {
            let mixed = (a as u32 * 63 + u32::from(dac[b]) * (64 - a) as u32) / 64;
            tables[a * 768 + b] = mixed as u8;
        }
    }
    tables
}

/// `SHUTDOWN.C:133`: `b = cos(a/120.0*3*2*π)*31.0+32`, truncated.
pub fn pulse_value(a: u32) -> u8 {
    let value = (f64::from(a) / 120.0 * 3.0 * 2.0 * std::f64::consts::PI).cos() * 31.0 + 32.0;
    value as u8
}

/// `tw_putpixel`.
fn putpixel(surface: &mut [u8], x: i32, y: i32, colour: u8) {
    surface[y as usize * LINE_PIXELS + x as usize] = colour;
}

/// `tw_getpixel`.
fn getpixel(surface: &[u8], x: i32, y: i32) -> u8 {
    surface[y as usize * LINE_PIXELS + x as usize]
}

/// `copyline` (`ASMYT.ASM:9-24`): 80 word moves in write mode 1, each
/// storing the latch loaded by the pair's **second** planar byte to both
/// destination planar bytes. `from` and `to` are planar-byte addresses; one
/// planar byte is four surface pixels. The moves run in increasing order.
fn copyline(surface: &mut [u8], from: usize, to: usize) {
    for word in 0..COPY_WORDS {
        let source = 4 * (from + 2 * word + 1);
        let mut pixel = [0u8; 4];
        pixel.copy_from_slice(&surface[source..source + 4]);
        let dest = 4 * (to + 2 * word);
        surface[dest..dest + 4].copy_from_slice(&pixel);
        surface[dest + 4..dest + 8].copy_from_slice(&pixel);
    }
}

/// `SHUTDOWN.C:63-64`: the picture's every fourth row into memory rows
/// 150..249.
fn first_copy(surface: &mut [u8]) {
    for y in 0..100i32 {
        for x in 0..SCREEN_WIDTH as i32 {
            let value = getpixel(surface, x + 320, y * 4);
            putpixel(surface, x, y + 150, value);
        }
    }
}

/// `SHUTDOWN.C:91-102`: one `a` pass of the collapse.
fn collapse(surface: &mut [u8], a: i32) {
    for b in (a / 2)..=a {
        let b = b as usize;
        copyline(surface, 0, 200 * PLANE_ROW - b * 320);
        copyline(surface, 0, 200 * PLANE_ROW + b * 320);
    }
    for b in 0..a {
        let from = 80 + (400 * b / a) as usize * PLANE_ROW;
        let to = (200 * PLANE_ROW as i32 + (b - a / 2) * 320) as usize;
        copyline(surface, from, to);
    }
}

/// `SHUTDOWN.C:116-127`: one iteration of the line loop.
fn line_iteration(surface: &mut [u8], x: i32) {
    for (left, right) in [
        (x, 320 - x),
        (x + 1, 319 - x),
        (x + 2, 318 - x),
        (x + 3, 317 - x),
    ] {
        putpixel(surface, left, 200, 0);
        putpixel(surface, right, 200, 0);
    }
}

/// One tick's displayed frame: `width × height` indices, row-major, and the
/// 6-bit DAC in force.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub indices: Vec<u8>,
    pub dac: [u8; 768],
}

/// How a tick's frame reads the surface.
#[derive(Clone, Copy)]
enum View {
    /// 400 rows from memory row 100 (`tw_setstart(100*160)`), wrapping.
    Start100,
    /// 400 rows from memory row 0: tick 1, sized from tick 0's view.
    Full,
    /// 200 rows, two memory rows apart (`13h = 0xA0`).
    Halved,
}

fn compose(surface: &[u8], view: View, dac: [u8; 768]) -> Frame {
    let height = match view {
        View::Start100 | View::Full => 400,
        View::Halved => 200,
    };
    let mut indices = Vec::with_capacity(SCREEN_WIDTH * height);
    for r in 0..height {
        let row = match view {
            // The port's surface is 400 rows; the view's rows 400–499
            // wrap to memory rows 0–99 of the black left half (§4.6).
            View::Start100 => (100 + r) % SURFACE_ROWS,
            View::Full => r,
            View::Halved => 2 * r,
        };
        let at = row * LINE_PIXELS;
        indices.extend_from_slice(&surface[at..at + SCREEN_WIDTH]);
    }
    Frame {
        width: SCREEN_WIDTH,
        height,
        indices,
        dac,
    }
}

/// The 121 frames of ticks 0..=120, built once.
pub struct Replay {
    frames: Vec<Frame>,
}

impl Replay {
    /// Runs the port's ticks 0..=120 from TECHNO's hand-over of `picture`.
    pub fn new(picture: &Picture) -> Replay {
        let mut surface = vec![0u8; LINE_PIXELS * SURFACE_ROWS];
        for y in 0..HEIGHT {
            let at = y * LINE_PIXELS + 320;
            surface[at..at + WIDTH].copy_from_slice(&picture.pixels[y * WIDTH..(y + 1) * WIDTH]);
        }
        let mut dac = [0u8; 768];
        for (i, rgb) in picture.palette.iter().enumerate() {
            dac[3 * i..3 * i + 3].copy_from_slice(rgb);
        }
        let fadepals = fade_tables(&dac);
        let table = |a: usize| -> [u8; 768] {
            let mut t = [0u8; 768];
            t.copy_from_slice(&fadepals[a * 768..(a + 1) * 768]);
            t
        };

        let mut frames = Vec::with_capacity(LAST_DRAWN_TICK + 1);
        for tick in 0..=LAST_DRAWN_TICK {
            let view = match tick {
                0 => View::Start100,
                1 => View::Full,
                _ => View::Halved,
            };
            match tick {
                // `SHUTDOWN.C:61-66`: row 0 blacked, the first copy and the
                // start at row 100.
                0 => {
                    for x in 0..SCREEN_WIDTH as i32 {
                        putpixel(&mut surface, x, 0, 0);
                    }
                    first_copy(&mut surface);
                }
                // The mode change, `fadepals[3]` and the white entry 0.
                1 => {
                    dac = table(3);
                    dac[..3].copy_from_slice(&[63, 63, 63]);
                }
                // `fadepals[20]` and the halved line offset.
                2 => dac = table(20),
                // The eleven passes; the last one also runs the two closing
                // copies (`SHUTDOWN.C:104-105`).
                s @ COLLAPSE_FIRST..=COLLAPSE_LAST => {
                    let a = COLLAPSE_A[s - COLLAPSE_FIRST];
                    dac = table((63 - a) as usize);
                    collapse(&mut surface, a);
                    if s == COLLAPSE_LAST {
                        copyline(&mut surface, 0, 202 * PLANE_ROW);
                        copyline(&mut surface, 0, 198 * PLANE_ROW);
                    }
                }
                s @ LINE_FIRST..=LINE_LAST => {
                    let x = LINE_START + LINE_STEP * (s - LINE_FIRST) as i32;
                    line_iteration(&mut surface, x);
                }
                // `tw_putpixel(160, 200, 1)` and the pulse.
                s => {
                    if s == DOT {
                        putpixel(&mut surface, 160, 200, 1);
                    }
                    let b = pulse_value((s - DOT) as u32);
                    dac[3..6].copy_from_slice(&[b, b, b]);
                }
            }
            frames.push(compose(&surface, view, dac));
        }
        Replay { frames }
    }

    /// The frame of `tick`, clamped to 0..=120.
    pub fn frame(&self, tick: i64) -> &Frame {
        &self.frames[tick.clamp(0, LAST_DRAWN_TICK as i64) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use techno::troll::PAINTED;
    use techno::troll::decode;

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn troll_dac(p: &Picture) -> [u8; 768] {
        let mut dac = [0u8; 768];
        for (i, rgb) in p.palette.iter().enumerate() {
            dac[3 * i..3 * i + 3].copy_from_slice(rgb);
        }
        dac
    }

    fn entry(table: &[u8], i: usize) -> [u8; 3] {
        [table[3 * i], table[3 * i + 1], table[3 * i + 2]]
    }

    #[test]
    fn the_troll_is_techno_s_and_the_ports() {
        let p = decode().unwrap();
        assert_eq!(
            hex(&p.pixels),
            "1ce7e3d547db5b333c1d99c6a815cc3264273dc1427c846ac815e6d8c320900a",
            "the port's techno_008769.idx"
        );
        let painted: Vec<usize> = (0..WIDTH)
            .filter(|&x| (0..HEIGHT).any(|y| p.pixels[y * WIDTH + x] != 0))
            .collect();
        assert_eq!(painted, (PAINTED.0..=PAINTED.1).collect::<Vec<_>>());
    }

    #[test]
    fn the_fade_tables_start_at_byte_three() {
        // The port's pattern test.
        let mut pal = [0u8; 768];
        for (i, byte) in pal.iter_mut().enumerate() {
            *byte = (i % 61) as u8;
        }
        let tables = fade_tables(&pal);
        assert_eq!(tables.len(), 64 * 768);
        for a in 0..64u32 {
            let table = &tables[a as usize * 768..(a as usize + 1) * 768];
            assert_eq!(&table[..3], &[0, 0, 0], "a={a}");
            for b in 3..768usize {
                let want = ((a * 63 + u32::from(pal[b]) * (64 - a)) / 64) as u8;
                assert_eq!(table[b], want, "a={a} b={b}");
            }
        }

        let tables = fade_tables(&troll_dac(&decode().unwrap()));
        let t = |a: usize| &tables[a * 768..(a + 1) * 768];
        assert_eq!(entry(t(3), 23), [29, 35, 41]);
        assert_eq!(entry(t(20), 23), [38, 43, 47]);
        assert_eq!(entry(t(56), 44), [58, 56, 56]);
        assert_eq!(entry(t(60), 69), [61, 61, 61]);
        for a in 0..64 {
            assert_eq!(entry(t(a), 0), [0, 0, 0], "a={a}");
        }
    }

    #[test]
    fn copyline_stores_the_second_byte_of_each_pair_twice() {
        // Adapted from the port's
        // `copyline_moves_eighty_words_and_stores_the_second_byte_of_each_pair_twice`.
        let mut surface = vec![0u8; LINE_PIXELS * SURFACE_ROWS];
        for b in 0..PLANE_ROW {
            for p in 0..4 {
                surface[10 * LINE_PIXELS + 4 * b + p] =
                    (b as u8).wrapping_mul(7).wrapping_add(3) ^ 0xA5 ^ p as u8;
            }
        }
        copyline(&mut surface, 10 * PLANE_ROW, 50 * PLANE_ROW);
        for k in 0..COPY_WORDS {
            let source = 4 * (10 * PLANE_ROW + 2 * k + 1);
            let want = surface[source..source + 4].to_vec();
            for i in 0..8usize {
                assert_eq!(
                    surface[50 * LINE_PIXELS + 8 * k + i],
                    want[i % 4],
                    "pair {k} pixel {i}"
                );
            }
        }
        // 80 words = 160 planar bytes = 640 pixels, and no further.
        assert_eq!(
            surface[50 * LINE_PIXELS + 639],
            surface[50 * LINE_PIXELS + 635]
        );
        assert_eq!(surface[50 * LINE_PIXELS + 640], 0, "the copy stops here");
    }

    #[test]
    fn the_replay_hashes_to_the_ports_block_2_dumps() {
        let replay = Replay::new(&decode().unwrap());
        // The port's `panicend_00(8770+T).idx`, `secondreality --block 2`.
        for (t, want) in [
            (
                0,
                "28328b6efe339efd2b9d51b2316c18a0c5f60d8786f062739dc29d07bdfe9a27",
            ),
            (
                1,
                "cd9dbb47843a51deba0f8e1a4ae5096648e424bd1483cdee45691635292a163d",
            ),
            (
                2,
                "f238461b39b4b56eb9f13b36f18cf87febd1bec9627fac1ebc1e73cf7c3e8fdf",
            ),
            (
                3,
                "e1212ca0e1c638f4c00ba047954146b78782323f3595c8c8808648317b7230e1",
            ),
            (
                10,
                "b7af713096aa00769b27f32a8b582712b79716138684b312419c6622ddb18336",
            ),
            (
                13,
                "190d591b5d61bbcca15caac9609849aea8a1a88aed7afbb07c3c90de771f94aa",
            ),
            (
                19,
                "190d591b5d61bbcca15caac9609849aea8a1a88aed7afbb07c3c90de771f94aa",
            ),
            (
                20,
                "92d40abd5c6a593bb8ed78e3a266c64e753ed1e479ccf5c6830a49309a95cbd4",
            ),
            (
                40,
                "5ed5f2739f27403b9e6b3640331e3413b9138087af9f566b17ec863b34f70bfb",
            ),
            (
                60,
                "4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74",
            ),
            (
                61,
                "9d7106cabab6980fa3e0f574a5fe2de7a3f8370fd5f336fb2bdaebb48b842c06",
            ),
            (
                120,
                "9d7106cabab6980fa3e0f574a5fe2de7a3f8370fd5f336fb2bdaebb48b842c06",
            ),
            (
                500,
                "9d7106cabab6980fa3e0f574a5fe2de7a3f8370fd5f336fb2bdaebb48b842c06",
            ),
        ] {
            let f = replay.frame(t);
            let rows = if t <= 1 { 400 } else { 200 };
            assert_eq!(
                (f.width, f.height, f.indices.len()),
                (320, rows, 320 * rows)
            );
            assert_eq!(hex(&f.indices), want, "tick {t}");
        }
        assert!(replay.frame(60).indices.iter().all(|&i| i == 0));
        assert_eq!(replay.frame(-5), replay.frame(0));
    }

    /// The lit (non-zero) rows of a frame, and the lit columns of one row.
    fn lit_rows(f: &Frame) -> (usize, usize) {
        let rows: Vec<usize> = (0..f.height)
            .filter(|&y| {
                f.indices[y * f.width..(y + 1) * f.width]
                    .iter()
                    .any(|&i| i != 0)
            })
            .collect();
        (rows[0], *rows.last().unwrap())
    }

    fn lit_columns(f: &Frame, y: usize) -> Vec<usize> {
        (0..f.width)
            .filter(|&x| f.indices[y * f.width + x] != 0)
            .collect()
    }

    #[test]
    fn the_shapes_are_the_ports() {
        let replay = Replay::new(&decode().unwrap());
        let want = [
            (75, 124),
            (84, 115),
            (87, 112),
            (90, 110),
            (92, 108),
            (93, 106),
            (95, 105),
            (96, 104),
            (97, 103),
            (98, 102),
            (98, 101),
            (100, 100),
        ];
        for (t, rows) in (2..=13).zip(want) {
            assert_eq!(lit_rows(replay.frame(t)), rows, "tick {t}");
        }
        let line = lit_columns(replay.frame(13), 100);
        let mut want: Vec<usize> = (40..=276).collect();
        want.retain(|x| !(273..=275).contains(x));
        assert_eq!(line, want, "tick 13's line");
        for (t, (a, b)) in [(20, (42, 276)), (21, (45, 272)), (59, (159, 161))] {
            let line = lit_columns(replay.frame(t), 100);
            assert_eq!((line[0], *line.last().unwrap()), (a, b), "tick {t}");
            assert_eq!(lit_rows(replay.frame(t)), (100, 100), "tick {t}");
        }
    }

    #[test]
    fn the_dac_follows_the_ports() {
        let p = decode().unwrap();
        let dac = troll_dac(&p);
        let tables = fade_tables(&dac);
        let t = |a: usize| &tables[a * 768..(a + 1) * 768];
        let replay = Replay::new(&p);
        assert_eq!(replay.frame(0).dac, dac);
        let one = &replay.frame(1).dac;
        assert_eq!((entry(one, 0), entry(one, 23)), ([63; 3], [29, 35, 41]));
        assert_eq!(&one[3..], &t(3)[3..]);
        assert_eq!(&replay.frame(2).dac[..], t(20));
        for (k, a) in COLLAPSE_A.iter().enumerate() {
            let tick = 3 + k as i64;
            assert_eq!(
                &replay.frame(tick).dac[..],
                t((63 - a) as usize),
                "tick {tick}"
            );
        }
        let pulse: Vec<u8> = (61..=120).map(|k| replay.frame(k).dac[3]).collect();
        assert_eq!(
            pulse,
            [
                63, 62, 61, 59, 57, 53, 50, 46, 41, 36, 32, 27, 22, 17, 13, 10, 6, 4, 2, 1, 1, 1,
                2, 4, 6, 10, 13, 17, 22, 27, 31, 36, 41, 46, 50, 53, 57, 59, 61, 62, 63, 62, 61,
                59, 57, 53, 50, 46, 41, 36, 32, 27, 22, 17, 13, 10, 6, 4, 2, 1
            ]
        );
        for k in 61..=120 {
            let d = &replay.frame(k).dac;
            assert_eq!(entry(d, 1), [d[3]; 3], "tick {k}: entry 1 is grey");
            assert_eq!(&d[6..], &t(60)[6..], "tick {k}: the rest is fadepals[60]");
        }
        assert_eq!(entry(&replay.frame(120).dac, 0), [0, 0, 0]);
    }
}
