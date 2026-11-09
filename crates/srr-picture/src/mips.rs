//! CPU mip chain of a linear RGBA image, the box filter the GPU levels are uploaded from.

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

/// The number of mip levels of a `w`×`h` texture: `floor(log2(max(w, h))) + 1`.
pub fn level_count(w: u32, h: u32) -> u32 {
    w.max(h).max(1).ilog2() + 1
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
    fn level_counts() {
        assert_eq!(level_count(1, 1), 1);
        assert_eq!(level_count(640, 950), 10);
        assert_eq!(level_count(1280, 1900), 11);
    }
}
