//! The sRGB transfer function, written once: in Rust here and in WGSL in `srgb.wgsl`, which
//! shaders get prepended with [`crate::with_wgsl`]. Both use the same constants.

/// `srgb_encode`, `srgb_decode` and `srgb_decode6` (all `vec3<f32> -> vec3<f32>`) in WGSL.
pub const WGSL: &str = include_str!("srgb.wgsl");

/// sRGB-encoded display value (0–1) to linear.
pub fn decode(s: f32) -> f32 {
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

/// A 6-bit DAC value (0–63) to linear. Unlike WGSL's `srgb_decode6` it does not clamp, so a
/// value above 63 is a caller's error (debug builds assert it).
pub fn decode6(v: u8) -> f32 {
    debug_assert!(v <= 63, "6-bit value {v}");
    decode(f32::from(v) / 63.0)
}

/// A 6-bit DAC value (0–63) widened to 8 bits as the port's dumps write it, `round(v·255/63)`,
/// computed as `(v·259 + 33) >> 6`.
pub fn widen6(v: u8) -> u8 {
    ((u32::from(v) * 259 + 33) >> 6) as u8
}

/// The first `N` entries of a 6-bit palette in linear light, entry `e` with alpha `alpha(e)`.
pub fn linear_palette<const N: usize>(
    pal: &[[u8; 3]],
    alpha: impl Fn(usize) -> f32,
) -> [[f32; 4]; N] {
    std::array::from_fn(|e| {
        let [r, g, b] = pal[e].map(decode6);
        [r, g, b, alpha(e)]
    })
}

/// The Rec. 709 luminance of a 6-bit colour, in linear light.
pub fn luminance6(c: [u8; 3]) -> f32 {
    let [r, g, b] = c.map(decode6);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// Linear (0–1) to an sRGB-encoded display value.
pub fn encode(c: f32) -> f32 {
    if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_values() {
        assert_eq!(decode(0.0), 0.0);
        assert!((decode(1.0) - 1.0).abs() < 1e-6);
        assert!((encode(1.0) - 1.0).abs() < 1e-6);
        // Mid grey: linear 0.2140 is display 0.5.
        assert!((decode(0.5) - 0.214_041).abs() < 1e-5);
        assert!((encode(0.214_041) - 0.5).abs() < 1e-5);
        // The linear segment.
        assert!((decode(0.04) - 0.04 / 12.92).abs() < 1e-9);
        assert!((encode(0.003) - 0.003 * 12.92).abs() < 1e-9);
    }

    #[test]
    fn encode_inverts_decode() {
        for i in 0..=255 {
            let s = i as f32 / 255.0;
            assert!((encode(decode(s)) - s).abs() < 1e-5, "{s}");
        }
    }

    #[test]
    fn the_wgsl_uses_the_same_constants() {
        for k in ["12.92", "1.055", "0.055", "2.4", "0.0031308", "0.04045"] {
            assert!(WGSL.contains(k), "{k}");
        }
        assert!(WGSL.contains("fn srgb_encode(") && WGSL.contains("fn srgb_decode("));
        assert!(crate::with_wgsl("fn main() {}").ends_with("fn main() {}"));
    }
}
