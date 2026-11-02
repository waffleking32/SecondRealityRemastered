//! TUNNELI's three tables, computed from their generators (spec §4.1) and
//! verified against the shipped `SINIT.DAT` and `TUNNEL.DAT`.
//!
//! Adapted from the port's `bins/secondreality/src/parts/tunneli.rs` (`init`,
//! which loads the two files and computes `sade` at `TUN10.PAS:148`) and the
//! original generators `TUNNELI/SINGEN.PAS` and `TUNNELI/BALLGEN2.PAS`. The
//! generators' Turbo Pascal `round` runs on the 8087, whose `FISTP` rounds
//! half to even: with half away from zero, 286 of `TUNNEL.DAT`'s words differ.
//! Each expression keeps the source's operation order, in `f64`.

use std::f64::consts::PI;
use std::sync::OnceLock;

/// `sinit : array[0..4096] of word`.
pub const SINIT_LEN: usize = 4097;
/// `cosit`, the 2,048 words `TUN10.PAS:103` copies.
pub const COSIT_LEN: usize = 2048;
/// `pcalc : array[0..137, 0..63]`.
pub const PCALC_ROWS: usize = 138;
/// Dots on every ring's ellipse.
pub const DOTS: usize = 64;

/// One ellipse: 64 `(x, row)` dots in table order.
pub type Ellipse = [[i16; 2]; DOTS];

/// Pascal's `round` on the 8087, stored into a word and read back as `i16`.
fn r(v: f64) -> i16 {
    v.round_ties_even() as i64 as u16 as i16
}

/// `SINGEN.PAS`: `Sinit[x] := round(sin((x)/128*pi)*((x*3) div 128))`.
pub fn sinit() -> [i16; SINIT_LEN] {
    std::array::from_fn(|x| r((x as f64 / 128.0 * PI).sin() * ((x * 3) / 128) as f64))
}

/// `SINGEN.PAS`: `Cosit[x] := round(cos((x)/128*pi)*((x*4) div 64))`.
pub fn cosit() -> [i16; COSIT_LEN] {
    std::array::from_fn(|x| r((x as f64 / 128.0 * PI).cos() * ((x * 4) / 64) as f64))
}

/// `BALLGEN2.PAS`: for z = 10..=147, `pcalc[z-10][a]` is
/// `(160 + round(sin(a*pi/32)*round(z*1.7)), 100 + round(cos(a*pi/32)*z))`.
pub fn pcalc() -> Vec<Ellipse> {
    (0..PCALC_ROWS)
        .map(|row| {
            let z = (row + 10) as f64;
            std::array::from_fn(|a| {
                let t = a as f64 * PI / 32.0;
                let x = 160i16.wrapping_add(r(t.sin() * r(z * 1.7) as f64));
                let y = 100i16.wrapping_add(r(t.cos() * z));
                [x, y]
            })
        })
        .collect()
}

/// `TUN10.PAS:148` `sade[z] := 16384 div ((Z*7)+95)`, at any depth:
/// `⌊16384 / (7d + 95)⌋`, the `pcalc` row of a ring at depth `d`.
pub fn sade(d: f64) -> i32 {
    (16384.0 / (7.0 * d + 95.0)).floor() as i32
}

/// The three tables, built once.
#[derive(Debug)]
pub struct Tables {
    pub sinit: [i16; SINIT_LEN],
    pub cosit: [i16; COSIT_LEN],
    pub pcalc: Vec<Ellipse>,
}

/// The tables, computed on first use.
pub fn tables() -> &'static Tables {
    static TABLES: OnceLock<Tables> = OnceLock::new();
    TABLES.get_or_init(|| Tables {
        sinit: sinit(),
        cosit: cosit(),
        pcalc: pcalc(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TUNNEL_DAT: &[u8] = include_bytes!("../../../assets/TUNNELI/TUNNEL.DAT");
    const SINIT_DAT: &[u8] = include_bytes!("../../../assets/TUNNELI/SINIT.DAT");

    fn words(bytes: &[u8]) -> Vec<i16> {
        let (pairs, rest) = bytes.as_chunks::<2>();
        assert!(rest.is_empty());
        pairs.iter().map(|&w| i16::from_le_bytes(w)).collect()
    }

    #[test]
    fn the_tables_are_the_shipped_files() {
        let s = words(SINIT_DAT);
        assert_eq!(s.len(), 6146);
        assert_eq!(&sinit()[..], &s[..4097]);
        assert_eq!(&cosit()[..], &s[4097..6145]);

        let t = words(TUNNEL_DAT);
        let p = pcalc();
        assert_eq!(p.len(), 138);
        let flat: Vec<i16> = p.iter().flatten().flatten().copied().collect();
        assert_eq!(flat.len(), 17_664);
        assert_eq!(flat, t);

        // The z = 25 tie: R(42.5) = 42 half to even; half away would give 203.
        assert_eq!(p[15][16], [202, 100]);
        assert_eq!(p[25][0], [160, 135]);
        assert_eq!(p[25][16], [220, 100]);
        assert_eq!(p[133][16], [403, 100]);

        assert_eq!(sade(4.0), 133);
        assert_eq!(sade(5.0), 126);
        assert_eq!(sade(80.0), 25);

        let t = tables();
        assert_eq!(t.sinit, sinit());
        assert_eq!(t.cosit, cosit());
        assert_eq!(t.pcalc, pcalc());
    }
}
