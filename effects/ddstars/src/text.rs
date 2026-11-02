//! The text wipe (spec §4.5): the band size `A` from the marks, and the rows
//! classic shows. Adapted from the port's `bins/secondreality/src/parts/ddstars.rs`
//! (`risetext` and `advance`'s marks), as the composition shows it.

/// The marks (tick, first source row): `starframe` 1200 sets `startxtp0` to 80
/// (`STARS.ASM:655`), 3200 to `101 * 80` (`:660`).
pub const MARKS: [(i64, usize); 2] = [(1199, 1), (3199, 101)];

/// `startxtopen`'s and `startxtclose`'s starts at a mark (`:656-657`).
const OPEN_START: f64 = -256.0;
const CLOSE_START: f64 = 1500.0;
/// The counters cap at 99 and floor at 0.
const FULL: f64 = 99.0;
/// The band's last scanline: `2(150 - A) + 3 + 2(A - 5)`.
pub const LAST_SCANLINE: i32 = 293;
/// The scanline `risetext`'s 80-byte clear blanks when `A` is 1 or 2.
pub const CLEAR_SCANLINE: i32 = 298;

/// The block's first source row and `A` at `ticks`: `k = ticks - M + 1` for
/// the latest mark `M <= ticks`, `A = min(-256 + k, 99, 1500 - k)`, floored at
/// 0. Whole when `ticks` is whole; `None` before the first mark.
pub fn band(ticks: f64) -> Option<(usize, f64)> {
    let &(mark, src0) = MARKS.iter().rev().find(|(m, _)| *m as f64 <= ticks)?;
    let k = ticks - mark as f64 + 1.0;
    let a = (OPEN_START + k).min(FULL).min(CLOSE_START - k).max(0.0);
    Some((src0, a))
}

/// classic's text rows at a whole `A`: (odd scanline, source-row offset `m`)
/// for `m = 0 … A - 5`, at scanline `2(150 - A) + 3 + 2m`. Empty below 5.
pub fn classic_rows(a: i64) -> impl Iterator<Item = (i32, usize)> {
    let count = (a - 4).max(0) as usize;
    let top = 2 * (150 - a as i32) + 3;
    (0..count).map(move |m| (top + 2 * m as i32, m))
}

/// `A` 1 or 2: `risetext`'s `@@tc0c` 80-byte store clears star scanline 298.
pub fn clears_298(a: i64) -> bool {
    a == 1 || a == 2
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::text_planes;

    fn a(t: i64) -> Option<i64> {
        band(t as f64).map(|(_, a)| {
            assert_eq!(a.fract(), 0.0, "whole at a whole tick");
            a as i64
        })
    }

    /// The ink pixels (p0 | p1 set) of classic's text at tick `t`, per scanline.
    fn ink(t: i64) -> Vec<(i32, u32)> {
        let [p0, p1] = text_planes();
        let Some((src0, a)) = band(t as f64) else {
            return Vec::new();
        };
        classic_rows(a as i64)
            .map(|(q, m)| {
                let row = (src0 + m) * 40;
                let n = (0..40)
                    .map(|b| (p0[row + b] | p1[row + b]).count_ones())
                    .sum();
                (q, n)
            })
            .filter(|&(_, n)| n > 0)
            .collect()
    }

    #[test]
    fn the_text_band_follows_the_marks() {
        let ticks = [
            1198, 1454, 1455, 1459, 1469, 1486, 1553, 2600, 2696, 2697, 2698, 3455, 3553, 4697,
            4698,
        ];
        let want = [
            None,
            Some(0),
            Some(1),
            Some(5),
            Some(15),
            Some(32),
            Some(99),
            Some(98),
            Some(2),
            Some(1),
            Some(0),
            Some(1),
            Some(99),
            Some(1),
            Some(0),
        ];
        assert_eq!(ticks.map(a), want);
        assert_eq!(band(1486.0).unwrap().0, 1);
        assert_eq!(band(3199.0).unwrap().0, 101);
        assert_eq!(band(3198.0).unwrap().0, 1);
        assert_eq!(MARKS, [(1199, 1), (3199, 101)]);

        let clears: Vec<i64> = (0..=5169)
            .filter(|&t| a(t).is_some_and(clears_298))
            .collect();
        assert_eq!(clears, [1455, 1456, 2696, 2697, 3455, 3456, 4696, 4697]);

        // The rows: the last is always 293; none below A = 5.
        assert_eq!(classic_rows(4).count(), 0);
        assert_eq!(classic_rows(5).collect::<Vec<_>>(), [(293, 0)]);
        let rows: Vec<_> = classic_rows(32).collect();
        assert_eq!((rows.len(), rows[0], rows[27]), (28, (239, 0), (293, 27)));

        // The first inked frames: block 0 at 1469 (scanline 293, 21 pixels),
        // block 1 at 3464.
        let first = |from: i64| (from..).find(|&t| !ink(t).is_empty()).unwrap();
        assert_eq!(first(1199), 1469);
        assert_eq!(ink(1469), [(293, 21)]);
        assert_eq!(first(3199), 3464);
    }

    #[test]
    fn the_smooth_band_is_continuous() {
        let (src0, a) = band(1486.5).unwrap();
        assert_eq!((src0, a), (1, 32.5));
        assert_eq!(band(1198.999), None);
        assert_eq!(band(1453.25).unwrap().1, 0.0, "floored at 0");
        assert_eq!(band(2000.5).unwrap().1, 99.0, "capped at 99");
        assert_eq!(band(2697.5).unwrap().1, 0.5);
    }
}
