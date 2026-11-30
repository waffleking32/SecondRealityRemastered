//! The part's data (spec §2, §4.2): `HILLBACK.CLX`'s picture and palette,
//! `O2.SCI`'s strip and the three position lists `POS1-3.DAT`, with each
//! listed pixel's list, font column and row.
//!
//! Adapted from the port's `bins/secondreality/src/parts/mntscrl.rs`
//! (`Mntscrl::init`'s loads, `pos_list` and its checks;
//! `FOREST/READ2.PAS:59-121`).

use anyhow::{Context, ensure};
use sr_assets::poslist::PosList;

const HILLBACK_CLX: &[u8] = include_bytes!("../../../assets/FOREST/HILLBACK.CLX");
const O2_SCI: &[u8] = include_bytes!("../../../assets/FOREST/O2.SCI");
const POS: [(&str, &[u8]); 3] = [
    (
        "FOREST/POS1.DAT",
        include_bytes!("../../../assets/FOREST/POS1.DAT"),
    ),
    (
        "FOREST/POS2.DAT",
        include_bytes!("../../../assets/FOREST/POS2.DAT"),
    ),
    (
        "FOREST/POS3.DAT",
        include_bytes!("../../../assets/FOREST/POS3.DAT"),
    ),
];

/// The screen and the picture: mode 13h, 320×200.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 200;
/// The picture's 64,000 bytes, and the bound every list offset must keep.
pub const PICTURE_BYTES: usize = WIDTH * HEIGHT;

/// `O2.SCI`: 640×32, of which rows 0..30 are read (`READ2.PAS:110-117`).
pub const STRIP_WIDTH: usize = 640;
const O2_HEIGHT: usize = 32;
pub const STRIP_ROWS: usize = 31;

/// The blitter's font window: 31 rows of 237 columns
/// (`READ2.PAS:43`, `FOREST/ROUTINES.ASM:21`).
pub const FONT_COLUMNS: usize = 237;
pub const FONT_ROWS: usize = 31;
pub const FONT_LEN: usize = FONT_COLUMNS * FONT_ROWS;

/// The [`Data::pixel_map`] value of a pixel in no list.
pub const NO_LIST: u32 = u32::MAX;

/// One listed pixel: its screen offset, and the font column and row of the
/// column index `j = row·237 + col` it appears under in its file (spec §4.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListPixel {
    pub offset: u16,
    pub col: u8,
    pub row: u8,
}

/// Everything the part reads, built once.
pub struct Data {
    /// `HILLBACK`'s 64,000 indices, row-major.
    pub bg: Vec<u8>,
    /// `HILLBACK`'s palette, 6-bit.
    pub pal: [[u8; 3]; 256],
    /// `O2.SCI`'s raw values (0..7), rows 0..30, 640 a row: unbiased.
    pub strip: Vec<u8>,
    /// `POS1-3.DAT`'s pixels, list k = 0, 1, 2, in file order.
    pub lists: [Vec<ListPixel>; 3],
    /// Per screen pixel: `k << 16 | row << 8 | col`, or [`NO_LIST`].
    pub pixel_map: Vec<u32>,
}

impl std::fmt::Debug for Data {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Data")
            .field("lists", &self.lists.each_ref().map(Vec::len))
            .finish_non_exhaustive()
    }
}

