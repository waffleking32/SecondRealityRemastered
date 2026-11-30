//! The CPU classic frame (spec §4.4): the original's 320 × 400 screen as 8-bit RGB,
//! round(v·255/63) of its 6-bit DAC values, which is what the port's `.rgb` dumps hold.
//!
//! The colour rules are the port's `bins/secondreality/src/parts/alku.rs`
//! (`build_ramps`/`take_palette`: `fade2` for the cards, `palette2` for the batches;
//! `CopperState::slot0`'s 8.8 picture fade; `dofade_step`'s 8.8 add of a signed delta).

use crate::Data;
use crate::text::{HEIGHT, WIDTH};
use crate::timeline::{self, AlkuState};
use landscape::panorama::{BAND_ROWS, SHIPPED_PALETTE_ENTRIES, WIDTH as PANORAMA_WIDTH, to_8bit};
use srr_core::Style;

/// The text colours T₁, T₂, T₃ per channel, 6-bit: the release's grey palette
/// entries 1–3 ([`SHIPPED_PALETTE_ENTRIES`]).
pub const TEXT_LEVELS: [i32; 3] = {
    let e = SHIPPED_PALETTE_ENTRIES;
    [e[0].1[0] as i32, e[1].1[0] as i32, e[2].1[0] as i32]
};
/// The band's first screen line; the band is lines 50–349, two lines per row.
pub const BAND_TOP: usize = 50;

/// A card's level-`level` value at classic step `a6` (spec §4.4): ⌊T·a/64⌋ fading in
/// and holding, ⌊T·(64 − a)/64⌋ fading out (so its a = 0 is the full T, the flash).
pub fn card_value(level: u8, a6: u32, fading_out: bool) -> u8 {
    let t = TEXT_LEVELS[usize::from(level) - 1];
    let a = if fading_out {
        64 - a6 as i32
    } else {
        a6 as i32
    };
    (t * a / 64) as u8
}

/// The picture's 6-bit value `p` at fade step `k`: ⌊p·k/128⌋.
pub fn picture_value(p: u8, k: u32) -> u8 {
    (u32::from(p) * k / 128) as u8
}

/// A batch's level-`level` text over the picture value `p` at step `j` (0–64):
/// q = ⌊(T·63 + p·(63 − T))/64⌋ (`palette2`), then p + ⌊4·(q − p)·j/256⌋ with floor
/// division, since q − p can be negative.
pub fn text_value(level: u8, p: u8, j: u32) -> u8 {
    let t = TEXT_LEVELS[usize::from(level) - 1];
    let p = i32::from(p);
    let q = (t * 63 + p * (63 - t)) / 64;
    (p + (4 * (q - p) * j as i32).div_euclid(256)) as u8
}

