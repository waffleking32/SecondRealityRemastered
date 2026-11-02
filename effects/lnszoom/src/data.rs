//! The part's data (spec §4.1): the picture, `back`, the palette `P` with its
//! tint banks, the four lens tables, the two recorded paths and the
//! rotozoomer's textures.
//!
//! Adapted from the port's `bins/secondreality/src/parts/lnszoom.rs`
//! (`load`, `build_palette`, `build_rotpic`, `build_rotpic90`; `MAIN.C:278-368`).
//! `LENS.EXB` is decoded directly, as GLENZ's `plate::decode` does.

use std::sync::OnceLock;

const EX0: &[u8] = include_bytes!("../../../assets/LENS/LENS.EX0");
const EX1: &[u8] = include_bytes!("../../../assets/LENS/LENS.EX1");
const EX2: &[u8] = include_bytes!("../../../assets/LENS/LENS.EX2");
const EX3: &[u8] = include_bytes!("../../../assets/LENS/LENS.EX3");
const EX4: &[u8] = include_bytes!("../../../assets/LENS/LENS.EX4");
const EXB: &[u8] = include_bytes!("../../../assets/LENS/LENS.EXB");
const EXP: &[u8] = include_bytes!("../../../assets/LENS/LENS.EXP");

/// The picture's width and height (`MAIN.C:292`, mode 13h).
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 200;
/// The displayed picture: 64,000 bytes.
pub const PICTURE_BYTES: usize = WIDTH * HEIGHT;
/// The 16-bit address space the lens tables wrap in, and `back`'s size.
pub const MEMORY: usize = 65_536;
/// `MAIN.C:302`: the picture's last 1,536 bytes copied past its end.
const OVERRUN_BYTES: usize = 1536;

/// `Uh1`: the palette at 16, the pixels at 784.
const PALETTE_AT: usize = 16;
const PIXELS_AT: usize = 784;

/// `LENS.EX0`'s declared lens (`MAIN.C:303-304`).
const LENS_SIZE: (i16, i16) = (152, 116);
/// The three tint triples `MAIN.C:308-325` reads from `LENS.EX0`+4.
pub const TINTS: [[u8; 3]; 3] = [[0, 5, 15], [0, 7, 26], [0, 9, 37]];
/// The rows the tables draw: `lenshig`.
pub const LENS_ROWS: usize = 116;
/// `CALC.C:153`: the tables' data starts at 480.
const LENS_DATA_BASE: usize = 120 * 4;

/// `LENS.EXP`: a 4-byte header, `pathdata1` and `pathdata2` (`MAIN.C:296-298`).
const PATH_HEADER: usize = 4;
const PATH1_FRAMES: usize = 715;
const PATH2_FRAMES: usize = 2000;

/// Everything the part reads, built once.
pub struct Data {
    /// `LENS.EXB`'s 320×200 index pixels (indices 0–63).
    pub picture: Vec<u8>,
    /// The picture plus `MAIN.C:302`'s overrun: 65,536 bytes.
    pub back: Vec<u8>,
    /// `P`: the file's palette with entries 64–255 the three tint banks, 6-bit.
    pub palette: [[u8; 3]; 256],
    /// `LENS.EX1..4`, in the source's order.
    pub tables: [Vec<u8>; 4],
    /// `pathdata1`: the lens's `(x, y)` a frame.
    pub path1: Vec<[i16; 2]>,
    /// `pathdata2`: the rotozoomer's `(x, y, xa, ya)` a frame.
    pub path2: Vec<[i16; 4]>,
    /// The 256×256 face the rotozoomer samples.
    pub rotpic: Vec<u8>,
    /// `rotpic` turned a quarter (`MAIN.C:191-198`).
    pub rotpic90: Vec<u8>,
}

/// The data, decoded on first use.
pub fn data() -> &'static Data {
    static DATA: OnceLock<Data> = OnceLock::new();
    DATA.get_or_init(build)
}

