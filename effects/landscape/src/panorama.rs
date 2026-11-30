//! The panorama (spec §4.2): `HOI.U`'s rows 0–149, all 640 columns, and its
//! palette's entries 0–63 with the release's entries 1–3. And U2A's page: the
//! 320 × 200 screen U2A clears to, which is this panorama at column 320.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/alku.rs`
//! (`HZPIC_*`, `SHIPPED_PALETTE_ENTRIES` and the `hzpic` load) and `u2a.rs`
//! (`MERGE_FIRST`: U2A's background indices are the picture's plus 192).

use anyhow::{Context, ensure};

/// `HOI.U`: the 640 × 200 picture ALKU pans across, 256 colours.
pub const HOI_U: &[u8] = include_bytes!("../../../assets/ALKU/HOI.U");

/// The panorama's columns: all of `HOI.U`'s.
pub const WIDTH: usize = 640;
/// The band's rows: `HOI.U`'s rows 0–149 (`MAIN.C:165-167`). Rows 150–199
/// are never displayed.
pub const BAND_ROWS: usize = 150;
/// `HOI.U`'s full height.
const HOI_U_HEIGHT: usize = 200;
/// The palette entries the picture uses (indices 0–52) and ALKU shows: the
/// release aliases entry `v` to `v mod 64` (`MAIN.C:212`).
pub const PALETTE_ENTRIES: usize = 64;
/// The linked `hzpic`'s palette entries 1–3, which the released binary has in
/// place of `HOI.U`'s (the port's `asset-inventory.md` §E.18): the text
/// colours, and the dimmer stars.
pub const SHIPPED_PALETTE_ENTRIES: [(u8, [u8; 3]); 3] =
    [(1, [10, 10, 10]), (2, [30, 30, 30]), (3, [63, 63, 63])];

/// The panorama column of U2A's page: ALKU's last pan, U2A's view and PAM's.
pub const U2A_COLUMN: usize = 320;
/// U2A's page: 320 × 200.
pub const PAGE_WIDTH: usize = 320;
pub const PAGE_HEIGHT: usize = 200;
/// The page row that holds band row 0.
pub const PAGE_BAND_TOP: usize = 25;
/// The page rows from here on are index 0.
pub const PAGE_ZERO_FROM: usize = 180;
/// U2A merges the background's 64 entries at 192 (`U2A.C:152`), so its
/// indices are the picture's plus 192.
pub const PAGE_BASE: u8 = 192;

/// The decoded panorama: row-major indices, 640 × 150, and the 6-bit palette.
#[derive(Clone, PartialEq, Eq)]
pub struct Panorama {
    pub pixels: Vec<u8>,
    pub palette: [[u8; 3]; PALETTE_ENTRIES],
}

impl std::fmt::Debug for Panorama {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Panorama")
            .field("pixels", &self.pixels.len())
            .finish_non_exhaustive()
    }
}

impl Panorama {
    /// `HOI.U` through `sr_assets::load_any`, checked to be 640 × 200; its
    /// rows 0–149 and its entries 0–63, with [`SHIPPED_PALETTE_ENTRIES`].
    pub fn decode() -> anyhow::Result<Panorama> {
        let image = sr_assets::load_any(HOI_U).context("decoding ALKU/HOI.U")?;
        ensure!(
            (usize::from(image.width()), usize::from(image.height())) == (WIDTH, HOI_U_HEIGHT),
            "HOI.U is {}x{}, not 640x200",
            image.width(),
            image.height()
        );
        let mut palette: [[u8; 3]; PALETTE_ENTRIES] =
            std::array::from_fn(|i| image.palette.entry(i as u8));
        for &(entry, rgb) in &SHIPPED_PALETTE_ENTRIES {
            palette[usize::from(entry)] = rgb;
        }
        let pixels = image.pixels()[..WIDTH * BAND_ROWS].to_vec();
        ensure!(
            pixels.iter().all(|&i| usize::from(i) < PALETTE_ENTRIES),
            "HOI.U's band uses an index past 63"
        );
        Ok(Panorama { pixels, palette })
    }

    /// The index at panorama column `x`, band row `y`.
    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.pixels[y * WIDTH + x]
    }
}