impl Data {
    /// Decodes the embedded files and checks them as the port's `init` and
    /// `pos_list` do; also refuses a pixel in two lists, which the pixel map
    /// could not hold.
    pub fn new() -> anyhow::Result<Data> {
        let hillback = sr_assets::load_any(HILLBACK_CLX).context("decoding FOREST/HILLBACK.CLX")?;
        ensure!(
            (
                usize::from(hillback.width()),
                usize::from(hillback.height())
            ) == (WIDTH, HEIGHT),
            "HILLBACK.CLX is {}x{}, not {WIDTH}x{HEIGHT}",
            hillback.width(),
            hillback.height()
        );
        let pal = std::array::from_fn(|i| hillback.palette.entry(i as u8));
        let bg = hillback.pixels()[..PICTURE_BYTES].to_vec();

        let o2 = sr_assets::load_any(O2_SCI).context("decoding FOREST/O2.SCI")?;
        ensure!(
            (usize::from(o2.width()), usize::from(o2.height())) == (STRIP_WIDTH, O2_HEIGHT),
            "O2.SCI is {}x{}, not {STRIP_WIDTH}x{O2_HEIGHT}",
            o2.width(),
            o2.height()
        );
        let strip = o2.pixels()[..STRIP_WIDTH * STRIP_ROWS].to_vec();

        let mut pixel_map = vec![NO_LIST; PICTURE_BYTES];
        let mut lists: [Vec<ListPixel>; 3] = Default::default();
        for (k, (name, bytes)) in POS.iter().enumerate() {
            let list = pos_list(name, bytes)?;
            for (j, offsets) in list.columns.iter().enumerate() {
                let (row, col) = (j / FONT_COLUMNS, j % FONT_COLUMNS);
                for &offset in offsets {
                    let at = usize::from(offset);
                    ensure!(
                        pixel_map[at] == NO_LIST,
                        "{name}: offset {offset} is already in list {}",
                        pixel_map[at] >> 16
                    );
                    pixel_map[at] = (k as u32) << 16 | (row as u32) << 8 | col as u32;
                    lists[k].push(ListPixel {
                        offset,
                        col: col as u8,
                        row: row as u8,
                    });
                }
            }
        }

        Ok(Data {
            bg,
            pal,
            strip,
            lists,
            pixel_map,
        })
    }
}

/// The port's `pos_list`: parse one list, `name` as shown in errors, with
/// every offset inside the picture and exactly `237*31` columns.
fn pos_list(name: &str, bytes: &[u8]) -> anyhow::Result<PosList> {
    let list = PosList::parse(bytes).with_context(|| format!("parsing {name}"))?;
    for (column, offsets) in list.columns.iter().enumerate() {
        for &offset in offsets {
            ensure!(
                usize::from(offset) < PICTURE_BYTES,
                "{name}: column {column} holds offset {offset}, outside the \
                 {PICTURE_BYTES}-byte picture"
            );
        }
    }
    ensure!(
        list.columns.len() == FONT_LEN,
        "{name} holds {} columns; the blitter walks {FONT_LEN} (237*31, \
         FOREST/ROUTINES.ASM:21)",
        list.columns.len()
    );
    Ok(list)
}

/// Helpers for the crate's unit tests.
#[cfg(test)]
pub(crate) mod testing {
    use super::Data;
    use sha2::{Digest, Sha256};
    use std::sync::OnceLock;

