//! Smooth's two source images (spec §4.6, §4.8): the face's 320×200 indices
//! (decoded by `srr-picture`) and `rotpic` in linear light (mipped by
//! `srr_picture::mips`), from `P`'s entries 0–63.

use srr_gpu::srgb;

use crate::data::{HEIGHT, WIDTH, data};

/// The picture's painted bounds (spec §4.7): x 47–282, y 6–189. The rest of
/// the 320×200 picture is index 0, its black border. Classic extends the
/// painted edge outside the frame (ruling LZ9); smooth does not.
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

/// The 320×200 picture's indices, whole: the painted area and its black
/// border (review round 3). Its outermost rows and columns are index 0, so
/// the shader's clamping sampler continues that black beyond the picture.
pub fn face_indices() -> Vec<u8> {
    data().picture[..WIDTH * HEIGHT].to_vec()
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
        // The picture, whole.
        assert!(face[..] == d.picture[..64_000]);
        assert_ne!(face[40 * 320 + 160], 0);
        assert!(rot[..20 * 256].iter().all(|t| t[..3] == [0.0; 3]));
        assert_eq!(rot[100 * 256 + 128][1], lin(d.rotpic[100 * 256 + 128]));
    }

    /// Outside the painted bounds the picture is index 0, and its outermost
    /// rows and columns are too: the black a clamping sampler continues.
    #[test]
    fn the_face_keeps_its_black_border() {
        let face = face_indices();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let painted = (PAINTED_X.0..=PAINTED_X.1).contains(&x)
                    && (PAINTED_Y.0..=PAINTED_Y.1).contains(&y);
                assert!(painted || face[y * WIDTH + x] == 0, "({x}, {y})");
            }
        }
        // The bounds are tight: each holds a painted texel.
        let column = |x: usize| (0..HEIGHT).any(|y| face[y * WIDTH + x] != 0);
        let row = |y: usize| (0..WIDTH).any(|x| face[y * WIDTH + x] != 0);
        assert!(column(PAINTED_X.0) && column(PAINTED_X.1));
        assert!(row(PAINTED_Y.0) && row(PAINTED_Y.1));
        assert_eq!(data().palette[0], [0, 0, 0]);
    }
}
