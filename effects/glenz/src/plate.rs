//! The plate: `FC.UH`, the checkered picture the solids land on, and smooth's
//! procedural stand-in for it (spec §4.3 "The plate picture").
//!
//! The decode follows the port's `Uh1` loader for
//! `bins/secondreality/src/parts/glenz/mod.rs` (`PICTURE`, `MAIN.C:14`): a
//! 16-byte header (`Uh1`, width, height), a 768-byte 6-bit palette at 16 and
//! 320×200 index pixels at 784.

use anyhow::{bail, ensure};

/// The plate picture (`assets/GLENZ/FC.UH`).
pub const FC_UH: &[u8] = include_bytes!("../../../assets/GLENZ/FC.UH");

/// The picture's width and height.
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 200;
pub(crate) const PALETTE_AT: usize = 16;
const PIXELS_AT: usize = 784;

/// A decoded `Uh1` picture: row-major palette indices and the 6-bit palette.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    pub pixels: Vec<u8>,
    pub palette: [[u8; 3]; 256],
}

/// Decode a 320×200 `Uh1` picture.
pub fn decode(bytes: &[u8]) -> anyhow::Result<Picture> {
    ensure!(bytes.starts_with(b"Uh1"), "not a Uh1 picture");
    ensure!(
        bytes.len() >= PIXELS_AT + WIDTH * HEIGHT,
        "a Uh1 picture of {} bytes is truncated",
        bytes.len()
    );
    let word = |at: usize| usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let (width, height) = (word(4), word(6));
    if (width, height) != (WIDTH, HEIGHT) {
        bail!("a {width}×{height} Uh1 picture, expected {WIDTH}×{HEIGHT}");
    }
    let mut palette = [[0u8; 3]; 256];
    for (i, entry) in palette.iter_mut().enumerate() {
        let at = PALETTE_AT + 3 * i;
        entry.copy_from_slice(&bytes[at..at + 3]);
    }
    Ok(Picture {
        pixels: bytes[PIXELS_AT..PIXELS_AT + WIDTH * HEIGHT].to_vec(),
        palette,
    })
}

/// The horizon row the plate's sides meet at, above x = 160.
pub const HORIZON: f64 = -140.0;
/// The plate's top edge, picture row 1.
pub const TOP: f64 = 1.0;
/// The plate's front edge, picture row 100.
pub const FRONT: f64 = 100.0;
/// The checks' horizontal offset fitted to `FC.UH`.
pub const U_SHIFT: f64 = -0.14;

/// The checks across and deep.
const CHECKS_U: f64 = 10.0;
const CHECKS_V: f64 = 6.0;
/// The front edge's picture rows, `[101, 108)`.
const EDGE_END: f64 = 108.0;
/// Representative indices: a light check, a dark one, the front edge.
const LIGHT: u8 = 6;
const DARK: u8 = 2;
const EDGE: u8 = 12;

/// Smooth's plate index at picture coordinates `(x, p)` (spec §4.3): an
/// analytic perspective checkerboard of 10 × 6 checks whose sides meet at
/// row `HORIZON` above x = 160, spanning the full width at row `FRONT`.
/// `u = 5 + 5·(x − 160)/(160·(p − p_h)/240) − 0.14`,
/// `v = 6·(1/141 − 1/(p − p_h))/(1/141 − 1/240)`; light where `⌊u⌋ + ⌊v⌋` is
/// odd. Rows `[1, 101)` are checks (6 light, 2 dark), `[101, 108)` the front
/// edge (12), anything else or beyond the sides 0.
pub fn procedural_index(x: f64, p: f64) -> u8 {
    if !(TOP..EDGE_END).contains(&p) {
        return 0;
    }
    let depth = p - HORIZON;
    let half_width = 160.0 * depth / (FRONT - HORIZON);
    let across = (x - 160.0) / half_width;
    if across.abs() >= 1.0 {
        return 0;
    }
    if p >= FRONT + 1.0 {
        return EDGE;
    }
    let u = CHECKS_U / 2.0 * (1.0 + across) + U_SHIFT;
    let (near, far) = (1.0 / (TOP - HORIZON), 1.0 / (FRONT - HORIZON));
    let v = CHECKS_V * (near - 1.0 / depth) / (near - far);
    if (u.floor() + v.floor()).rem_euclid(2.0) == 1.0 {
        LIGHT
    } else {
        DARK
    }
}

