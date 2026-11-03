//! The classic CPU picture (spec §4.4): the 320 × 200 page and its RGB at a
//! whole tick from the gate, which the port's block-1 dumps pin (Appendix A).
//! The hold (ticks 0–195) is `landscape`'s page, not PAM's.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/pam.rs`
//! (`setup`'s clear, `step`'s frame and queued copy) and its dump format
//! (`.idx`, and `.rgb` as round(v·255/63)).

use std::sync::OnceLock;

use landscape::panorama::to_8bit;

use crate::anim::{self, PIXELS};
use crate::timeline::{GATE, classic_frame};
use crate::wash::{classic_copy, copy};

/// The drawn frames, decoded once.
fn frames() -> &'static [[u8; PIXELS]] {
    static FRAMES: OnceLock<Vec<[u8; PIXELS]>> = OnceLock::new();
    FRAMES.get_or_init(|| anim::frames().expect("PAM/OUT.ANI decodes (pinned by its SHA-256)"))
}

/// A page's 320 × 200 indices.
pub type Indices = Box<[u8; PIXELS]>;
/// A page's 8-bit RGB, 320 × 200 × 3.
pub type Rgb = Box<[u8; 3 * PIXELS]>;

/// The classic page at whole tick `tick`: its indices and its RGB (8-bit,
/// round(v·255/63) of the tick's copy). `None` before the gate: the hold is
/// U2A's landscape page. Boxed: the pair is 256 KB.
pub fn page(tick: i64) -> Option<(Indices, Rgb)> {
    if tick < GATE {
        return None;
    }
    // `setup`'s mode set clears the page to index 0 until step 1 draws.
    let indices: &[u8] = classic_frame(tick).map_or(&[0; PIXELS], |k| &frames()[k]);
    let colours = copy(classic_copy(tick)).map(|rgb| rgb.map(to_8bit));
    let rgb: Vec<u8> = indices
        .iter()
        .flat_map(|&i| colours[usize::from(i)])
        .collect();
    Some((boxed(indices.to_vec()), boxed(rgb)))
}

/// A vector of exactly `N` bytes as a boxed array, without a stack copy.
fn boxed<const N: usize>(v: Vec<u8>) -> Box<[u8; N]> {
    v.into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!("the page is {N} bytes"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::anim::tests::{FRAME_SHA256, sha};
    use crate::timeline::FIRST_DRAW;
    use landscape::Panorama;
    use landscape::panorama::page_rgb;

    /// U2A's page through HOI's palette offset at 192: the port's RGB at
    /// every tick 0–195 (all 196 dumps are this page).
    const HOLD_RGB: &str = "0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6";
    /// The flat white of copy 63 over index 0 (and frames 0 and 39).
    const WHITE_RGB: &str = "1fef46de229b96373d36639c7250856afa2d5b39c1401a2f4d55511cd597aee0";
    /// The cleared page's `.idx` at 196–199.
    const CLEARED_IDX: &str = "4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74";

    #[test]
    fn the_hold_is_landscapes_page_and_not_pams() {
        for t in [0, 100, 195] {
            assert!(page(t).is_none(), "tick {t}");
        }
        let rgb = page_rgb(&Panorama::decode().unwrap(), 320);
        assert_eq!(rgb.len(), 3 * PIXELS);
        assert_eq!(sha(&rgb), HOLD_RGB);
    }

    /// Spec Appendix A: the port's `.rgb` at boot 7508 + t.
    #[test]
    fn the_rgb_is_the_ports() {
        let want = [
            (196, WHITE_RGB),
            (200, WHITE_RGB),
            (
                201,
                "af29abe339b9f4f574d3784fbcb135b61290ec6aa59e5c4f240822d893a5d497",
            ),
            (
                205,
                "12afb7e5f147a537fd2be077c770d4f3ea2e78cc53bd12f173fd9e591e955070",
            ),
            (
                221,
                "9db100c9534fa43e2f1aefa966ab02f2625c5f5f6dd132a92848e01163bd3459",
            ),
            (
                225,
                "321750d70636de24e2dd0f14164f0570f674aef05fbb02880b00a4c72f8167e0",
            ),
            (
                252,
                "5106c27c92e3ddd9922758eaa8fecc1936363dcf8d20c24b862c5a28bd8c2c40",
            ),
            (
                292,
                "3983fbe168fbf9fa9dde836c1e9780758022699f25288f10ec973a80517930d6",
            ),
            (
                321,
                "bcc5d5d77622092677f811ab91fe455a1ba57cfa3fd7b1996e846d7993349be3",
            ),
            (
                357,
                "644acaf305d912309e08d1fd2c4768e9af01d59eaef77a71e0f2aefc94d24025",
            ),
            (361, WHITE_RGB),
            (376, WHITE_RGB),
        ];
        let mut failed = Vec::new();
        for (t, want) in want {
            let (_, rgb) = page(t).unwrap();
            let got = sha(&rgb[..]);
            if got != want {
                failed.push((t, got));
            }
        }
        assert!(
            failed.is_empty(),
            "ticks that differ from the port: {failed:?}"
        );
    }

    /// Spec §5: the index plane equals the port's `.idx` at every tick
    /// 196–376: the cleared page to 199, then frame ⌊(t − 200)/4⌋ capped at 39.
    #[test]
    fn the_index_plane_is_the_ports_every_tick() {
        let mut failed = Vec::new();
        for t in GATE..=376 {
            let (idx, rgb) = page(t).unwrap();
            let got = sha(&idx[..]);
            let ok = if t < FIRST_DRAW {
                got == CLEARED_IDX && idx.iter().all(|&i| i == 0)
            } else {
                let k = ((t - FIRST_DRAW) / 4).min(39) as usize;
                got == FRAME_SHA256[k]
            };
            if !ok {
                failed.push(t);
            }
            // The RGB is the index plane through the tick's copy.
            let c = copy(classic_copy(t));
            for (i, &v) in idx.iter().enumerate() {
                let want = c[usize::from(v)].map(to_8bit);
                assert_eq!(rgb[3 * i..3 * i + 3], want, "tick {t} pixel {i}");
            }
        }
        assert!(
            failed.is_empty(),
            "ticks that differ from the port: {failed:?}"
        );
    }
}
