//! Smooth's two source images (spec §4.6, §4.8): the face's 320×200 indices
//! (enhanced by `srr-picture`) and `rotpic` in linear light (mipped by
//! `srr_picture::mips`), from `P`'s entries 0–63.

use srr_gpu::srgb;

use crate::data::{HEIGHT, WIDTH, data};

/// The picture's painted bounds (spec §4.7): x 47–282, y 6–189.
pub const PAINTED_X: (usize, usize) = (47, 282);
pub const PAINTED_Y: (usize, usize) = (6, 189);
/// `rotpic`'s side.
pub const ROT_SIDE: u32 = 256;

/// `P`'s entries 0–63, decoded to linear, alpha 1.
fn linear_palette() -> [[f32; 4]; 64] {
    let p = data().palette;
    std::array::from_fn(|e| {
        let [r, g, b] = p[e].map(|v| srgb::decode(f32::from(v) / 63.0));
        [r, g, b, 1.0]
    })
}

/// The 320×200 picture's indices. The shader clamps its coordinates to the
/// painted bounds before sampling, so the black margins are never shown;
/// they hold the painted edge extended (each texel the clamped one), so the
/// enhancer's taps and mip levels near the clamp see that edge, not the black.
pub fn face_indices() -> Vec<u8> {
    let picture = &data().picture;
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .map(|(x, y)| {
            let x = x.clamp(PAINTED_X.0, PAINTED_X.1);
            let y = y.clamp(PAINTED_Y.0, PAINTED_Y.1);
            picture[y * WIDTH + x]
        })
        .collect()
}

/// The 256×256 `rotpic` in linear light.
pub fn rotpic_linear() -> Vec<[f32; 4]> {
    let pal = linear_palette();
    data().rotpic.iter().map(|&i| pal[usize::from(i)]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_textures_are_the_pictures() {
        let rot = rotpic_linear();
        let face = face_indices();
        assert_eq!((face.len(), rot.len()), (64_000, 65_536));
        let p = data().palette;
        let lin = |i: u8| srgb::decode(f32::from(p[usize::from(i)][1]) / 63.0);
        let d = data();
        // Inside the painted bounds, the picture; outside, its clamped edge.
        assert_eq!(face[40 * 320 + 160], d.picture[40 * 320 + 160]);
        assert_eq!(face[0], d.picture[6 * 320 + 47]);
        assert_eq!(face[199 * 320 + 319], d.picture[189 * 320 + 282]);
        assert_eq!(face[2 * 320 + 270], d.picture[6 * 320 + 270]);
        assert!(rot[..20 * 256].iter().all(|t| t[..3] == [0.0; 3]));
        assert_eq!(rot[100 * 256 + 128][1], lin(d.rotpic[100 * 256 + 128]));
    }

    #[test]
    fn the_face_indices_extend_the_painted_edge() {
        let face = face_indices();
        assert_eq!(face[100 * 320], face[100 * 320 + 47]);
        assert_eq!(face[5 * 320 + 319], face[6 * 320 + 282]);
    }
}
