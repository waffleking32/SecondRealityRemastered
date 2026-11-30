//! The three pictures (spec §2, §3): BEGLOGO's title, ENDLOGO's logo and
//! JPLOGO's 185-column strip, each an index plane with its 6-bit palette.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/`
//! `logo.rs` (`load_picture`), `jplogo.rs` (`Jplogo::read_rows`,
//! `palette_upload`), and from TECHNO's `troll::Picture`.

use anyhow::{Context, ensure};

/// `BEG/SRTITLE.UP`: BEGLOGO's title picture.
pub const SRTITLE_UP: &[u8] = include_bytes!("../../../assets/BEG/SRTITLE.UP");
/// `END/PIC.UH`: ENDLOGO's Future Crew logo.
pub const PIC_UH: &[u8] = include_bytes!("../../../assets/END/PIC.UH");
/// `JPLOGO/ICEKNGDM.UP`: JPLOGO's painting.
pub const ICEKNGDM_UP: &[u8] = include_bytes!("../../../assets/JPLOGO/ICEKNGDM.UP");

/// The originals' screen and picture size: 320×400.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 400;

/// JPLOGO's crop (`jplogo.rs` `CROP_LEFT`, `CROP_WIDTH`): columns 70–253.
const CROP_LEFT: usize = 70;
const CROP_WIDTH: usize = 184;
/// The strip's width: the crop plus the synthetic white border byte.
pub const STRIP_WIDTH: usize = CROP_WIDTH + 1;
/// The index the crop's 0 is remapped to (`JP.C:200`); its entry is blacked.
pub const STRIP_BLACK: u8 = 64;
/// The synthetic right border's index (white).
pub const STRIP_BORDER: u8 = 65;
/// `setpalarea(palette,0,256)` uploads 512 bytes over a cleared DAC: entries
/// 0–169 whole, then entry 170's red and green (`jplogo.rs`
/// `PALETTE_ENTRIES_WHOLE`).
const STRIP_ENTRIES_WHOLE: usize = 512 / 3;

/// A decoded picture: row-major indices and the 6-bit palette.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    pub palette: [[u8; 3]; 256],
    /// The index outside the picture (spec §4.1): BEGLOGO's white 1,
    /// ENDLOGO's and JPLOGO's black 0.
    pub background: u8,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("background", &self.background)
            .finish_non_exhaustive()
    }
}

/// `load_picture`: an Origin picture through `sr_assets::load_any`, checked
/// to be 320×400.
fn load(bytes: &[u8], name: &str, background: u8) -> anyhow::Result<Picture> {
    let image = sr_assets::load_any(bytes).with_context(|| format!("decoding {name}"))?;
    let (width, height) = (usize::from(image.width()), usize::from(image.height()));
    ensure!(
        (width, height) == (WIDTH, HEIGHT),
        "{name} is {width}x{height}, not 320x400"
    );
    Ok(Picture {
        width,
        height,
        pixels: image.pixels().to_vec(),
        palette: std::array::from_fn(|i| image.palette.entry(i as u8)),
        background,
    })
}

/// BEGLOGO's `SRTITLE.UP`; the background is index 1, white.
pub fn beglogo() -> anyhow::Result<Picture> {
    load(SRTITLE_UP, "BEG/SRTITLE.UP", 1)
}

/// ENDLOGO's `PIC.UH`; the background is index 0, black.
pub fn endlogo() -> anyhow::Result<Picture> {
    load(PIC_UH, "END/PIC.UH", 0)
}

/// JPLOGO's 185×400 strip (`Jplogo::read_rows`): `ICEKNGDM.UP` columns
/// 70–253 with every 0 remapped to 64, then byte 184 = 65. The palette is
/// the DAC after `palette_upload` over a cleared DAC: the file's entries
/// 0–169 with 64 black, entry 170 the file's red and green over blue 0, and
/// 171–255 black. The background is index 0, the stage.
pub fn jplogo_strip() -> anyhow::Result<Picture> {
    let image = load(ICEKNGDM_UP, "JPLOGO/ICEKNGDM.UP", 0)?;
    let mut pixels = Vec::with_capacity(STRIP_WIDTH * HEIGHT);
    for row in image.pixels.as_chunks::<WIDTH>().0 {
        pixels.extend(
            row[CROP_LEFT..CROP_LEFT + CROP_WIDTH]
                .iter()
                .map(|&i| if i == 0 { STRIP_BLACK } else { i }),
        );
        pixels.push(STRIP_BORDER);
    }
    let palette = strip_palette(&image.palette);
    Ok(Picture {
        width: STRIP_WIDTH,
        height: HEIGHT,
        pixels,
        palette,
        background: 0,
    })
}

/// The DAC after `palette_upload` over a cleared DAC, from the file's palette.
fn strip_palette(file: &[[u8; 3]; 256]) -> [[u8; 3]; 256] {
    let mut palette = [[0u8; 3]; 256];
    palette[..STRIP_ENTRIES_WHOLE].copy_from_slice(&file[..STRIP_ENTRIES_WHOLE]);
    palette[usize::from(STRIP_BLACK)] = [0, 0, 0];
    let [r, g, _] = file[STRIP_ENTRIES_WHOLE];
    palette[STRIP_ENTRIES_WHOLE] = [r, g, 0];
    palette
}

