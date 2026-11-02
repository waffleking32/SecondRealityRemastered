//! The column march (spec §4.3): the port's `theloop`, step for step, writing
//! a column array indexed by vbuf row instead of the 64 KB vbuf. Adapted
//! from the port: `SecondRealityRust/bins/secondreality/src/parts/coman.rs`
//! (`wflip`, `labels`, `add32`, `adc_ax`, `adc_ecx`, `theloop`, and the
//! column directions of `Coman::render`).

use crate::tables::{SIN1024, Waves, zwave};

/// `DOLOOP.C`: `bail = 192` ray steps; at `bailhalve = 64` the step doubles.
const BAIL: usize = 192;
const BAIL_HALVE: usize = 64;
/// `MAIN.C:85-98`: the forward component of every column's step.
const FORWARD: i32 = 160;

/// `firstraydir = -(200-horizony)*2560` with `horizony = 70`, swapped
/// (`THELOOP.INC:42`).
pub const FIRST_RAY_DIR: u32 = 0xEC00_FFFA;

/// Bit 7 of a painted cell: the colour formula wrapped (`v ≥ 0`). The low
/// seven bits are the port's `dl`.
pub const WRAPPED: u8 = 0x80;

/// `DOLOOP.C`'s `wflip`: the 16-bit halves trade places. The ray state keeps
/// the integer in the low word, so the generated `adc ax,0` / `adc ax,-1`
/// carries bit 31 back into it.
pub fn wflip(l: u32) -> u32 {
    ((l & 0xFFFF) << 16).wrapping_add(l >> 16)
}

/// Column x's step `(xa, ya)` at heading `r` (`MAIN.C:85-98`, truncating):
/// `xa = (x·rcos + 160·rsin)/256`, `ya = (160·rcos2 − x·rsin2)/256`.
pub fn dirs(r: i32, x: i32) -> (i32, i32) {
    let sin = |at: i32| i32::from(SIN1024[(at & 1023) as usize]);
    let (rsin, rcos) = (sin(r), sin(r + 256));
    let (rsin2, rcos2) = (sin(r + 177), sin(r + 177 + 256));
    (
        (x * rcos + FORWARD * rsin) / 256,
        (FORWARD * rcos2 - x * rsin2) / 256,
    )
}

/// The generated `_@seekj` labels (`DOLOOP.C:89-160`): `0..64`, then
/// `64, 66, ..., 190`.
fn labels() -> impl Iterator<Item = usize> {
    (0..BAIL_HALVE).chain((BAIL_HALVE..BAIL).step_by(2))
}

/// One `add` of the swapped 16.16 form, with the carry out of bit 31.
fn add32(a: u32, b: u32) -> (u32, bool) {
    let sum = a.wrapping_add(b);
    (sum, sum < a)
}

/// `adc ax,imm`: the 16-bit add's own carry is discarded, as on the 8086.
fn adc_ax(ax: u16, imm: u16, carry: bool) -> u16 {
    ax.wrapping_add(imm).wrapping_add(u16::from(carry))
}

/// `adc ecx,imm; adc cx,0`: a 32-bit add with a carry in, and the carry out
/// lands back in the integer half.
fn adc_ecx(ecx: &mut u32, imm: u32, carry_in: bool) -> bool {
    let (sum, carry) = add32(*ecx, imm.wrapping_add(u32::from(carry_in)));
    let cx = adc_ax(sum as u16, 0, carry);
    *ecx = (sum & 0xFFFF_0000) | u32::from(cx);
    carry
}

/// `add eax, value; adc ax, addend`: the carry out of bit 31 goes back into
/// the integer half, which the next `add eax` reads.
fn add_eax(eax: &mut u32, value: u32, addend: u16) -> u16 {
    let (sum, carry) = add32(*eax, value);
    let ax = adc_ax(sum as u16, addend, carry);
    *eax = (sum & 0xFFFF_0000) | u32::from(ax);
    ax
}

