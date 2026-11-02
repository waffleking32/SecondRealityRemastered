//! The port's tables: the RNG, the projection's `muldiv` tables, the depth
//! bands, the text strip and the fade palette. Adapted from the port's
//! `bins/secondreality/src/parts/ddstars.rs` (`Lcg`, `muldiv_tables`,
//! `star_planes`, `fade_palette`, the text loading in `init`).

use std::sync::OnceLock;

/// `STARS.ASM:33-42`'s `random`: a 32-bit LCG from seed 0 (`:32`) whose
/// return is the `mul`'s `dx`, bits 32-47 of the product, not the new seed's
/// high word (the add does not carry into `edx`).
pub struct Lcg {
    seed: u32,
}

impl Lcg {
    const MULTIPLIER: u32 = 0x0003_43FD;
    const INCREMENT: u32 = 0x0026_9EC3;

    pub fn new() -> Lcg {
        Lcg { seed: 0 }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> u16 {
        let product = u64::from(Self::MULTIPLIER) * u64::from(self.seed);
        self.seed = (product as u32).wrapping_add(Self::INCREMENT);
        (product >> 32) as u16
    }
}

impl Default for Lcg {
    fn default() -> Lcg {
        Lcg::new()
    }
}

/// `STARS.ASM:141-161`: the two 256-entry tables, `[y, x]`, built once:
/// `((n << 16) / (150 + 4z)) >> 1` with `n` 108 for y and 144 for x.
pub fn muldiv() -> &'static [[u16; 256]; 2] {
    static TABLES: OnceLock<[[u16; 256]; 2]> = OnceLock::new();
    TABLES.get_or_init(|| {
        [108u32, 144].map(|numerator| {
            std::array::from_fn(|z| (((numerator << 16) / (150 + 4 * z as u32)) >> 1) as u16)
        })
    })
}

/// The z bands `STARS.ASM:317-327` select, as the index they set: 1 (plane
/// 0) for `z >= 180`, 2 (plane 1) for `110 <= z < 180`, 3 (both) below.
pub fn planes(z: u8) -> u8 {
    if z >= 180 {
        1
    } else if z >= 110 {
        2
    } else {
        3
    }
}

/// `_textpic`, linked from `DDSTARS/TEXTS.16`: a 64-byte header, then 200
/// rows of 80 bytes (plane 0's 40, then plane 1's 40).
pub const TEXTS_16: &[u8] = include_bytes!("../../../assets/DDSTARS/TEXTS.16");

const TEXT_HEADER: usize = 0x40;
const TEXT_ROWS: usize = 200;
const TEXT_ROW_BYTES: usize = 80;
const PLANE_ROW_BYTES: usize = 40;

/// The strip's two 1bpp planes, 40 bytes a row, 200 rows: what `risetext`
/// copies (bit 7 of a byte is the leftmost pixel).
pub fn text_planes() -> [Vec<u8>; 2] {
    let mut planes = [
        Vec::with_capacity(PLANE_ROW_BYTES * TEXT_ROWS),
        Vec::with_capacity(PLANE_ROW_BYTES * TEXT_ROWS),
    ];
    for row in 0..TEXT_ROWS {
        let at = TEXT_HEADER + row * TEXT_ROW_BYTES;
        planes[0].extend_from_slice(&TEXTS_16[at..at + PLANE_ROW_BYTES]);
        planes[1].extend_from_slice(&TEXTS_16[at + PLANE_ROW_BYTES..at + TEXT_ROW_BYTES]);
    }
    planes
}

/// `STARS.ASM:559-648`: the eight entries the fade writes, 6-bit, at `b`.
/// Entries 1-3 are the scaled colours (`(c * b) >> 8`, truncating); 0 and 4
/// are black; 5-7 are fixed.
pub fn palette(b: u8) -> [[u8; 3]; 8] {
    let scaled = |c: [u32; 3]| c.map(|c| ((c * u32::from(b)) >> 8) as u8);
    [
        [0, 0, 0],
        // `25*70/100`, `31*70/100`, `38*70/100` = 17, 21, 26.
        scaled(STAR_COLOURS[0]),
        // `45*56/100`, `58*56/100`, `69*56/100` = 25, 32, 38.
        scaled(STAR_COLOURS[1]),
        // `67*64/100`, `84*64/100`, `99*64/100` = 42, 53, 63.
        scaled(STAR_COLOURS[2]),
        [0, 0, 0],
        TEXT_COLOURS[0],
        TEXT_COLOURS[1],
        TEXT_COLOURS[2],
    ]
}