/// U2A's page from the panorama's columns `column..column + 320`, in U2A's
/// 192-based indices: the band (`pixels + 192`) in rows 25–174, 192 in rows
/// 0–24 and 175–179, and 0 in rows 180–199. At column 320 this is
/// `U2ABG.UH`'s pixels (spec §4.2).
pub fn page(p: &Panorama, column: usize) -> Vec<u8> {
    assert!(
        column + PAGE_WIDTH <= WIDTH,
        "column {column} runs past the panorama"
    );
    let mut out = vec![0u8; PAGE_WIDTH * PAGE_HEIGHT];
    for (y, row) in out.as_chunks_mut::<PAGE_WIDTH>().0.iter_mut().enumerate() {
        if y >= PAGE_ZERO_FROM {
            break;
        }
        match y.checked_sub(PAGE_BAND_TOP) {
            Some(b) if b < BAND_ROWS => {
                let src = &p.pixels[b * WIDTH + column..][..PAGE_WIDTH];
                for (d, &s) in row.iter_mut().zip(src) {
                    *d = s + PAGE_BASE;
                }
            }
            _ => row.fill(PAGE_BASE),
        }
    }
    out
}

/// [`page`] as 8-bit RGB through the palette. Index `i` shows entry
/// `i mod 64` (the release's alias): so `i ≥ 192` is entry `i − 192`, and 0
/// is entry 0, black.
pub fn page_rgb(p: &Panorama, column: usize) -> Vec<u8> {
    page(p, column)
        .iter()
        .flat_map(|&i| p.palette[usize::from(i) % PALETTE_ENTRIES].map(to_8bit))
        .collect()
}

/// A 6-bit DAC value as 8-bit, round(v·255/63).
pub fn to_8bit(v: u8) -> u8 {
    ((u32::from(v) * 255 + 31) / 63) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn the_panorama_is_hoi_u_with_the_shipped_entries() {
        let p = Panorama::decode().unwrap();
        assert_eq!(p.pixels.len(), WIDTH * BAND_ROWS);
        assert_eq!((WIDTH, BAND_ROWS), (640, 150));
        assert_eq!(p.pixels.iter().copied().max(), Some(52));
        assert_eq!(p.palette[0], [0, 0, 0]);
        assert_eq!(p.palette[1], [10, 10, 10]);
        assert_eq!(p.palette[2], [30, 30, 30]);
        assert_eq!(p.palette[3], [63, 63, 63]);
        assert_eq!(p.palette[47], [0, 0, 3]);
        // The rest is HOI.U's own, and the band is its rows 0–149.
        let image = sr_assets::load_any(HOI_U).unwrap();
        for e in (0..64).filter(|e| !(1..=3).contains(e)) {
            assert_eq!(p.palette[e], image.palette.entry(e as u8), "entry {e}");
        }
        assert_eq!(p.pixels, image.pixels()[..WIDTH * BAND_ROWS]);
    }

    #[test]
    fn the_page_at_320_is_u2as_hold() {
        let p = Panorama::decode().unwrap();
        let page = page(&p, 320);
        assert_eq!(page.len(), PAGE_WIDTH * PAGE_HEIGHT);
        for y in 0..PAGE_HEIGHT {
            for x in 0..PAGE_WIDTH {
                let want = match y {
                    25..175 => p.pixels[(y - 25) * WIDTH + 320 + x] + 192,
                    0..25 | 175..180 => 192,
                    _ => 0,
                };
                assert_eq!(page[y * PAGE_WIDTH + x], want, "({x}, {y})");
            }
        }
        let rgb = page_rgb(&p, 320);
        assert_eq!(rgb.len(), PAGE_WIDTH * PAGE_HEIGHT * 3);
        let hash = Sha256::digest(&rgb);
        let hex: String = hash.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(
            hex,
            "0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6"
        );
    }

    #[test]
    fn six_bit_values_round_to_eight() {
        assert_eq!(to_8bit(0), 0);
        assert_eq!(to_8bit(1), 4);
        assert_eq!(to_8bit(3), 12);
        assert_eq!(to_8bit(32), 130);
        assert_eq!(to_8bit(63), 255);
    }
}
