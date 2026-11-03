//! The part's data (spec §2): `BKG.CLX`'s picture, `MIEKKA.SCI`'s palette
//! and strip, and the three position lists `WAT1-3.DAT`, with each listed
//! pixel's map, band and window column.
//!
//! Adapted from the port's `bins/secondreality/src/parts/rayscrl.rs`
//! (`Rayscrl::init`'s loads, `pos_list` and its checks;
//! `WATER/DEMO.PAS:107-116`, `WATER/ROUTINES.ASM:12-40`).

use anyhow::{Context, ensure};
use sr_assets::poslist::PosList;

const BKG_CLX: &[u8] = include_bytes!("../../../assets/WATER/BKG.CLX");
const MIEKKA_SCI: &[u8] = include_bytes!("../../../assets/WATER/MIEKKA.SCI");
const WAT: [(&str, &[u8]); 3] = [
    (
        "WATER/WAT1.DAT",
        include_bytes!("../../../assets/WATER/WAT1.DAT"),
    ),
    (
        "WATER/WAT2.DAT",
        include_bytes!("../../../assets/WATER/WAT2.DAT"),
    ),
    (
        "WATER/WAT3.DAT",
        include_bytes!("../../../assets/WATER/WAT3.DAT"),
    ),
];

/// The screen and the picture: mode 13h, 320×200.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 200;
/// The picture's 64,000 bytes, and the bound every list offset must keep.
pub const PICTURE_BYTES: usize = WIDTH * HEIGHT;

/// `MIEKKA.SCI`: it declares 400×250 and carries 35 rows (`DEMO.PAS:108`).
pub const STRIP_WIDTH: usize = 400;
const MIEKKA_ROWS: usize = 35;
/// `DEMO.PAS:109` `move(...,font,400*34)`: the rows the part loads.
pub const STRIP_ROWS: usize = 34;
pub const FONT_LEN: usize = STRIP_WIDTH * STRIP_ROWS;

/// The blitter's window: 34 bands of 158 columns (`ROUTINES.ASM:21`
/// `mov dx,158*34`).
pub const WINDOW_COLUMNS: usize = 158;
pub const BANDS: usize = 34;
pub const LIST_COLUMNS: usize = WINDOW_COLUMNS * BANDS;

/// [`Data::pixel_map`]'s stride between maps, and its value for a pixel in
/// no list.
pub const MAP_STRIDE: u16 = 8192;
pub const NO_LIST: u16 = 0xFFFF;

/// One listed pixel: its screen offset, and the band and window column of
/// the list column `i = band·158 + col` it appears under (spec §2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListPixel {
    pub offset: u16,
    pub band: u8,
    pub col: u8,
}

/// Everything the part reads, built once.
#[derive(Clone)]
pub struct Data {
    /// `BKG.CLX`'s 64,000 indices, row-major (its own palette is unused).
    pub bg: Vec<u8>,
    /// `MIEKKA.SCI`'s palette, 6-bit: the part's palette for everything.
    pub pal: [[u8; 3]; 256],
    /// `MIEKKA.SCI`'s first 34 rows, 400 a row: the strip.
    pub font: Vec<u8>,
    /// `WAT1-3.DAT`'s pixels, map m = 0, 1, 2, in file order.
    pub lists: [Vec<ListPixel>; 3],
    /// Per screen pixel: `m·8192 + band·158 + col`, or [`NO_LIST`].
    pub pixel_map: Vec<u16>,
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
        let miekka = sr_assets::load_any(MIEKKA_SCI).context("decoding WATER/MIEKKA.SCI")?;
        ensure!(
            (usize::from(miekka.width()), usize::from(miekka.height()))
                == (STRIP_WIDTH, MIEKKA_ROWS),
            "MIEKKA.SCI is {}x{}; the part reads {STRIP_WIDTH}x{MIEKKA_ROWS}",
            miekka.width(),
            miekka.height()
        );
        let pal = std::array::from_fn(|i| miekka.palette.entry(i as u8));
        let font = miekka.pixels()[..FONT_LEN].to_vec();

        let bkg = sr_assets::load_any(BKG_CLX).context("decoding WATER/BKG.CLX")?;
        ensure!(
            (usize::from(bkg.width()), usize::from(bkg.height())) == (WIDTH, HEIGHT),
            "BKG.CLX is {}x{}; the part reads {WIDTH}x{HEIGHT}",
            bkg.width(),
            bkg.height()
        );
        let bg = bkg.pixels()[..PICTURE_BYTES].to_vec();

        let mut pixel_map = vec![NO_LIST; PICTURE_BYTES];
        let mut lists: [Vec<ListPixel>; 3] = Default::default();
        for (m, (name, bytes)) in WAT.iter().enumerate() {
            let list = pos_list(name, bytes)?;
            for (i, offsets) in list.columns.iter().enumerate() {
                let (band, col) = (i / WINDOW_COLUMNS, i % WINDOW_COLUMNS);
                for &offset in offsets {
                    let at = usize::from(offset);
                    ensure!(
                        pixel_map[at] == NO_LIST,
                        "{name}: offset {offset} is already in map {}",
                        pixel_map[at] / MAP_STRIDE
                    );
                    pixel_map[at] = m as u16 * MAP_STRIDE + i as u16;
                    lists[m].push(ListPixel {
                        offset,
                        band: band as u8,
                        col: col as u8,
                    });
                }
            }
        }

        Ok(Data {
            bg,
            pal,
            font,
            lists,
            pixel_map,
        })
    }
}

