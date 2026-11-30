//! Smooth's two source images (spec §4.6, §4.8): the face's 320×200 indices
//! (decoded by `srr-picture`) and `rotpic` in linear light (mipped by
//! `srr_picture::mips`), from `P`'s entries 0–63. With the face's replacement
//! art (`assets/art/lens.png`) `rotpic` is built from the art instead, at the
//! art's scale ([`rotpic_from_art`]), so the rotozoomer shows the face the lens
//! phase shows.

use srr_gpu::srgb;

use crate::data::{HEIGHT, WIDTH, data};

/// The picture's painted bounds (spec §4.7): x 47–282, y 6–189. The rest of
/// the 320×200 picture is index 0, its black border. Classic extends the
/// painted edge outside the frame, so no bars show; smooth shows the picture
/// whole, on black.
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
/// border, which every static picture keeps. Its outermost rows and columns are index 0, so
/// the shader's clamping sampler continues that black beyond the picture.
pub fn face_indices() -> Vec<u8> {
    data().picture[..WIDTH * HEIGHT].to_vec()
}

/// The 256×256 `rotpic` in linear light.
pub fn rotpic_linear() -> Vec<[f32; 4]> {
    let pal = linear_palette();
    data().rotpic.iter().map(|&i| pal[usize::from(i)]).collect()
}

/// The whole 320×200 face in linear light, alpha 1: the picture through `P`.
pub fn face_linear() -> Vec<[f32; 4]> {
    let pal = linear_palette();
    face_indices()
        .iter()
        .map(|&i| pal[usize::from(i)])
        .collect()
}

/// The face's row `MAIN.C:358-368` puts on `rotpic`'s row `y` at `scale` texels a picture
/// pixel: `a = y·10/11 − 18·scale`, in the face's own texel rows, or `None` (the source's row
/// 0) outside the face's `200·scale` rows. At scale 1 it is the original's mapping.
pub fn rotpic_row(y: usize, scale: usize) -> Option<usize> {
    let a = (y * 10 / 11) as isize - (18 * scale) as isize;
    (0..(HEIGHT * scale) as isize)
        .contains(&a)
        .then_some(a as usize)
}

/// `rotpic` built from the face's replacement art, `face` (linear, row-major,
/// `320·scale × 200·scale`): the original's crop and row mapping at the art's
/// scale. Tile texel (x, y), `256·scale` a side, is the art's texel
/// (`x + 32·scale`, [`rotpic_row`]`(y)`), its row 0 outside the face, as
/// `MAIN.C:358-368` builds `rotpic` from the picture's pixels. At scale 1 from
/// the picture itself ([`face_linear`]) it is [`rotpic_linear`]. The art's black
/// border (outside x 47–282, y 6–189 of the picture) is the tile's black edge,
/// so the tile still repeats without a seam.
pub fn rotpic_from_art(face: &[[f32; 4]], scale: u32) -> Vec<[f32; 4]> {
    let k = scale as usize;
    let (w, side) = (WIDTH * k, ROT_SIDE as usize * k);
    assert_eq!(face.len(), w * HEIGHT * k, "the face's art at {scale}x");
    let mut tile = Vec::with_capacity(side * side);
    for y in 0..side {
        let row = rotpic_row(y, k).unwrap_or(0) * w + 32 * k;
        tile.extend_from_slice(&face[row..row + side]);
    }
    tile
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

    /// The tile built from the picture itself at scale 1 is the original's
    /// `rotpic`, texel for texel.
    #[test]
    fn rotpic_from_the_picture_is_rotpic() {
        assert!(rotpic_from_art(&face_linear(), 1) == rotpic_linear());
        assert_eq!(face_linear().len(), 64_000);
        // The rows: the original's `y·10/11 − 18`, row 0 outside 0..199.
        assert_eq!(rotpic_row(19, 1), None);
        assert_eq!(rotpic_row(20, 1), Some(0));
        assert_eq!(rotpic_row(239, 1), Some(199));
        assert_eq!(rotpic_row(240, 1), None);
        assert_eq!(rotpic_row(80, 4), Some(0));
        assert_eq!(rotpic_row(959, 4), Some(799));
        assert_eq!(rotpic_row(960, 4), None);
    }

    /// At the art's scale the tile is the art's crop: columns 32k.. of the
    /// art, rows by [`rotpic_row`], the art's row 0 outside the face. Art
    /// that is a gradient shows which texel each tile texel took.
    #[test]
    fn rotpic_from_art_is_the_arts_crop() {
        for k in [2usize, 4] {
            let (w, h) = (320 * k, 200 * k);
            let face: Vec<[f32; 4]> = (0..w * h)
                .map(|i| [(i % w) as f32, (i / w) as f32, 0.5, 1.0])
                .collect();
            let tile = rotpic_from_art(&face, k as u32);
            let side = 256 * k;
            assert_eq!(tile.len(), side * side);
            for y in 0..side {
                let row = rotpic_row(y, k).unwrap_or(0);
                for x in 0..side {
                    let t = tile[y * side + x];
                    assert_eq!(t, face[row * w + x + 32 * k], "{k}x ({x}, {y})");
                }
            }
            // The rows step 10 in 11, as the original's do.
            let rows: Vec<usize> = (0..side).filter_map(|y| rotpic_row(y, k)).collect();
            assert_eq!(rows.len(), 220 * k);
            assert!(rows.windows(2).all(|r| r[1] - r[0] <= 1));
            assert_eq!(rows.windows(2).filter(|r| r[1] == r[0]).count(), 20 * k);
            assert_eq!((rows[0], rows[rows.len() - 1]), (0, 200 * k - 1));
        }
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
