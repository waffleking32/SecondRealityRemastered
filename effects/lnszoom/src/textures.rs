//! Smooth's two textures (spec §4.8): the picture and `rotpic`, from `P`'s
//! entries 0–63 decoded to linear, with full mip chains (2×2 box in linear
//! light), stored as `Rgba16Float`.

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

/// The 320×200 picture in linear light. The shader clamps its coordinates
/// to the painted bounds before sampling, so the black margins are never
/// shown; they hold the painted edge extended (each texel the clamped one),
/// so the filter taps and the mip levels near the clamp see that edge, not
/// the black.
pub fn picture_linear() -> Vec<[f32; 4]> {
    let pal = linear_palette();
    let picture = &data().picture;
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .map(|(x, y)| {
            let x = x.clamp(PAINTED_X.0, PAINTED_X.1);
            let y = y.clamp(PAINTED_Y.0, PAINTED_Y.1);
            pal[usize::from(picture[y * WIDTH + x])]
        })
        .collect()
}

/// The 256×256 `rotpic` in linear light.
pub fn rotpic_linear() -> Vec<[f32; 4]> {
    let pal = linear_palette();
    data().rotpic.iter().map(|&i| pal[usize::from(i)]).collect()
}

/// The source indices one axis's destination texel `i` averages: `2i` and
/// `2i + 1`, and on an odd size the last texel also takes the edge, `2i + 2`.
fn taps(i: usize, n: usize) -> std::ops::Range<usize> {
    if n == 1 {
        return 0..1;
    }
    let last = n / 2 - 1;
    let end = if i == last && n % 2 == 1 {
        2 * i + 3
    } else {
        2 * i + 2
    };
    2 * i..end
}

/// Every mip level of the `w`×`h` linear image, level 0 first, down to 1×1:
/// a 2×2 box, which on an odd size averages the edge into the last texel.
pub fn mip_chain(rgba_linear: &[[f32; 4]], w: u32, h: u32) -> Vec<Vec<[f32; 4]>> {
    assert_eq!(rgba_linear.len(), (w * h) as usize);
    let mut levels = vec![rgba_linear.to_vec()];
    let (mut w, mut h) = (w as usize, h as usize);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let src = levels.last().expect("level 0");
        let mut dst = Vec::with_capacity(nw * nh);
        for y in 0..nh {
            for x in 0..nw {
                let mut sum = [0.0f32; 4];
                let mut count = 0.0f32;
                for sy in taps(y, h) {
                    for sx in taps(x, w) {
                        let t = src[sy * w + sx];
                        for c in 0..4 {
                            sum[c] += t[c];
                        }
                        count += 1.0;
                    }
                }
                dst.push(sum.map(|v| v / count));
            }
        }
        levels.push(dst);
        (w, h) = (nw, nh);
    }
    levels
}

/// `v` as an IEEE half's bits, rounded to nearest even.
pub fn f16_bits(v: f32) -> u16 {
    let sign = ((v.to_bits() >> 16) & 0x8000) as u16;
    let a = v.abs();
    if a.is_nan() {
        return 0x7e00;
    }
    if a >= 65_520.0 {
        return sign | 0x7c00;
    }
    // Below the smallest normal, 2^-14: whole multiples of 2^-24.
    if a < 6.103_515_6e-5 {
        return sign | (a * 16_777_216.0).round_ties_even() as u16;
    }
    let bits = a.to_bits();
    let exp = (bits >> 23) as i32 - 127 + 15;
    let mant = bits & 0x7f_ffff;
    let mut h = ((exp as u32) << 10) | (mant >> 13);
    let rest = mant & 0x1fff;
    if rest > 0x1000 || (rest == 0x1000 && h & 1 == 1) {
        // A carry into the exponent is the right rounding.
        h += 1;
    }
    sign | h as u16
}

/// A level's texels as `Rgba16Float` bytes.
pub fn half_bytes(level: &[[f32; 4]]) -> Vec<u8> {
    level
        .iter()
        .flat_map(|t| t.iter().flat_map(|&v| f16_bits(v).to_le_bytes()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mip_chain_boxes_down_to_one_texel() {
        let px = |v: f32| [v, v, v, 1.0];
        // 3×1: the odd edge joins the last texel.
        let chain = mip_chain(&[px(0.0), px(0.3), px(0.6)], 3, 1);
        assert_eq!(chain.len(), 2);
        assert!((chain[1][0][0] - 0.3).abs() < 1e-6);
        // 2×2 to 1×1 is the mean.
        let chain = mip_chain(&[px(0.0), px(0.2), px(0.4), px(0.6)], 2, 2);
        assert_eq!(chain.len(), 2);
        assert!((chain[1][0][0] - 0.3).abs() < 1e-6);
        // 5×4: 2×2 (the last column three wide), then 1×1.
        let img: Vec<[f32; 4]> = (0..20).map(|i| px((i % 5) as f32)).collect();
        let chain = mip_chain(&img, 5, 4);
        assert_eq!(chain.iter().map(Vec::len).collect::<Vec<_>>(), [20, 4, 1]);
        assert!((chain[1][0][0] - 0.5).abs() < 1e-6);
        assert!((chain[1][1][0] - 3.0).abs() < 1e-6);
        // The picture: 320×200 has nine levels; a constant stays constant.
        let flat = vec![px(0.25); 64_000];
        let chain = mip_chain(&flat, 320, 200);
        let sizes = [64_000, 16_000, 4_000, 1_000, 240, 60, 15, 2, 1];
        assert_eq!(chain.iter().map(Vec::len).collect::<Vec<_>>(), sizes);
        assert!(chain.iter().flatten().all(|t| (t[0] - 0.25).abs() < 1e-6));
    }

    #[test]
    fn the_textures_are_the_pictures() {
        let pic = picture_linear();
        let rot = rotpic_linear();
        assert_eq!((pic.len(), rot.len()), (64_000, 65_536));
        let p = data().palette;
        let lin = |i: u8| srgb::decode(f32::from(p[usize::from(i)][1]) / 63.0);
        let d = data();
        // Inside the painted bounds, the picture; outside, its clamped edge.
        assert_eq!(pic[40 * 320 + 160][1], lin(d.picture[40 * 320 + 160]));
        assert_eq!(pic[0][1], lin(d.picture[6 * 320 + 47]));
        assert_eq!(pic[199 * 320 + 319][1], lin(d.picture[189 * 320 + 282]));
        assert_eq!(pic[2 * 320 + 270][1], lin(d.picture[6 * 320 + 270]));
        assert!(rot[..20 * 256].iter().all(|t| t[..3] == [0.0; 3]));
        assert_eq!(rot[100 * 256 + 128][1], lin(d.rotpic[100 * 256 + 128]));
    }

    #[test]
    fn halves_round_to_nearest() {
        assert_eq!(f16_bits(0.0), 0);
        assert_eq!(f16_bits(1.0), 0x3c00);
        assert_eq!(f16_bits(0.5), 0x3800);
        assert_eq!(f16_bits(-2.0), 0xc000);
        assert_eq!(f16_bits(65_504.0), 0x7bff);
        assert_eq!(f16_bits(5.960_464_5e-8), 1);
        assert_eq!(f16_bits(6.103_515_6e-5), 0x0400);
        // 1 + 2^-11 is a tie: to even (1.0); 1 + 3·2^-11 rounds up.
        assert_eq!(f16_bits(1.0 + 1.0 / 2048.0), 0x3c00);
        assert_eq!(f16_bits(1.0 + 3.0 / 2048.0), 0x3c02);
        assert_eq!(f16_bits(0.333_333_34), 0x3555);
    }
}
