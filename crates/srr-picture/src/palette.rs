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