/// JPLOGO's whole 320×400 painting with the strip's palette (for the picture review and the
/// decode); the background is index 0.
pub fn jplogo() -> anyhow::Result<Picture> {
    let mut picture = load(ICEKNGDM_UP, "JPLOGO/ICEKNGDM.UP", 0)?;
    picture.palette = strip_palette(&picture.palette);
    Ok(picture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// The first and last column and row holding a non-background index:
    /// `(x0, x1, y0, y1)`, inclusive. A picture of background alone gives
    /// `(0, 0, 0, 0)`.
    pub fn painted_box(p: &Picture) -> (usize, usize, usize, usize) {
        let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
        for (y, row) in p.pixels.chunks_exact(p.width).enumerate() {
            for (x, &i) in row.iter().enumerate() {
                if i != p.background {
                    x0 = x0.min(x);
                    x1 = x1.max(x);
                    y0 = y0.min(y);
                    y1 = y1.max(y);
                }
            }
        }
        if x0 == usize::MAX {
            (0, 0, 0, 0)
        } else {
            (x0, x1, y0, y1)
        }
    }

    fn at(p: &Picture, x: usize, y: usize) -> u8 {
        p.pixels[y * p.width + x]
    }

    /// Every (x, y) on the picture's outer edge.
    fn edge(p: &Picture) -> Vec<(usize, usize)> {
        (0..p.height)
            .flat_map(|y| (0..p.width).map(move |x| (x, y)))
            .filter(|&(x, y)| x == 0 || y == 0 || x == p.width - 1 || y == p.height - 1)
            .collect()
    }

    #[test]
    fn the_pictures_are_the_ports() {
        // The port's held `.idx`: `--part beglogo` boot 654, `--block 4`
        // boot 4617 (`~/.cache/srr-scratch/logos/{beg,b4k}`).
        let beg = beglogo().unwrap();
        assert_eq!((beg.width, beg.height), (WIDTH, HEIGHT));
        assert_eq!(
            sha(&beg.pixels),
            "e10481c71b2ac341c8424a071e59c0a5c652c0517687f0c1f7d6817d5c004b08"
        );
        let end = endlogo().unwrap();
        assert_eq!((end.width, end.height), (WIDTH, HEIGHT));
        assert_eq!(
            sha(&end.pixels),
            "c0e0e259e96dfffd984763818a7891c6af610bdcd8e282375a10336c6637b03c"
        );
    }

    #[test]
    fn the_backgrounds_and_boxes() {
        let beg = beglogo().unwrap();
        assert_eq!(beg.background, 1);
        assert_eq!(beg.palette[1], [63, 63, 63]);
        assert_eq!(beg.pixels.iter().filter(|&&i| i == 1).count(), 72_570);
        assert_eq!(painted_box(&beg), (0, 317, 28, 379));
        let odd: Vec<(usize, usize)> = edge(&beg)
            .into_iter()
            .filter(|&(x, y)| at(&beg, x, y) != 1)
            .collect();
        assert_eq!(odd, [(0, 213), (0, 216), (0, 217)]);
        for &(x, y) in &odd {
            assert_eq!(at(&beg, x, y), 71);
        }
        assert_eq!(beg.palette[71], [60, 62, 63]);

        let end = endlogo().unwrap();
        assert_eq!(end.background, 0);
        assert_eq!(end.palette[0], [0, 0, 0]);
        assert_eq!(end.pixels.iter().filter(|&&i| i == 0).count(), 72_501);
        assert!(edge(&end).iter().all(|&(x, y)| at(&end, x, y) == 0));
        assert_eq!(painted_box(&end), (12, 305, 72, 364));
    }

    #[test]
    fn the_strip_is_the_crop() {
        let strip = jplogo_strip().unwrap();
        assert_eq!((strip.width, strip.height), (STRIP_WIDTH, HEIGHT));
        assert_eq!(strip.background, 0);
        for row in strip.pixels.as_chunks::<STRIP_WIDTH>().0 {
            assert_eq!(row[STRIP_WIDTH - 1], 65);
            assert!(row[..STRIP_WIDTH - 1].iter().all(|&i| i != 0));
        }
        assert_eq!(strip.palette[64], [0, 0, 0]);
        assert_eq!(strip.palette[65], [63, 63, 63]);
        assert_eq!(strip.palette[0], [0, 0, 0]);
        assert_eq!(strip.palette[1], [9, 9, 11]);
        assert!(strip.palette[171..].iter().all(|&e| e == [0, 0, 0]));
        assert_eq!(strip.palette[170][2], 0);

        // The port's settled picture, `--part jplogo` tick 84
        // (`~/.cache/srr-scratch/logos/jp/jplogo_000084.idx`): the strip at
        // x 68–252 of the 320×400 screen, index 0 elsewhere.
        let mut screen = vec![0u8; WIDTH * HEIGHT];
        for (y, row) in strip.pixels.as_chunks::<STRIP_WIDTH>().0.iter().enumerate() {
            screen[y * WIDTH + 68..y * WIDTH + 68 + STRIP_WIDTH].copy_from_slice(row);
        }
        assert_eq!(
            sha(&screen),
            "201e9833044ab30a3d299ca63e055b8e5259fbae66205f5b158c4eb0e3659a6b"
        );
    }

    #[test]
    fn the_whole_picture_is_the_strips_source() {
        let whole = jplogo().unwrap();
        let strip = jplogo_strip().unwrap();
        assert_eq!((whole.width, whole.height), (WIDTH, HEIGHT));
        assert_eq!(whole.background, 0);
        assert_eq!(whole.palette, strip.palette);
        for row in 0..HEIGHT {
            for x in 0..CROP_WIDTH {
                let s = strip.pixels[row * STRIP_WIDTH + x];
                if s != STRIP_BLACK {
                    assert_eq!(whole.pixels[row * WIDTH + CROP_LEFT + x], s, "({x}, {row})");
                }
            }
        }
    }
}
