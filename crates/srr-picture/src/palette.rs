//! A 256-entry palette in 6-bit units, the form the palette uniform buffers hold.

/// 256 colours in 6-bit units (0..=63 per channel), `w` = 0 (std140 padding).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette(pub [[f32; 4]; 256]);

impl Palette {
    /// From 6-bit bytes; values above 63 are clamped.
    pub fn from_6bit(p: &[[u8; 3]; 256]) -> Palette {
        let mut out = [[0.0; 4]; 256];
        for (o, c) in out.iter_mut().zip(p) {
            *o = [
                f32::from(c[0].min(63)),
                f32::from(c[1].min(63)),
                f32::from(c[2].min(63)),
                0.0,
            ];
        }
        Palette(out)
    }

    /// From fractional 6-bit values, each clamped to 0..=63.
    pub fn from_6bit_f32(p: &[[f32; 3]; 256]) -> Palette {
        let mut out = [[0.0; 4]; 256];
        for (o, c) in out.iter_mut().zip(p) {
            *o = [
                c[0].clamp(0.0, 63.0),
                c[1].clamp(0.0, 63.0),
                c[2].clamp(0.0, 63.0),
                0.0,
            ];
        }
        Palette(out)
    }

    /// From at most 256 6-bit entries; the rest are black.
    pub fn from_entries(p: &[[u8; 3]]) -> Palette {
        assert!(p.len() <= 256, "a palette has at most 256 entries");
        let mut full = [[0u8; 3]; 256];
        full[..p.len()].copy_from_slice(p);
        Palette::from_6bit(&full)
    }

    /// The palette rotated: `out[i] = self[(i + offset) & 255]`.
    pub fn shifted(&self, offset: u8) -> Palette {
        let mut out = [[0.0; 4]; 256];
        for (i, o) in out.iter_mut().enumerate() {
            *o = self.0[(i + usize::from(offset)) & 255];
        }
        Palette(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_are_six_bit_clamped_padded_and_rotated() {
        let mut p = [[0.0f32; 3]; 256];
        p[0] = [70.0, -3.0, 11.5];
        assert_eq!(Palette::from_6bit_f32(&p).0[0], [63.0, 0.0, 11.5, 0.0]);

        let mut bytes = [[0u8; 3]; 256];
        bytes[0] = [64, 63, 7];
        assert_eq!(Palette::from_6bit(&bytes).0[0], [63.0, 63.0, 7.0, 0.0]);

        let pal = Palette::from_entries(&[[1u8, 2, 3]; 64]);
        assert_eq!(pal.0[63], [1.0, 2.0, 3.0, 0.0]);
        assert!(pal.0[64..].iter().all(|c| *c == [0.0; 4]));

        let mut ramp = [[0u8; 3]; 256];
        for (i, c) in ramp.iter_mut().enumerate() {
            *c = [(i % 64) as u8, 0, 0];
        }
        let pal = Palette::from_6bit(&ramp);
        let s = pal.shifted(16);
        assert_eq!((s.0[0], s.0[250]), (pal.0[16], pal.0[10]));
    }
}
