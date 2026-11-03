//! The grade and the background (spec §4.2, §4.7): the animation was rendered
//! over U2A's landscape re-graded through [`LUT`]; [`background`] is frame 0
//! without its spark, and [`grade_panorama`] is HOI's panorama in PAM's
//! colours, from which smooth builds its post-gate canvas.
//!
//! Measured on the port's frames (`SecondRealityRust/crates/sr-assets/src/anim.rs`
//! `decode_ani`, pinned by Appendix A) against `landscape::page`.

use anyhow::ensure;
use landscape::Panorama;
use landscape::panorama::PALETTE_ENTRIES;

use crate::anim::{self, PIXELS, WIDTH};

/// The panorama indices HOI's pixels use: 0–52.
pub const PANORAMA_INDICES: usize = 53;

/// Panorama index → PAM index (spec §4.2), the majority map over rows 25–174.
/// 51 and 52 do not occur in columns 320–639: they take the entry of the
/// panorama index with the nearest HOI colour (Euclidean, 6-bit, ties low):
/// 51 (11, 8, 11) ties 1 (10, 10, 10) and 5 at d² = 6, so 1's; 52
/// (13, 11, 13) is nearest 6 (11, 11, 14), d² = 5 (computed, a test).
pub const LUT: [u8; PANORAMA_INDICES] = [
    36, // 0
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, // 1–22
    23, 23, 23, // 23–25
    24, 25, 26, 27, 28, 29, // 26–31
    30, 30, // 32, 33
    31, 32, // 34, 35
    33, 33, // 36, 37
    34, // 38
    35, 35, // 39, 40
    36, 36, 36, 36, 36, 36, 36, // 41–47 (47 is the sky)
    37, 38, 39, // 48–50
    1, 6, // 51, 52: nearest HOI colour
];

/// The sky's PAM index, `LUT[47]`: what the spark covers.
pub const SKY: u8 = 36;
/// The spark at the screen's centre in frame 0: the box x 157–162, y 98–101.
pub const SPARK_X: std::ops::RangeInclusive<usize> = 157..=162;
pub const SPARK_Y: std::ops::RangeInclusive<usize> = 98..=101;

/// Whether page pixel (x, y) is one of the spark's 20: its box but for the
/// four corners, which are sky in frame 0 (measured).
pub fn is_spark(x: usize, y: usize) -> bool {
    let corner = (x == *SPARK_X.start() || x == *SPARK_X.end())
        && (y == *SPARK_Y.start() || y == *SPARK_Y.end());
    SPARK_X.contains(&x) && SPARK_Y.contains(&y) && !corner
}

/// The background page B (spec §4.2): frame 0 with the 20 spark pixels set
/// to the sky, [`SKY`]. So LUT ∘ U2A's page in rows 25–174, frame 0's ground
/// in rows 175–179, and index 0 elsewhere.
pub fn background() -> [u8; PIXELS] {
    let mut b = anim::drawn()[0];
    for (i, v) in b.iter_mut().enumerate() {
        if is_spark(i % WIDTH, i / WIDTH) {
            *v = SKY;
        }
    }
    b
}

