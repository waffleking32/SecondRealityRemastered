//! Classic: the original's picture in closed form (spec §4.3). The index at
//! any pixel and whole tick, without replaying the blitter, and the palette
//! the port uploads at that tick. The port oracle: [`index_frame`] hashes to
//! the port's `.idx` dumps.
//!
//! Adapted from the port's `bins/secondreality/src/parts/mntscrl.rs`
//! (`scr`, `apply_bias`, `ramp`, `black_bands`, the phase machine and
//! `SCP_MAX`; `FOREST/READ2.PAS:56-224`), solved for the tick.

use crate::data::{Data, FONT_ROWS, NO_LIST, PICTURE_BYTES, STRIP_ROWS, STRIP_WIDTH};

/// The first tick of the scroll: `scr(0)` blits list 0 (spec §3).
pub const SCROLL_TICK: i64 = 136;
/// The first upload of the band's ramp, at step 0.
pub const RAMP_TICK: i64 = 137;
/// The ramp's last step: the source's last-upload shortfall (`bugs.md` §15.3).
pub const RAMP_CAP: i64 = 62;
/// The cue's tick: the fade-out's first upload, every entry at its target.
pub const FADE_OUT_TICK: i64 = 1979;
/// The last tick: black.
pub const LAST_TICK: i64 = 2043;
/// `READ2.PAS:150`: strip column 0 sits at font column 104.
pub const FONT_OFFSET: i64 = 104;
/// `scp`'s release bound (D24).
pub const SCP_MAX: i64 = 640;
/// `apply_bias`'s +128 on non-zero bytes.
const BIAS: u8 = 128;

/// S(row, col): the biased strip byte, 0 if the byte is 0, else byte + 128.
/// Column 640 is the next row's column 0 (blank); for row 30 it is the
/// buffer's extra byte, 0.
pub fn biased(strip: &[u8], row: usize, col: usize) -> u8 {
    assert!(row < STRIP_ROWS && col <= STRIP_WIDTH, "({col}, {row})");
    if col == STRIP_WIDTH {
        return if row + 1 < STRIP_ROWS {
            biased(strip, row + 1, 0)
        } else {
            0
        };
    }
    match strip[row * STRIP_WIDTH + col] {
        0 => 0,
        v => v.wrapping_add(BIAS),
    }
}

/// The value list `k`'s pixel at font column `col`, row `row` adds to the
/// background at tick `tick`, or `None` while the list is not yet blitted.
pub fn letter(data: &Data, k: usize, col: usize, row: usize, tick: i64) -> Option<u8> {
    debug_assert!(row < FONT_ROWS);
    let n = tick.clamp(0, LAST_TICK) - SCROLL_TICK;
    let k = k as i64;
    if n < k {
        return None;
    }
    let jj = col as i64 + (n - k).div_euclid(3);
    Some(if jj < FONT_OFFSET {
        0
    } else {
        biased(&data.strip, row, (jj - FONT_OFFSET).min(SCP_MAX) as usize)
    })
}

/// The 320×200 index frame at whole tick `tick` (clamped to [0, 2043]).
pub fn index_frame(data: &Data, tick: i64) -> Vec<u8> {
    let mut frame = data.bg.clone();
    for (at, &m) in data.pixel_map.iter().enumerate().take(PICTURE_BYTES) {
        if m == NO_LIST {
            continue;
        }
        let (k, row, col) = (
            (m >> 16) as usize,
            (m >> 8 & 0xff) as usize,
            (m & 0xff) as usize,
        );
        if let Some(f) = letter(data, k, col, row, tick) {
            frame[at] = data.bg[at].wrapping_add(f);
        }
    }
    frame
}

/// Whether `entry` is in a forced-black band: 0..31 or 128..159.
pub fn in_band(entry: usize) -> bool {
    entry < 32 || (128..160).contains(&entry)
}