/// The whole of `THELOOP.INC`, step for step, from vbuf row `row` with the
/// swapped ray direction `ray_dir` (`FIRST_RAY_DIR` for the original's
/// row 199).
///
/// `si`/`di` are the wave byte offsets and `xs`/`ys` the even-masked column
/// directions (`docol`'s `& 0xFFFE`). Each of the port's `bp −= 160` is
/// `row −= 1`; `col[row]` takes the port's `vbuf[bp]`. Nothing is painted
/// below `min_row`: the march returns when the next row would be.
#[allow(clippy::too_many_arguments)]
pub fn march(
    col: &mut [u8],
    waves: &Waves,
    mut si: u16,
    mut di: u16,
    xs: u16,
    ys: u16,
    row: usize,
    ray_dir: u32,
    min_row: usize,
) {
    let min_row = min_row as isize;
    let mut row = row as isize;
    let mut eax: u32 = 0;
    let mut ecx: u32 = ray_dir;
    // Paints `col[at]`, or reports that `at` is past `min_row`.
    let mut paint = |at: isize, dl: u8| -> bool {
        if at < min_row {
            return false;
        }
        col[at as usize] = dl;
        true
    };

    for j in labels() {
        let (xs, ys) = if j < BAIL_HALVE {
            (xs, ys)
        } else {
            (xs.wrapping_mul(2), ys.wrapping_mul(2))
        };
        si = si.wrapping_add(xs);
        let mut bx = waves.word(0, si) as u16;
        di = di.wrapping_add(ys);
        bx = bx.wrapping_add(waves.word(1, di) as u16);
        bx = bx.wrapping_add((i32::from(zwave(j)) - 240) as u16);
        let mut ax = eax as u16;
        if (ax as i16) < (bx as i16) {
            // `dl = (v & 0xFF) >> 1`. Over the tables' range v is −228..20,
            // so v ≥ 0 is exactly the wrap to the dark entries; it is
            // flagged in bit 7 ([`WRAPPED`]) for the raster (ruling SF7).
            let v = bx.wrapping_add((140 - j / 8) as u16) as i16;
            let dl = ((v as u8) >> 1) | if v >= 0 { WRAPPED } else { 0 };
            let l = wflip((j * 2560) as u32);
            loop {
                ax = add_eax(&mut eax, l, 0);
                if !paint(row, dl) {
                    return;
                }
                if (ax as i16) >= (bx as i16) {
                    // `_@seek1a`: the `adc ecx` carries the compare's CF,
                    // which a taken signed `jge` does not zero.
                    let cf = ax < bx;
                    adc_ecx(&mut ecx, 0x0A00_0000, cf);
                    row -= 1;
                    break;
                }
                ax = add_eax(&mut eax, l, 0);
                if !paint(row - 1, dl) {
                    return;
                }
                if (ax as i16) >= (bx as i16) {
                    // `_@seek2a`: a bare `add ecx`, then the `_@seek1a` `adc`.
                    row -= 1;
                    let (sum, carry) = add32(ecx, 0x0A00_0000);
                    ecx = sum;
                    adc_ecx(&mut ecx, 0x0A00_0000, carry);
                    row -= 1;
                    break;
                }
                ax = add_eax(&mut eax, l, 0);
                if !paint(row - 2, dl) {
                    return;
                }
                adc_ecx(&mut ecx, 0x1E00_0000, false);
                row -= 3;
                if (ax as i16) >= (bx as i16) {
                    break;
                }
                // `jmp _@hitj`
            }
        }
        // `_@seeko`
        let (sum, mut carry) = add32(eax, ecx);
        eax = sum;
        if j >= BAIL_HALVE {
            let (sum, carry2) = add32(eax, ecx.wrapping_add(u32::from(carry)));
            eax = sum;
            carry = carry2;
        }
        ax = adc_ax(eax as u16, 0xFFFF, carry);
        eax = (eax & 0xFFFF_0000) | u32::from(ax);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tables::SIN1024;

    #[test]
    fn wflip_swaps_the_halves() {
        assert_eq!(wflip(0xFFFA_EC00), 0xEC00_FFFA);
        assert_eq!(wflip(0), 0);
        assert_eq!(wflip(0x0000_0A00), 0x0A00_0000);
        assert_eq!(wflip(0x0000_0001), 0x0001_0000);
        assert_eq!(wflip((-(130i32 * 2560)) as u32), FIRST_RAY_DIR);
    }

    #[test]
    fn dirs_are_the_columns_steps() {
        assert_eq!(dirs(0, 0), (0, 74));
        // The port's `Coman::render` formula.
        let sin = |at: i32| i32::from(SIN1024[(at & 1023) as usize]);
        for r in [0, 12, 118, 165] {
            for x in [-80, 79] {
                let (rsin, rcos) = (sin(r), sin(r + 256));
                let (rsin2, rcos2) = (sin(r + 177), sin(r + 177 + 256));
                let want = (
                    (x * rcos + 160 * rsin) / 256,
                    (160 * rcos2 - x * rsin2) / 256,
                );
                assert_eq!(dirs(r, x), want, "r {r} x {x}");
            }
        }
    }

    #[test]
    fn the_march_stops_at_min_row() {
        let waves = crate::tables::Waves::load();
        let (xa, ya) = dirs(0, 0);
        let mut full = vec![0u8; 200];
        march(
            &mut full,
            &waves,
            0,
            0,
            xa as u16 & 0xFFFE,
            ya as u16 & 0xFFFE,
            199,
            FIRST_RAY_DIR,
            0,
        );
        assert!(full.iter().any(|&b| b != 0));
        let mut cut = vec![0u8; 200];
        march(
            &mut cut,
            &waves,
            0,
            0,
            xa as u16 & 0xFFFE,
            ya as u16 & 0xFFFE,
            199,
            FIRST_RAY_DIR,
            150,
        );
        assert!(cut[..150].iter().all(|&b| b == 0));
        assert_eq!(cut[150..], full[150..]);
    }
}
