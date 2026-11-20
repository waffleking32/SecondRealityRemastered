//! The 1× source of the RAYSCRL sword's replacement art (review round 4),
//! which `picture-review` writes and `scripts/art/make.sh` upscales into
//! `assets/art/sword.png`: the strip (`MIEKKA.SCI`'s first 34 rows, 400×34)
//! in its palette, RGBA, alpha 255 where the index is not 0 (the strip's ink,
//! smooth's cut-out) and 0 elsewhere. Colours are the palette's 6-bit values
//! to 8 bits, `round(c · 255 / 63)`.

use crate::data::Data;

/// The sword, 400×34 RGBA, row-major.
pub fn sword(data: &Data) -> Vec<[u8; 4]> {
    data.font
        .iter()
        .map(|&e| {
            if e == 0 {
                [0; 4]
            } else {
                let [r, g, b] =
                    data.pal[usize::from(e)].map(|c| (f32::from(c) / 63.0 * 255.0).round() as u8);
                [r, g, b, 255]
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::FONT_LEN;

    #[test]
    fn the_sword_is_the_strip_cut_out() {
        let data = Data::new().unwrap();
        let s = sword(&data);
        assert_eq!(s.len(), FONT_LEN);
        for (p, &e) in data.font.iter().enumerate() {
            assert_eq!(s[p][3] == 255, e != 0, "texel {p}");
            assert!(s[p][3] == 255 || s[p] == [0; 4], "texel {p}");
        }
        assert_eq!(
            s.iter().filter(|t| t[3] == 255).count(),
            data.font.iter().filter(|&&e| e != 0).count()
        );
    }
}