/// A little-endian word at byte `at`.
pub(crate) fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

/// `{u16 data_offset, u16 count}` for row `y` of a lens table.
pub fn lens_row(table: &[u8], y: usize) -> (usize, usize) {
    (
        usize::from(word(table, 4 * y)),
        usize::from(word(table, 4 * y + 2)),
    )
}

fn build() -> Data {
    // `LENS.EX0`: the lens size and the tint triples.
    let size = (word(EX0, 0) as i16, word(EX0, 2) as i16);
    assert_eq!(size, LENS_SIZE, "LENS.EX0 declares the lens size");
    for (i, tint) in TINTS.iter().enumerate() {
        assert_eq!(&EX0[4 + 3 * i..7 + 3 * i], tint, "LENS.EX0 triple {i}");
    }

    // `LENS.EXB`: a 320×200 `Uh1` picture.
    assert!(EXB.starts_with(b"Uh1") && EXB.len() >= PIXELS_AT + PICTURE_BYTES);
    assert_eq!(
        (usize::from(word(EXB, 4)), usize::from(word(EXB, 6))),
        (WIDTH, HEIGHT)
    );
    let picture = EXB[PIXELS_AT..PIXELS_AT + PICTURE_BYTES].to_vec();
    let mut back = vec![0u8; MEMORY];
    back[..PICTURE_BYTES].copy_from_slice(&picture);
    back.copy_within(PICTURE_BYTES - OVERRUN_BYTES..PICTURE_BYTES, PICTURE_BYTES);

    // `MAIN.C:300-325`: the palette and its three tint banks.
    let mut palette = [[0u8; 3]; 256];
    for (i, entry) in palette.iter_mut().enumerate() {
        let at = PALETTE_AT + 3 * i;
        entry.copy_from_slice(&EXB[at..at + 3]);
    }
    for (bank, tint) in TINTS.iter().enumerate() {
        for e in 0..64 {
            palette[64 * (bank + 1) + e] =
                std::array::from_fn(|c| (palette[e][c] + tint[c]).min(63));
        }
    }

    // The lens tables: every row a blitter reads lies inside its file.
    let tables = [EX1.to_vec(), EX2.to_vec(), EX3.to_vec(), EX4.to_vec()];
    for (which, table) in tables.iter().enumerate() {
        assert!(table.len() >= 4 * LENS_ROWS);
        for y in 0..LENS_ROWS {
            let (at, count) = lens_row(table, y);
            let read = if which == 0 { count >= 4 } else { count > 0 };
            let bytes = if which == 1 || which == 2 {
                2 + 4 * count
            } else {
                2 + 2 * count
            };
            assert!(
                !read || (at >= LENS_DATA_BASE && at + bytes <= table.len()),
                "LENS.EX{}: row {y} runs outside the file",
                which + 1
            );
        }
    }

    // `LENS.EXP`: `a = *(int *)(lensexp+2)`, `pathdata1` at 4 and
    // `pathdata2` at `4 + 2a`.
    let count = usize::from(word(EXP, 2));
    assert_eq!(count, 2 * PATH1_FRAMES, "LENS.EXP's pathdata1 count");
    let path2_at = PATH_HEADER + 2 * count;
    assert!(EXP.len() >= path2_at + 8 * PATH2_FRAMES);
    let int = |at: usize| word(EXP, at) as i16;
    let path1 = (0..PATH1_FRAMES)
        .map(|f| std::array::from_fn(|i| int(PATH_HEADER + 4 * f + 2 * i)))
        .collect();
    let path2 = (0..PATH2_FRAMES)
        .map(|f| std::array::from_fn(|i| int(path2_at + 8 * f + 2 * i)))
        .collect();

    // `MAIN.C:358-368`: `rotpic[x + 256y] = back[x + 32 + 320a]`,
    // `a = y·10/11 − 18`, row 0 outside 0..199.
    let mut rotpic = vec![0u8; MEMORY];
    for y in 0..256 {
        let mut a = y as i32 * 10 / 11 - 36 / 2;
        if !(0..=199).contains(&a) {
            a = 0;
        }
        for x in 0..256 {
            rotpic[x + 256 * y] = back[x + 32 + a as usize * WIDTH];
        }
    }
    // `MAIN.C:191-198`: the quarter turn.
    let mut rotpic90 = vec![0u8; MEMORY];
    for y in 0..256 {
        for x in 0..256 {
            rotpic90[x + 256 * y] = rotpic[y + 256 * (255 - x)];
        }
    }

    Data {
        picture,
        back,
        palette,
        tables,
        path1,
        path2,
        rotpic,
        rotpic90,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_data_is_the_ports() {
        let d = data();
        // The picture: indices 0-63, 64 distinct, a black border, painted
        // inside x 47-282, y 6-189.
        assert_eq!(d.picture.len(), 64_000);
        assert!(d.picture.iter().all(|&i| i < 64));
        let mut seen = [false; 256];
        for &i in &d.picture {
            seen[usize::from(i)] = true;
        }
        assert_eq!(seen.iter().filter(|&&s| s).count(), 64);
        let at = |x: usize, y: usize| d.picture[x + 320 * y];
        assert!((0..200).all(|y| at(0, y) == 0 && at(319, y) == 0));
        assert!((0..320).all(|x| at(x, 0) == 0 && at(x, 199) == 0));
        let (mut x0, mut x1, mut y0, mut y1) = (320, 0, 200, 0);
        for y in 0..200 {
            for x in 0..320 {
                if at(x, y) != 0 {
                    (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
                }
            }
        }
        assert_eq!((x0, x1, y0, y1), (47, 282, 6, 189));

        // `back`: the picture and `MAIN.C:302`'s copy of its last 1,536 bytes.
        assert_eq!(d.back.len(), 65_536);
        assert_eq!(&d.back[..64_000], &d.picture[..]);
        assert_eq!(&d.back[64_000..], &d.picture[62_464..]);
        assert!(d.back[64_000..].iter().all(|&v| v == 0));

        // The tint banks.
        for (bank, t) in [(1, [0, 5, 15]), (2, [0, 7, 26]), (3, [0, 9, 37])] {
            for e in [0usize, 1, 63] {
                let want: [u8; 3] = std::array::from_fn(|c| (d.palette[e][c] + t[c]).min(63));
                assert_eq!(d.palette[64 * bank + e], want, "bank {bank} entry {e}");
            }
        }

        // The rows each blitter reads.
        let read: Vec<usize> = (0..4)
            .map(|which| {
                (0..LENS_ROWS)
                    .filter(|&y| {
                        let (_, count) = lens_row(&d.tables[which], y);
                        if which == 0 { count >= 4 } else { count > 0 }
                    })
                    .count()
            })
            .collect();
        assert_eq!(read, [103, 102, 43, 116]);

        // The paths.
        assert_eq!(d.path1.len(), 715);
        assert_eq!(d.path2.len(), 2000);
        assert_eq!(d.path1[0], [65, -50]);
        assert_eq!(d.path1[714], [131, 429]);
        assert_eq!(d.path2[0], [-30, 3, 0, 2047]);
        assert_eq!(d.path2[552], [-42, -66, -230, 1000]);
        assert_eq!(d.path2[1999], [706, -562, -11197, 9022]);

        // `rotpic` and `rotpic90`.
        assert_eq!(d.rotpic.len(), 65_536);
        assert_eq!(d.rotpic90.len(), 65_536);
        assert!(d.rotpic[..20 * 256].iter().all(|&v| v == 0));
        assert!(d.rotpic[240 * 256..].iter().all(|&v| v == 0));
        for y in 0..256 {
            for x in 0..256 {
                assert_eq!(d.rotpic90[x + 256 * y], d.rotpic[y + 256 * (255 - x)]);
            }
        }
    }
}
