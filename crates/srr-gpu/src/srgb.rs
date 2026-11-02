//! The sRGB transfer function, written once: in Rust here and in WGSL in `srgb.wgsl`, which
//! shaders get prepended with [`with_wgsl`]. Both use the same constants.

/// `srgb_encode` and `srgb_decode` (both `vec3<f32> -> vec3<f32>`) in WGSL.
pub const WGSL: &str = include_str!("srgb.wgsl");

/// `shader` with [`WGSL`] prepended, so it can call `srgb_encode` / `srgb_decode`.
pub fn with_wgsl(shader: &str) -> String {
    format!("{WGSL}\n{shader}")
}

/// sRGB-encoded display value (0–1) to linear.
pub fn decode(s: f32) -> f32 {
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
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
        assert!(with_wgsl("fn main() {}").ends_with("fn main() {}"));
    }
}