/// The WGSL constants `glenz.wgsl`'s `procedural_index` reads, so smooth's
/// plate on the GPU is the function above, which the `FC.UH` fit test checks.
pub(crate) fn wgsl_constants() -> String {
    format!(
        "const PLATE_TOP: f32 = {TOP:?};\n\
         const PLATE_FRONT: f32 = {FRONT:?};\n\
         const PLATE_HORIZON: f32 = {HORIZON:?};\n\
         const PLATE_EDGE_END: f32 = {EDGE_END:?};\n\
         const PLATE_U_SHIFT: f32 = {U_SHIFT:?};\n\
         const PLATE_CHECKS: vec2<f32> = vec2<f32>({CHECKS_U:?}, {CHECKS_V:?});\n\
         const PLATE_LIGHT: u32 = {LIGHT}u;\n\
         const PLATE_DARK: u32 = {DARK}u;\n\
         const PLATE_EDGE: u32 = {EDGE}u;\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fc_uh_decodes_as_the_plate_picture() {
        let picture = decode(FC_UH).unwrap();
        assert_eq!(picture.pixels.len(), WIDTH * HEIGHT);
        assert_eq!(picture.palette[1], [13, 9, 13]);
        assert_eq!(picture.palette[7], [26, 20, 27]);
        let row = |y: usize| &picture.pixels[y * WIDTH..(y + 1) * WIDTH];
        let lit = |y: usize| {
            let r = row(y);
            (
                r.iter().position(|&i| i != 0),
                r.iter().rposition(|&i| i != 0),
            )
        };
        assert_eq!(lit(1), (Some(66), Some(254)));
        assert_eq!(lit(100), (Some(0), Some(319)));
        assert!(decode(&FC_UH[..1000]).is_err());
        let mut wrong = FC_UH.to_vec();
        wrong[0] = b'X';
        assert!(decode(&wrong).is_err());
    }

    /// The light (5–7) and dark (1–3) classes of `FC.UH`'s plate pixels
    /// against the procedural checks (spec: 91.3% over rows 2–99).
    #[test]
    fn the_procedural_plate_matches_fc_uh() {
        let picture = decode(FC_UH).unwrap();
        let class = |i: u8| match i {
            1..=3 => Some(false),
            5..=7 => Some(true),
            _ => None,
        };
        let (mut total, mut agree) = (0usize, 0usize);
        for y in 2..100 {
            for x in 0..WIDTH {
                let Some(light) = class(picture.pixels[y * WIDTH + x]) else {
                    continue;
                };
                total += 1;
                let ours = class(procedural_index(x as f64 + 0.5, y as f64 + 0.5));
                agree += usize::from(ours == Some(light));
            }
        }
        let ratio = agree as f64 / total as f64;
        assert!(ratio >= 0.90, "{agree}/{total} = {ratio}");
    }

    #[test]
    fn the_procedural_plate_has_the_sources_rows() {
        assert_eq!(procedural_index(160.0, 0.5), 0);
        assert_ne!(procedural_index(160.0, 1.5), 0);
        assert_eq!(
            procedural_index(60.0, 1.5),
            0,
            "outside the top edge's span"
        );
        assert_ne!(procedural_index(0.5, 99.5), 0);
        assert_eq!(procedural_index(160.0, 104.0), 12);
        assert_eq!(procedural_index(160.0, 108.0), 0);
        for p in [1.5, 50.0, 99.5] {
            assert!(matches!(procedural_index(160.0, p), 2 | 6));
        }
    }
}
