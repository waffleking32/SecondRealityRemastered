//! Classic: the original's picture in closed form (spec §4.2–4.3). The index
//! at any pixel and whole tick, without replaying the blitter or the window's
//! shifts, and the palette the port shows at that tick. The port oracle:
//! [`index_frame`] hashes to the port's `.idx` dumps.
//!
//! Adapted from the port's `bins/secondreality/src/parts/rayscrl.rs`
//! (`scr`, `shift_and_fill`, `ramp`, the phase machine, `GATE_CONFIRM_TICKS`
//! and `SCP_MAX`; `WATER/DEMO.PAS:98-189`), solved for the tick.

use crate::data::{Data, MAP_STRIDE, NO_LIST, STRIP_WIDTH, WINDOW_COLUMNS};

/// The first tick of the picture: the init gate's seven confirming polls
/// (0–6) are black, and tick 7 blits `BKG.CLX` under a black palette.
pub const BLIT_TICK: i64 = 7;
/// The first fade-in upload: iteration y = 1 (`DEMO.PAS:120-126`).
pub const FADE_IN_TICK: i64 = 9;
/// The last fade-in upload: iteration y = 125, step k = 62.
pub const FADE_IN_LAST: i64 = 133;
/// The main loop's first draw, map 0 (spec §3).
pub const SCROLL_TICK: i64 = 654;
/// The fade-out's first upload, i = 0 (spec §3).
pub const FADE_OUT_TICK: i64 = 1988;
/// The last tick: every entry black. Later ticks hold it.
pub const LAST_TICK: i64 = 2052;
/// `DEMO.PAS:185` `if scp < 390 then inc(scp)`.
pub const SCP_MAX: i64 = 390;
/// The window column that takes the refill, one shift after it lands in
/// the next band's column 0: `j = N − (WINDOW_COLUMNS + 1) + col`.
const REFILL_LAG: i64 = WINDOW_COLUMNS as i64 + 1;

/// The window's byte at band `band`, column `col` after `n` shifts (spec
/// §4.2): 0 before the refill reaches it, else the strip's column
/// `min(n − 159 + col, 390)`.
pub fn texel(font: &[u8], band: usize, col: usize, n: i64) -> u8 {
    debug_assert!(col < WINDOW_COLUMNS);
    let j = n - REFILL_LAG + col as i64;
    if j < 0 {
        0
    } else {
        font[band * STRIP_WIDTH + j.min(SCP_MAX) as usize]
    }
}

/// The 320×200 index frame at whole tick `tick` (clamped to [0, 2052]).
pub fn index_frame(data: &Data, tick: i64) -> Vec<u8> {
    let t = tick.clamp(0, LAST_TICK);
    if t < BLIT_TICK {
        return vec![0; data.bg.len()];
    }
    let mut frame = data.bg.clone();
    for (at, &p) in data.pixel_map.iter().enumerate() {
        if p == NO_LIST {
            continue;
        }
        let m = i64::from(p / MAP_STRIDE);
        let i = usize::from(p % MAP_STRIDE);
        let since = t - SCROLL_TICK - m;
        if since < 0 {
            continue;
        }
        let v = texel(
            &data.font,
            i / WINDOW_COLUMNS,
            i % WINDOW_COLUMNS,
            since.div_euclid(3),
        );
        if v != 0 {
            frame[at] = v;
        }
    }
    frame
}

