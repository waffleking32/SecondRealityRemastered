//! Classic's 320×200 index frame at a whole tick: the port's frame, the
//! oracle the hash tests check (spec §4.2–§4.5).
//!
//! Adapted from the port's `bins/secondreality/src/parts/lnszoom.rs`
//! (`frame`): the wipe in closed form, and the lens as one clean
//! `draw_lens` over `back` (spec §4.3: equal to the port's frame at all 715
//! lens frames). The rotozoomer is Task 3's: it is black here for now.

use crate::data::{HEIGHT, MEMORY, PICTURE_BYTES, WIDTH, data};
use crate::lens::draw_lens;
use crate::timeline::{Phase, phase_at};
use crate::wipe::classic_span;

/// The port's 64,000-byte index frame at whole tick `tick`.
pub fn classic_frame(tick: i64) -> Vec<u8> {
    let d = data();
    match phase_at(tick) {
        Phase::Black | Phase::Rot { .. } => vec![0; PICTURE_BYTES],
        Phase::Face => d.picture.clone(),
        Phase::Wipe { n } => {
            let mut frame = vec![0; PICTURE_BYTES];
            for b in 0..HEIGHT {
                let (lo, hi) = classic_span(b as u32, n);
                let (lo, hi) = (lo.max(0), hi.min(WIDTH as i32 - 1));
                if lo <= hi {
                    let row = b * WIDTH;
                    let span = row + lo as usize..=row + hi as usize;
                    frame[span.clone()].copy_from_slice(&d.picture[span]);
                }
            }
            frame
        }
        Phase::Lens { f } => {
            let mut video = Box::new([0u8; MEMORY]);
            video.copy_from_slice(&d.back);
            let [x, y] = d.path1[f as usize];
            draw_lens(&mut video, &d.back, &d.tables, i32::from(x), i32::from(y));
            video[..PICTURE_BYTES].to_vec()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::data;
    use crate::palette::{classic_palette, to_rgb8};
    use sha2::{Digest, Sha256};

    fn hex(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn rgb(tick: i64) -> Vec<u8> {
        let pal = classic_palette(tick);
        classic_frame(tick)
            .iter()
            .flat_map(|&i| pal[usize::from(i)].map(to_rgb8))
            .collect()
    }

    /// Spec §5.1's `.idx` rows for the face phases.
    const IDX: [(i64, &str); 7] = [
        (
            20,
            "df14901d8ff237e7d1b5e7b2b6b3277cc9fc3847ff40b1127bdad1dafe498f3a",
        ),
        (
            300,
            "3e9096ad0f80064df39ddba41bb96a0dc643ffeb2ec23a126cd8413a34aab348",
        ),
        (
            500,
            "5ff55fbc38c9141d2cac0597774059efb0d79b6ab791cb97c3ad16333db43f61",
        ),
        (
            530,
            "944ab44ad9f2143af40e7d36532961274f8409d43e31bea6bd0190ef1bb76859",
        ),
        (
            1000,
            "597de43a185c4e04a6992bd5180148e5efe40850c8aa088ac57f93bc8235cc16",
        ),
        (
            1140,
            "5167a8fb47b2352a5d0672614e2dc9d6822f4a2fabe9533455f0844f4cc3c315",
        ),
        (
            1141,
            "3e9096ad0f80064df39ddba41bb96a0dc643ffeb2ec23a126cd8413a34aab348",
        ),
    ];
    const RGB: [(i64, &str); 2] = [
        (
            500,
            "726a1b80433c33ee894c768780646c909e5afbcbff02ac28d2bccc84971c61cc",
        ),
        (
            530,
            "304b3dd0047b21003b65a994b9697ecefd951e87699e4315c9f6876bf92895e0",
        ),
    ];
    /// Spec §5.1's rotozoomer rows: Task 3's.
    const ROT_IDX: [(i64, &str); 9] = [
        (
            1196,
            "18a95ad8f79a5c5fd69593764488a43c6ed3c7515f8789e271813fa417997908",
        ),
        (
            1500,
            "e474515006301f72b1465d797c2e6ebabb9c8892c8185f9321aa5e8b92820726",
        ),
        (
            1748,
            "f763ef1a6d7cb89bf38627afc1a12046d12cc4e71e06e6fdbea2f18d86e109d5",
        ),
        (
            1860,
            "11042d5abaddd88adf4c07df6834db16addd1abcbc2a4852445d67c0cc5a51d7",
        ),
        (
            2448,
            "73db1821a5b9a2fc904df49a98730e2dc1f04c1f42ac8220f66c0b0911a8e5bf",
        ),
        (
            3000,
            "72cac98a76fe034e7275464d96a3b4e5e7a99dc47faa84eb04ec31c78fb71dfa",
        ),
        (
            3056,
            "4f7988030a00d082fe445e00a2ac5dab502300ff1b80e8592dd569867b60ef74",
        ),
        (
            3100,
            "5815021a06552328f672296742cb9ce8f1c5632b2b489f3de0b30854e1c51264",
        ),
        (
            3193,
            "539421148beadd36a7c614cecb009dee0e8416759756825c6719b5eaecdf8e5e",
        ),
    ];
    const ROT_RGB: [(i64, &str); 4] = [
        (
            1196,
            "20f3d62fced3ac8938933a1f3aca1dbe92b058808f88bdea2937ce5d788f9df8",
        ),
        (
            1198,
            "40351bd1402737c227e1329825e74b9ab4333cbc7ac2cd6d242feb6ab6dcad68",
        ),
        (
            3069,
            "65d2d41d33644f78533383a5ccec39f9edba9f19912e484ff1246fbedf67f841",
        ),
        (
            3193,
            "20f3d62fced3ac8938933a1f3aca1dbe92b058808f88bdea2937ce5d788f9df8",
        ),
    ];

    #[test]
    fn classic_matches_the_ports_hashes() {
        for (tick, want) in IDX {
            assert_eq!(hex(&classic_frame(tick)), want, ".idx at tick {tick}");
        }
        for (tick, want) in RGB {
            assert_eq!(hex(&rgb(tick)), want, ".rgb at tick {tick}");
        }
    }

    #[test]
    #[ignore = "Task 3: the rotozoomer"]
    fn classic_matches_the_ports_rotozoomer_hashes() {
        for (tick, want) in ROT_IDX {
            assert_eq!(hex(&classic_frame(tick)), want, ".idx at tick {tick}");
        }
        for (tick, want) in ROT_RGB {
            assert_eq!(hex(&rgb(tick)), want, ".rgb at tick {tick}");
        }
    }

    #[test]
    fn the_lens_frames_are_clean_draws() {
        assert_eq!(classic_frame(1141), classic_frame(300));
        assert_eq!(classic_frame(300), data().picture);
        let lens = |tick| classic_frame(tick).iter().filter(|&&v| v >= 64).count();
        assert_eq!(lens(1000), 9_451);
        assert_eq!(lens(474), 44);
        assert_eq!(lens(1140), 79);
    }

    #[test]
    fn black_and_the_rotozoomer_placeholder_are_64000_bytes() {
        assert!(classic_frame(-1).iter().all(|&v| v == 0));
        assert!(classic_frame(1195).iter().all(|&v| v == 0));
        assert_eq!(classic_frame(1195).len(), 64_000);
    }
}