/// The 6-bit palette the port shows at whole tick `tick` (clamped to
/// [0, 2043]).
pub fn palette(data: &Data, tick: i64) -> [[u8; 3]; 256] {
    let t = tick.clamp(0, LAST_TICK);
    std::array::from_fn(|e| {
        let target = data.pal[e];
        if t >= FADE_OUT_TICK {
            // Every channel one step down a tick from its full target.
            return target.map(|c| c.saturating_sub((t - FADE_OUT_TICK) as u8));
        }
        let level = if t <= 1 {
            0
        } else if in_band(e) {
            if t < RAMP_TICK {
                0
            } else {
                ((t - RAMP_TICK) / 2).min(RAMP_CAP)
            }
        } else {
            t - 1
        };
        target.map(|c| c.min(level.min(63) as u8))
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

    /// SHA-256 of the port's `--part mntscrl` `.idx` dumps (spec §4.3),
    /// re-measured from a fresh dump of all 2,044 frames on 2026-11-02.
    const BACKGROUND: &str = "7be5af378a454a4d715e88bd5db721ef38e325c7060d618febaaaeb20a0ca5da";
    const PORT_IDX: [(i64, &str); 14] = [
        (0, BACKGROUND),
        (1, BACKGROUND),
        (64, BACKGROUND),
        (135, BACKGROUND),
        (
            136,
            "49e87921435ab14dfdfd3dd6221ecbca7da2f0bd4a739da58efb1c91c21e1c51",
        ),
        (
            137,
            "686bc3e6f2257ee070c1dc2ec4bc57a2fdf75b3054f9793ad31260965da263cc",
        ),
        (
            138,
            "275921346f1d0b185da860b7eab3ca0663e08d71b18d3ef2d14867d884f00db4",
        ),
        (
            139,
            "e483793575bbd1bae40add232e9dbf4464a081433878e55879a1bfcb66225168",
        ),
        (
            262,
            "9684f985220b4106508f3f40f9cc3db5995171d870f855e18cdd58a3e9a782fb",
        ),
        (
            500,
            "0568d35b835556231b5b07ffac9c4195d02036ed4d7c5fade31a2d1900e736a3",
        ),
        (
            1000,
            "e433961632550f26110d62b0a763c682f036ae3798319a4270126b01ccf0023e",
        ),
        (
            1881,
            "042a0550607a8d13b58ecf7dd39e41abae5ee2ed3253f96d42ef16170c4a54fd",
        ),
        (
            1979,
            "3b295d5f42c44c8d7c220cd8e8464fbd91b07cca2b171ef14de1cebad80b3838",
        ),
        (
            2043,
            "34df4bb7eca3b8ba7e8764f066d62cc7dace8818393e98144acf3987c5b91d99",
        ),
    ];

    #[test]
    fn classic_frames_hash_to_the_ports() {
        let data = data();
        assert_eq!(hex(&data.bg), BACKGROUND);
        for (tick, sha) in PORT_IDX {
            assert_eq!(hex(&index_frame(data, tick)), sha, "tick {tick}");
        }
        // Out of range clamps.
        assert_eq!(index_frame(data, -5), index_frame(data, 0));
        assert_eq!(hex(&index_frame(data, 2100)), PORT_IDX[13].1);
    }

    #[test]
    fn classic_palette_steps_as_the_port() {
        let data = data();
        let at = |t: i64, e: usize| palette(data, t)[e];

        // Entry 42, a leaf colour, fading in.
        assert_eq!(at(2, 42), [1, 1, 1]);
        assert_eq!(at(12, 42), [6, 11, 6]);
        assert_eq!(at(25, 42), [6, 16, 6]);

        // Entry 151, in the lettering ramp.
        assert_eq!(at(139, 151), [1, 1, 1]);
        assert_eq!(at(200, 151), [31, 31, 31]);
        assert_eq!(at(261, 151), [57, 54, 62]);
        assert_eq!(at(262, 151), [57, 54, 62]);
        assert_eq!(at(1978, 151), [57, 54, 62]);
        assert_eq!(at(1979, 151), [57, 54, 63]);
        assert_eq!(at(1980, 151), [56, 53, 62]);
        assert_eq!(at(2010, 151), [26, 23, 32]);
        assert_eq!(at(262, 18), [34, 45, 62]);

        // Black at 0, 1 and 2043, and clamped outside.
        for t in [-3, 0, 1, 2043, 2100] {
            assert_eq!(palette(data, t), [[0; 3]; 256], "tick {t}");
        }

        // 64: every non-band entry at its target, the band black; the band
        // still black at 136 and 137 (step 0).
        for t in [64, 135, 136, 137] {
            for (e, (got, target)) in palette(data, t).iter().zip(&data.pal).enumerate() {
                let want = if in_band(e) { [0; 3] } else { *target };
                assert_eq!(*got, want, "tick {t} entry {e}");
            }
        }
    }

    #[test]
    fn the_strip_end_is_blank() {
        let strip = &data().strip;
        for r in 0..STRIP_ROWS {
            assert_eq!(biased(strip, r, 640), 0, "row {r}");
        }
        // The bias wraps as the source's `inc` does on a non-zero byte, and
        // the strip's 0..7 become 0 or 129..135.
        for r in 0..STRIP_ROWS {
            for c in 0..STRIP_WIDTH {
                let b = biased(strip, r, c);
                assert!(b == 0 || (129..=135).contains(&b), "({c}, {r}) = {b}");
            }
        }
    }

    #[test]
    fn a_list_shows_the_background_until_its_first_blit() {
        let data = data();
        // At 136 only list 0 has been blitted; at 137 lists 0 and 1.
        for (tick, blitted) in [(135, 0), (136, 1), (137, 2), (138, 3)] {
            for k in 0..3 {
                assert_eq!(letter(data, k, 200, 0, tick).is_some(), k < blitted);
            }
        }
    }
}