    /// The decoded assets, built once.
    pub fn data() -> &'static Data {
        static DATA: OnceLock<Data> = OnceLock::new();
        DATA.get_or_init(|| Data::new().unwrap())
    }

    /// The SHA-256 of `bytes` in lower-case hex.
    pub fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::testing::hex;
    use super::*;

    #[test]
    fn the_assets_are_the_ports() {
        // Spec §2: the port's `assets/PROVENANCE.md` rows.
        let files: [(&str, &[u8], usize, &str); 5] = [
            (
                "HILLBACK.CLX",
                HILLBACK_CLX,
                64_778,
                "505186e04211e0588beb187fa03f8a34a1e339c5dba5e186e49aa16415cf3ac4",
            ),
            (
                "O2.SCI",
                O2_SCI,
                21_258,
                "81693b533a77bca4ededc840042486693920b108e1d032d46cab6f81df40386e",
            ),
            (
                "POS1.DAT",
                POS[0].1,
                25_088,
                "1ccaefce6474102a4cb2c9b094946a5daf8cd88061af3bb8f53ef2775ea4b5d7",
            ),
            (
                "POS2.DAT",
                POS[1].1,
                25_064,
                "73f6a5db6cd580352ba96ea29045149be49500e986e831a369ddda48b8be4980",
            ),
            (
                "POS3.DAT",
                POS[2].1,
                25_114,
                "6ae248adaf228f35cb39644f699d6d0f25bcbe80d14a98fe41cbe945755f3b84",
            ),
        ];
        for (name, bytes, len, sha) in files {
            assert_eq!(bytes.len(), len, "{name}");
            assert_eq!(hex(bytes), sha, "{name}");
        }

        let data = Data::new().unwrap();

        // The lists: sizes, disjoint, the largest offset, the map.
        let sizes = data.lists.each_ref().map(Vec::len);
        assert_eq!(sizes, [5_197, 5_185, 5_210]);
        let mapped = data.pixel_map.iter().filter(|&&m| m != NO_LIST).count();
        assert_eq!(mapped, 15_592, "pairwise disjoint");
        let largest = data.lists.iter().flatten().map(|p| p.offset).max();
        assert_eq!(largest, Some(63_870));
        for (k, list) in data.lists.iter().enumerate() {
            for p in list {
                assert!(usize::from(p.col) < FONT_COLUMNS && usize::from(p.row) < FONT_ROWS);
                assert_eq!(
                    data.pixel_map[usize::from(p.offset)],
                    (k as u32) << 16 | u32::from(p.row) << 8 | u32::from(p.col)
                );
            }
        }

        // The palette (spec §2).
        let pal = &data.pal;
        assert_eq!(pal[1], [2, 2, 7]);
        assert_eq!(pal[18], [34, 45, 62]);
        assert_eq!(pal[42], [6, 16, 6]);
        assert_eq!(pal[128], [0, 0, 0]);
        assert_eq!(pal[138], [22, 17, 25]);
        assert_eq!(pal[151], [57, 54, 63]);
        assert_eq!(pal[159], [62, 62, 62]);
        for e in 19..32 {
            assert_eq!(pal[e], pal[18], "entry {e}");
        }
        for e in 160..256 {
            assert_eq!(pal[e], pal[e - 128], "entry {e}");
        }

        // The picture: indices 1..126, 39,380 sky pixels.
        assert_eq!(data.bg.len(), PICTURE_BYTES);
        assert!(data.bg.iter().all(|&i| (1..=126).contains(&i)));
        assert_eq!(data.bg.iter().filter(|&&i| i < 32).count(), 39_380);

        // O2: column 0 blank in every used row, ink from column 2 to 639.
        assert_eq!(data.strip.len(), STRIP_WIDTH * STRIP_ROWS);
        let inked: Vec<usize> = (0..STRIP_WIDTH)
            .filter(|&c| (0..STRIP_ROWS).any(|r| data.strip[r * STRIP_WIDTH + c] != 0))
            .collect();
        assert!((0..STRIP_ROWS).all(|r| data.strip[r * STRIP_WIDTH] == 0));
        assert_eq!(inked.first(), Some(&2));
        assert_eq!(inked.last(), Some(&639));
        assert!(data.strip.iter().all(|&v| v <= 7));
    }

    // Adapted from the port's `an_offset_past_the_picture_is_refused_not_indexed`.
    #[test]
    fn an_offset_past_the_picture_is_refused_not_indexed() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&65_000u16.to_le_bytes());
        for _ in 1..FONT_LEN {
            bytes.extend_from_slice(&0u16.to_le_bytes());
        }
        let message = format!("{:#}", pos_list("POS.DAT", &bytes).unwrap_err());
        for part in ["POS.DAT", "column 0", "65000"] {
            assert!(message.contains(part), "{message}");
        }

        // A short file is refused by the column count.
        let short = format!("{:#}", pos_list("POS.DAT", &[0, 0]).unwrap_err());
        assert!(short.contains("holds 1 columns"), "{short}");
    }
}