/// The classic frame at whole tick `t`: 320 × 400 RGB, row-major.
pub fn rgb(data: &Data, t: i64) -> Vec<u8> {
    let mut out = vec![0u8; WIDTH * HEIGHT * 3];
    match timeline::at(t as f64, Style::Classic) {
        AlkuState::Black => {}
        AlkuState::Card {
            card,
            a6,
            fading_out,
            ..
        } => {
            let mask = &data.masks[card];
            for (px, &level) in out.as_chunks_mut::<3>().0.iter_mut().zip(mask) {
                if level > 0 {
                    px.fill(to_8bit(card_value(level, a6, fading_out)));
                }
            }
        }
        AlkuState::Landscape { o, k, text, .. } => {
            let o = o as usize;
            let text = text.map(|(n, j, _)| (&data.masks[3 + n], j));
            for l in BAND_TOP..BAND_TOP + 2 * BAND_ROWS {
                let row = (l - BAND_TOP) / 2;
                for x in 0..WIDTH {
                    let column = (x + o).min(PANORAMA_WIDTH - 1);
                    let entry = data.panorama.palette[usize::from(data.panorama.at(column, row))];
                    let level = text.map_or(0, |(mask, _)| mask[l * WIDTH + x]);
                    let px = &mut out[(l * WIDTH + x) * 3..][..3];
                    for (d, &c) in px.iter_mut().zip(&entry) {
                        let p = picture_value(c, k);
                        let v = match text {
                            Some((_, j)) if level > 0 => text_value(level, p, j),
                            _ => p,
                        };
                        *d = to_8bit(v);
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Spec §5: the port's `.rgb` SHA-256 at boot 404 + t, from
    /// `secondreality --part alku --headless --no-audio --dump-frames …`
    /// (re-measured 2026-11-02 from a fresh dump).
    const FRAMES: [(i64, &str); 19] = [
        (
            0,
            "fec9afb531a8e036eba1d81651896e1b2c1f78b0234dbadc8e7549563f09407b",
        ),
        (
            1138,
            "446a416680bc178a598e553df8195c962575f22628d58a98d15911f14841b1a8",
        ),
        (
            1296,
            "6a27ec502abe606d39c25af842594335fb71d30e14a1f245e9492f3b4148cebe",
        ),
        (
            1500,
            "9df0d0e087558f22a65cfec82e7ed94ba25504963b0f214eb0346115eb7c60db",
        ),
        (
            1526,
            "5ca8d43534c3dca8ddcb53cc77491f14228c4a335bf047314e35d28078e3cbae",
        ),
        (
            1896,
            "6a2de862df8de9a3d772813c91ec373d93da75b578c46f8386cef8bcdceabd46",
        ),
        (
            2296,
            "5e3c38846788c1cc4d8d23c65dfdb620779d9691b598e97ee2d79a3f4f0f0bd3",
        ),
        (
            2672,
            "01f9ea4972cc20531452e628b9c3fb0f237603d73486ef80588fc4cc02b6389a",
        ),
        (
            2746,
            "dcf1b5dde174eae82f3f29030925a86d02d169da942ee22f9853f8e87c76d5c3",
        ),
        (
            2797,
            "ee6184e648d9df69de43a09fcde91e3c8aaf2b8f1d37e809a7fce9b360fcc7eb",
        ),
        (
            3096,
            "299e082cfc21809b1a560c2c0b7cec3be6432cd8a52b27f02c2b5662c0b5c573",
        ),
        (
            3426,
            "678e61699b4d555c68365e2c837d7a4dbb2824b7b92cc588774ddcb223b01d8d",
        ),
        (
            3596,
            "17b3f115fdf0708245a0a817fbe5bcb39508a86682578bb78514ad4c6a66ca8d",
        ),
        (
            3696,
            "464856fb7da14b856031af0fbbb501766fcf37f4a59fbaadc36a0855a7f03256",
        ),
        (
            4096,
            "97fb58c18315ab4ef1eeb6c178e073b0a101eddc35c509d763b4795df009aea3",
        ),
        (
            4596,
            "f1909d2542987c42e880ab6da77e8b950e3a205c857f5284c0b3d5d2a72e97a2",
        ),
        (
            5196,
            "d3922e1984b5d3ba29d521e99bd510b89bb2ee4a270e93a7408cedcbaccf8cf3",
        ),
        (
            5496,
            "9ac2768b3dcaad44bec5f3a6b332201e69ec794963213ec5bad3d511f90b09b6",
        ),
        (
            5548,
            "df3275adb3c1fb19d785d9ef23f80425823c40d5292390758ff1f68092144355",
        ),
    ];

    #[test]
    fn the_reference_is_the_ports_frames() {
        let data = Data::load().unwrap();
        let wrong: Vec<_> = FRAMES
            .iter()
            .filter(|&&(t, hash)| sha(&rgb(&data, t)) != hash)
            .map(|&(t, _)| t)
            .collect();
        assert!(
            wrong.is_empty(),
            "frames that differ from the port: {wrong:?}"
        );
    }

    #[test]
    fn the_end_is_u2as_page() {
        let data = Data::load().unwrap();
        let end = rgb(&data, timeline::END);
        // The port's boot 5953 equals this in every pixel except line 399, where its
        // closing routine's compaction leaves 224 non-black pixels for one frame
        // (measured: blacking that line in the dump gives this hash). Not modelled.
        assert_eq!(
            sha(&end),
            "1e32279422c09e7a185bc13fb6295286a4f4e9df8c2eccd55d8cf0fefc22c4b4"
        );
        let page = landscape::panorama::page_rgb(&data.panorama, 320);
        let line = WIDTH * 3;
        for (y, page_row) in page.chunks_exact(line).enumerate() {
            assert_eq!(&end[2 * y * line..][..line], page_row, "line {}", 2 * y);
        }
        // And it holds.
        assert_eq!(rgb(&data, 5551), end);
        assert_eq!(rgb(&data, 6000), end);
    }

    #[test]
    fn the_colour_rules() {
        // The hold is 62/29/9 and the flash is the full T.
        assert_eq!([1, 2, 3].map(|l| card_value(l, 63, false)), [9, 29, 62]);
        assert_eq!([1, 2, 3].map(|l| card_value(l, 0, true)), [10, 30, 63]);
        // Text is invisible at j = 0, and floors downward when q < p (T = 10 over 63).
        assert_eq!(text_value(1, 63, 0), 63);
        assert_eq!(text_value(1, 63, 64), 62);
        assert_eq!(text_value(1, 63, 1), 62);
        assert_eq!(picture_value(63, 128), 63);
        assert_eq!(picture_value(63, 2), 0);
    }
}