/// The 6-bit palette the port shows at whole tick `tick` (clamped to
/// [0, 2052]), from `MIEKKA.SCI`'s palette (spec §4.3).
pub fn palette(data: &Data, tick: i64) -> [[u8; 3]; 256] {
    let t = tick.clamp(0, LAST_TICK);
    std::array::from_fn(|e| {
        let [r, g, b] = data.pal[e];
        // Every red but entry 0's is stepped once more, by the previous
        // entry's `pf := 0 to 3` loop, before its upload (`bugs.md` §19.2).
        let lead = u8::from(e != 0);
        if t < FADE_IN_TICK {
            // Ticks 0–8 upload nothing but black.
            [0; 3]
        } else if t <= FADE_IN_LAST {
            // Iteration y = t − 8 uploads on odd y, step k.
            let k = ((t - FADE_IN_TICK) / 2) as u8;
            [r.min(2 * k + lead), g.min(k), b.min(k)]
        } else if t < FADE_OUT_TICK {
            // The last upload is step 62 (`bugs.md` §19.3).
            [r, g.min(62), b.min(62)]
        } else {
            // From the stepped array, so the blue-63 entries show 63 and
            // every red is one lower on the first upload (`bugs.md` §19.4).
            let i = (t - FADE_OUT_TICK) as u8;
            [
                r.saturating_sub(lead + 2 * i),
                g.saturating_sub(i),
                b.saturating_sub(i),
            ]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::sync::OnceLock;

    fn data() -> &'static Data {
        static DATA: OnceLock<Data> = OnceLock::new();
        DATA.get_or_init(|| Data::new().unwrap())
    }

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// SHA-256 of the port's `--part rayscrl` `.idx` dumps (spec §4.2),
    /// re-measured from a fresh dump of frames 0..=2060 on 2026-11-02.
    const BLACK: &str = "4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74";
    const PICTURE: &str = "afda560cbf29fce267ec3e29e949bb4deeb47ea4a81e57992354d916ff03e660";
    const LAST: &str = "ca68d8b1b0edb70ad056b1b7198cc2baa14d55bddc6c5d40ed90cd40d508c65e";
    const PORT_IDX: [(i64, &str); 19] = [
        (0, BLACK),
        (6, BLACK),
        (7, PICTURE),
        (8, PICTURE),
        (500, PICTURE),
        (653, PICTURE),
        (678, PICTURE),
        (
            679,
            "850d317cd6af56f34c1ee172b59aa4e71eaa3c99d7cf1db99ebd8f15b61abd35",
        ),
        (
            680,
            "06ed93cd2bc8510d60d1a590fe4416f7527f6703c345210d3f45f7424e463e4c",
        ),
        (
            700,
            "dfa210b8edd990dde5b9f86c7c2d43894f424245cc0e19b2fc26bcaddbcb4392",
        ),
        (
            1000,
            "9c997320e71c36f3952724b29ba524a7ecc84c384053126dd3f71a59efeb5b66",
        ),
        (
            1038,
            "c8bacf94d72777bbff767333b0484fd16b228ea0451523dae3f8d35cb5003f52",
        ),
        (
            1200,
            "5834f5d076e9acc72ba9a4552817bce357ff2dc05b0af4917c96687c16986916",
        ),
        (
            1538,
            "7e2c16287204e47aa20356738e63ad36c9c4d42dfc542a2fbc7329e97453580d",
        ),
        (
            1900,
            "e19a392fe87e82dc7b9e59b8507fdac0536bcfaf215949eba765abc3b5be56bf",
        ),
        (
            1988,
            "4c1c7a1ed258959693d865bbfebac3e5d9eb1d846bee62ba29ad7669a71a76f7",
        ),
        (
            2000,
            "c03041bb3c850241fe28bcc6666c5a8349451dddef3c7b74dc8e253a8b41822d",
        ),
        (2052, LAST),
        // After the part's end its last frame holds.
        (3000, LAST),
    ];

    #[test]
    fn classic_frames_hash_to_the_ports() {
        let data = data();
        assert_eq!(hex(&data.bg), PICTURE);
        for (tick, sha) in PORT_IDX {
            assert_eq!(hex(&index_frame(data, tick)), sha, "tick {tick}");
        }
        // Before 0 as 0.
        assert_eq!(hex(&index_frame(data, -5)), BLACK);
        // 679's first ink is one pixel.
        let diff = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(x, y)| x != y).count();
        assert_eq!(diff(&index_frame(data, 679), &data.bg), 1);
    }

    #[test]
    fn classic_palette_steps_as_the_port() {
        let data = data();
        let at = |t: i64, e: usize| palette(data, t)[e];

        // Spec §4.3's examples.
        assert_eq!(at(9, 39), [1, 0, 0]);
        assert_eq!(at(37, 39), [29, 14, 14]);
        assert_eq!(at(133, 39), [53, 53, 62]);
        assert_eq!(at(500, 39), [53, 53, 62]);
        assert_eq!(at(1988, 39), [52, 53, 63]);
        assert_eq!(at(2000, 39), [28, 41, 51]);
        assert_eq!(at(37, 200), [29, 14, 5]);
        assert_eq!(at(133, 200), [55, 40, 5]);
        assert_eq!(at(1988, 200), [54, 40, 5]);
        assert_eq!(at(2000, 200), [30, 28, 0]);

        // The green-63 entries show 62 through the hold, and the blue-63
        // ones 62 until the fade-out's first upload shows 63.
        for t in [134, 1987] {
            assert_eq!(at(t, 192)[1], 62, "tick {t}");
            assert_eq!(at(t, 232)[1], 62, "tick {t}");
            assert_eq!(at(t, 39)[2], 62, "tick {t}");
        }
        assert_eq!(at(1988, 39)[2], 63);
        assert_eq!(at(1988, 192)[1], 63);

        // Odd ticks upload, even ones hold.
        assert_eq!(palette(data, 10), palette(data, 9));
        assert_eq!(palette(data, 38), palette(data, 37));
        assert_ne!(palette(data, 39), palette(data, 38));

        // Black at 0, 7, 8, 2052, and clamped outside.
        for t in [-3, 0, 7, 8, 2052, 2100] {
            assert_eq!(palette(data, t), [[0; 3]; 256], "tick {t}");
        }
    }

    #[test]
    fn the_window_fills_from_its_right_edge() {
        let font = &data().font;
        // Nothing until the first refill reaches a column: column 157 after
        // two shifts, column 0 after 159.
        assert_eq!(texel(font, 5, 157, 1), 0);
        assert_eq!(texel(font, 5, 157, 2), font[5 * STRIP_WIDTH]);
        assert_eq!(texel(font, 5, 0, 159), font[5 * STRIP_WIDTH]);
        // The `scp < 390` stop: the window freezes at column 390, blank.
        for band in 0..crate::data::BANDS {
            assert_eq!(texel(font, band, 100, 10_000), 0);
            assert_eq!(font[band * STRIP_WIDTH + 390], 0);
        }
    }
}