/// HOI's panorama in PAM's colours (spec §4.7): the pixels unchanged,
/// palette entries 0–52 `PAL.PAL[LUT[p]]`, 53–63 HOI's own (no pixel uses
/// them). An error if a pixel uses an index past 52.
pub fn grade_panorama(hoi: &Panorama) -> anyhow::Result<Panorama> {
    ensure!(
        hoi.pixels
            .iter()
            .all(|&p| usize::from(p) < PANORAMA_INDICES),
        "the panorama uses an index past {}",
        PANORAMA_INDICES - 1
    );
    let pal = anim::palette();
    let mut palette = hoi.palette;
    for (p, entry) in palette.iter_mut().enumerate().take(PANORAMA_INDICES) {
        *entry = pal[usize::from(LUT[p])];
    }
    debug_assert_eq!(palette.len(), PALETTE_ENTRIES);
    Ok(Panorama {
        pixels: hoi.pixels.clone(),
        palette,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::HEIGHT;
    use landscape::panorama::{PAGE_BASE, WIDTH as PANORAMA_WIDTH, page};

    fn hoi() -> Panorama {
        Panorama::decode().unwrap()
    }

    /// Spec §4.2: frame 0 is LUT ∘ U2A's page over rows 25–174, but for
    /// exactly the 20 spark pixels.
    #[test]
    fn frame_0_is_the_graded_page_but_for_the_spark() {
        let page = page(&hoi(), 320);
        let f0 = &anim::drawn()[0];
        let mut differ = Vec::new();
        for y in 25..175 {
            for x in 0..WIDTH {
                let i = y * WIDTH + x;
                let p = page[i] - PAGE_BASE;
                if LUT[usize::from(p)] != f0[i] {
                    differ.push((x, y));
                }
            }
        }
        let spark: Vec<_> = SPARK_Y
            .flat_map(|y| SPARK_X.map(move |x| (x, y)))
            .filter(|&(x, y)| is_spark(x, y))
            .collect();
        assert_eq!(spark.len(), 20);
        assert_eq!(differ, spark);
        // U2A's sky under the spark's whole box (239 = 192 + 47); frame 0's
        // box corners are the graded sky.
        for y in SPARK_Y {
            for x in SPARK_X {
                assert_eq!(page[y * WIDTH + x], 239, "({x}, {y})");
                if !is_spark(x, y) {
                    assert_eq!(f0[y * WIDTH + x], SKY, "({x}, {y})");
                }
            }
        }
    }

    /// Spec §4.2: 51 and 52 do not occur in the page's columns; their entries
    /// are the nearest HOI colour's (Euclidean, 6-bit, ties to the lower index).
    #[test]
    fn lut_51_and_52_take_the_nearest_hoi_colour() {
        let hoi = hoi();
        for y in 0..150 {
            for x in 320..PANORAMA_WIDTH {
                assert!(hoi.at(x, y) < 51, "({x}, {y})");
            }
        }
        // Both occur elsewhere in the panorama.
        for p in [51, 52] {
            assert!(hoi.pixels.contains(&p), "{p}");
        }
        let d2 = |a: [u8; 3], b: [u8; 3]| -> i32 {
            (0..3)
                .map(|j| (i32::from(a[j]) - i32::from(b[j])).pow(2))
                .sum()
        };
        assert_eq!(hoi.palette[51], [11, 8, 11]);
        assert_eq!(hoi.palette[52], [13, 11, 13]);
        for p in [51usize, 52] {
            let nearest = (0..51)
                .min_by_key(|&q| (d2(hoi.palette[p], hoi.palette[q]), q))
                .unwrap();
            assert_eq!(LUT[p], LUT[nearest], "{p}: nearest {nearest}");
        }
    }

    /// Spec §4.2: B is frame 0 with the spark set to the sky; rows 175–179
    /// are frame 0's ground (indices ≤ 20); rows 0–24 and 180–199 are 0.
    #[test]
    fn the_background_is_frame_0_without_its_spark() {
        let b = background();
        let f0 = &anim::drawn()[0];
        assert_eq!(SKY, LUT[47]);
        for (i, (&bv, &fv)) in b.iter().zip(f0.iter()).enumerate() {
            let (x, y) = (i % WIDTH, i / WIDTH);
            if is_spark(x, y) {
                assert_eq!(bv, SKY);
                assert_ne!(fv, SKY);
            } else {
                assert_eq!(bv, fv, "({x}, {y})");
            }
            if (175..180).contains(&y) {
                assert!(bv <= 20, "({x}, {y}) = {bv}");
            }
            if !(25..180).contains(&y) {
                assert_eq!(bv, 0, "({x}, {y})");
            }
        }
        assert!(b[175 * WIDTH..180 * WIDTH].iter().any(|&v| v != 0));
    }

    /// The box (x0, x1, y0, y1) of the pixels where `f` differs from frame 0.
    fn difference_box(f: &[u8; PIXELS]) -> (usize, usize, usize, usize) {
        let f0 = &anim::drawn()[0];
        let (mut x0, mut x1, mut y0, mut y1) = (usize::MAX, 0, usize::MAX, 0);
        for i in (0..PIXELS).filter(|&i| f[i] != f0[i]) {
            let (x, y) = (i % WIDTH, i / WIDTH);
            (x0, x1, y0, y1) = (x0.min(x), x1.max(x), y0.min(y), y1.max(y));
        }
        (x0, x1, y0, y1)
    }

    /// Spec §4.1–4.2: every frame k ≥ 1 differs from B only inside its box
    /// of differences from frame 0, centred within half a pixel on
    /// (159.5, 99.5): in x for frames 1–20, in y for all.
    #[test]
    fn every_frame_differs_from_the_background_only_in_its_box() {
        let b = background();
        for (k, f) in anim::drawn().iter().enumerate().skip(1) {
            let (x0, x1, y0, y1) = difference_box(f);
            for i in 0..PIXELS {
                let (x, y) = (i % WIDTH, i / WIDTH);
                if !((x0..=x1).contains(&x) && (y0..=y1).contains(&y)) {
                    assert_eq!(f[i], b[i], "frame {k} ({x}, {y})");
                }
            }
            let cy = (y0 + y1) as f64 / 2.0;
            assert!((cy - 99.5).abs() <= 0.5, "frame {k} y {y0}–{y1}");
            if k <= 20 {
                let cx = (x0 + x1) as f64 / 2.0;
                assert!((cx - 159.5).abs() <= 0.5, "frame {k} x {x0}–{x1}");
            }
            assert!(y1 < HEIGHT);
        }
        // Spec §4.1's extents.
        let f = anim::drawn();
        assert_eq!(difference_box(&f[1]), (155, 164, 96, 103));
        assert_eq!(difference_box(&f[13]), (79, 240, 87, 112));
        assert_eq!(
            difference_box(&f[39]).2..=difference_box(&f[39]).3,
            14..=185
        );
    }

    /// Spec §4.7: no HOI pixel uses entries 53–63; entries 0–52 are
    /// `PAL.PAL[LUT[p]]`, 53–63 HOI's.
    #[test]
    fn the_grade_panorama_recolours_entries_0_to_52() {
        let hoi = hoi();
        assert!(hoi.pixels.iter().all(|&p| p < 53));
        let grade = grade_panorama(&hoi).unwrap();
        assert_eq!(grade.pixels, hoi.pixels);
        let pal = anim::palette();
        for p in 0..PALETTE_ENTRIES {
            let want = if p < 53 {
                pal[usize::from(LUT[p])]
            } else {
                hoi.palette[p]
            };
            assert_eq!(grade.palette[p], want, "entry {p}");
        }
        let mut bad = hoi.clone();
        bad.pixels[0] = 53;
        assert!(grade_panorama(&bad).is_err());
    }
}