/// The port's `pos_list`: parse one list, `name` as shown in errors, with
/// every offset inside the picture and exactly `158*34` columns.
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
        list.columns.len() == LIST_COLUMNS,
        "{name} holds {} columns; the blitter walks {LIST_COLUMNS} (158*34, \
         WATER/ROUTINES.ASM:21)",
        list.columns.len()
    );
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The runs `first..=last` of the `true` positions of `flags`.
    fn runs(flags: impl IntoIterator<Item = bool>) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for (i, f) in flags.into_iter().enumerate() {
            match out.last_mut() {
                Some((_, last)) if f && *last + 1 == i => *last = i,
                _ if f => out.push((i, i)),
                _ => {}
            }
        }
        out
    }

    #[test]
    fn the_assets_are_the_ports() {
        // Spec §2: the port's `assets/WATER/` files.
        let files: [(&str, &[u8], usize, &str); 5] = [
            (
                "BKG.CLX",
                BKG_CLX,
                64_778,
                "d911d7f64d5dc5bc412e172177bcfe77fa2d2a03961a1cded774387cdc9523e3",
            ),
            (
                "MIEKKA.SCI",
                MIEKKA_SCI,
                14_778,
                "3c98ad931328605c9009c4b078b7b29e74575f9a8bbcea0446d4009dcf4a48a2",
            ),
            (
                "WAT1.DAT",
                WAT[0].1,
                23_096,
                "4a454f4e529fe1617c1b6cafcd0b7852f198eb870e37f52da510f2dc5201e800",
            ),
            (
                "WAT2.DAT",
                WAT[1].1,
                23_034,
                "dc513b4f06d2876a28963f4d1e8b1c509d4fff1c65b28460f031d1ce6210f3e7",
            ),
            (
                "WAT3.DAT",
                WAT[2].1,
                27_818,
                "b7af775c7247e2eed95800a68f8901ab641e735d896bbf7a79c85731cd38e27b",
            ),
        ];
        for (name, bytes, len, sha) in files {
            assert_eq!(bytes.len(), len, "{name}");
            assert_eq!(hex(bytes), sha, "{name}");
        }

        let data = Data::new().unwrap();

        // The lists: totals, at most 24 a column, disjoint, the largest
        // offset, the map.
        let sizes = data.lists.each_ref().map(Vec::len);
        assert_eq!(sizes, [6_176, 6_145, 8_537]);
        for (name, bytes) in WAT {
            let list = pos_list(name, bytes).unwrap();
            assert_eq!(list.columns.len(), 5_372, "{name}");
            let widest = list.columns.iter().map(|c| c.len()).max();
            assert!(widest <= Some(24), "{name}: {widest:?}");
        }
        let mapped = data.pixel_map.iter().filter(|&&m| m != NO_LIST).count();
        assert_eq!(mapped, 20_858, "pairwise disjoint");
        let largest = data.lists.iter().flatten().map(|p| p.offset).max();
        assert_eq!(largest, Some(63_999));
        for (m, list) in data.lists.iter().enumerate() {
            for p in list {
                assert!(usize::from(p.col) < WINDOW_COLUMNS && usize::from(p.band) < BANDS);
                assert_eq!(
                    data.pixel_map[usize::from(p.offset)],
                    m as u16 * MAP_STRIDE + u16::from(p.band) * 158 + u16::from(p.col)
                );
            }
        }

        // The palette (spec §2).
        let pal = &data.pal;
        assert_eq!(pal[0], [0, 0, 0]);
        assert_eq!(pal[39], [53, 53, 63]);
        assert_eq!(pal[84], [8, 8, 12]);
        assert_eq!(pal[192], [63, 63, 42]);
        assert_eq!(pal[200], [55, 40, 5]);
        assert_eq!(pal[255], [52, 45, 36]);
        let blue63: Vec<usize> = (0..256).filter(|&e| pal[e][2] == 63).collect();
        assert_eq!(blue63, [39, 78, 100, 113, 125, 134, 191]);
        let green63: Vec<usize> = (0..256).filter(|&e| pal[e][1] == 63).collect();
        assert_eq!(green63, [192, 232]);

        // The picture: 190 indices, all within 0..=191.
        assert_eq!(data.bg.len(), PICTURE_BYTES);
        let mut used = [false; 256];
        data.bg.iter().for_each(|&i| used[usize::from(i)] = true);
        assert_eq!(used.iter().filter(|&&u| u).count(), 190);
        assert!(used[192..].iter().all(|&u| !u));

        // The strip: 66 indices (0, 84, 192..=255), inked in runs, blank
        // from column 360.
        assert_eq!(data.font.len(), FONT_LEN);
        let mut used = [false; 256];
        data.font.iter().for_each(|&i| used[usize::from(i)] = true);
        let strip_indices: Vec<usize> = (0..256).filter(|&e| used[e]).collect();
        let want: Vec<usize> = [0, 84].into_iter().chain(192..256).collect();
        assert_eq!(strip_indices, want);
        let inked =
            (0..STRIP_WIDTH).map(|c| (0..STRIP_ROWS).any(|r| data.font[r * STRIP_WIDTH + c] != 0));
        assert_eq!(runs(inked), [(0, 1), (3, 351), (354, 355), (357, 359)]);
    }

    // Adapted from the port's `an_offset_past_the_picture_is_refused_not_indexed`.
    #[test]
    fn an_offset_past_the_picture_is_refused_not_indexed() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&65_000u16.to_le_bytes());
        for _ in 1..LIST_COLUMNS {
            bytes.extend_from_slice(&0u16.to_le_bytes());
        }
        let message = format!("{:#}", pos_list("WAT.DAT", &bytes).unwrap_err());
        for part in ["WAT.DAT", "column 0", "65000"] {
            assert!(message.contains(part), "{message}");
        }

        // A short file is refused by the column count.
        let short = format!("{:#}", pos_list("WAT.DAT", &[0, 0]).unwrap_err());
        assert!(short.contains("holds 1 columns"), "{short}");
    }
}