/// Entries 1-3 before the fade's scaling.
pub const STAR_COLOURS: [[u32; 3]; 3] = [[17, 21, 26], [25, 32, 38], [42, 53, 63]];
/// Entries 5-7, never faded.
pub const TEXT_COLOURS: [[u8; 3]; 3] = [[10, 20, 35], [20, 30, 45], [30, 40, 60]];

/// The fade's `b` on tick `tick`: `starpalfade` is `tick + 1` and the shift
/// `8 * starpalfade` saturates at 255; from tick 33 on the fade stops with
/// the DAC at 255.
pub fn fade_b(tick: i64) -> u8 {
    (8 * (tick.max(0) + 1)).min(255) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stars::{Lives, z0};

    #[test]
    fn the_rng_and_table_are_the_ports() {
        // Port test `the_rng_is_the_originals_lcg_and_its_first_values_are_the_sequence`.
        let mut rng = Lcg::new();
        let first: Vec<u16> = (0..12).map(|_| rng.next()).collect();
        assert_eq!(
            first,
            [
                0, 126, 25208, 45290, 7958, 4852, 38525, 27318, 39895, 10061, 34431, 60585
            ]
        );
        // Life 0 of every slot is the initial table.
        let lives = Lives::replay(-101);
        assert_eq!(lives.offset.len(), 1025);
        assert_eq!(lives.xy.len(), 1024);
        let head: Vec<(u8, i16, i16)> = (0..4)
            .map(|i| {
                let [x, y] = lives.xy[lives.offset[i] as usize];
                (z0(i), x, y)
            })
            .collect();
        assert_eq!(
            head,
            [
                (255, -512, -386),
                (254, 120, -278),
                (253, 278, 244),
                (252, 125, 182)
            ]
        );
    }

    #[test]
    fn the_projection_tables_are_the_ports() {
        let [y, x] = muldiv();
        assert_eq!(
            [y[0], y[1], y[109], y[110], y[179], y[180], y[255]],
            [23592, 22980, 6039, 5998, 4086, 4067, 3024]
        );
        assert_eq!([x[0], x[110], x[255]], [31457, 7997, 4032]);
        assert_eq!(
            [planes(180), planes(179), planes(110), planes(109)],
            [1, 2, 2, 3]
        );
        assert_eq!([planes(255), planes(0)], [1, 3]);
    }

    #[test]
    fn the_palette_fades_like_the_port() {
        // Port test `the_palette_fade_is_the_sources_thirty_three_ticks`.
        assert_eq!(fade_b(0), 8);
        assert_eq!(palette(fade_b(0))[1], [0, 0, 0], "17*8 >> 8 = 0");
        assert_eq!([fade_b(31), fade_b(32), fade_b(33)], [255, 255, 255]);
        assert_eq!(fade_b(30), 248);
        assert_eq!(fade_b(9000), 255);
        assert_eq!(palette(fade_b(31))[1], [16, 20, 25]);
        assert_eq!(palette(fade_b(31))[3], [41, 52, 62]);
        assert_eq!(palette(fade_b(33))[2], [24, 31, 37]);
        let last = palette(255);
        assert_eq!(
            [last[1], last[2], last[3]],
            [[16, 20, 25], [24, 31, 37], [41, 52, 62]]
        );
        for b in 0..=255u8 {
            let p = palette(b);
            assert_eq!([p[0], p[4]], [[0, 0, 0]; 2]);
            assert_eq!(
                [p[5], p[6], p[7]],
                [[10, 20, 35], [20, 30, 45], [30, 40, 60]]
            );
        }
    }

    #[test]
    fn the_text_strip_is_read_as_its_two_planes() {
        // Port test `the_text_strip_is_read_as_its_two_planes`.
        assert_eq!(TEXTS_16.len(), 16064);
        assert_eq!(&TEXTS_16[..2], &[0xFC, 0xFC]);
        let [p0, p1] = text_planes();
        assert_eq!((p0.len(), p1.len()), (8000, 8000));
        assert_eq!(&p0[..40], &TEXTS_16[64..104]);
        assert_eq!(&p0[40..80], &TEXTS_16[144..184], "row 1's plane 0");
        assert_eq!(&p1[..40], &TEXTS_16[104..144]);
        let ink = |row: usize, both: bool| -> u32 {
            (0..40)
                .map(|b| {
                    let at = row * 40 + b;
                    (p0[at] | if both { p1[at] } else { 0 }).count_ones()
                })
                .sum()
        };
        assert_eq!(
            [ink(10, false), ink(11, false), ink(14, false)],
            [0, 12, 81]
        );
        assert_eq!([ink(10, true), ink(11, true)], [0, 21]);
    }
}
