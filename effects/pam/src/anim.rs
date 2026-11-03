//! The animation and its palette (spec §2): `OUT.ANI`'s 42 frames, of which
//! the loop draws 0–39, and `PAL.PAL`.
//!
//! Adapted from the port: `SecondRealityRust/bins/secondreality/src/parts/pam.rs`
//! (`ANI_FRAMES`, `DRAWN_FRAMES`, the frame checks in `prepare`).

use std::sync::OnceLock;

use anyhow::{Context, ensure};
use sr_assets::{Format, load_frames, pal};

/// `PAM/OUT.ANI`: the packed `PRAX4.FLI`, PAM's record stream.
pub const OUT_ANI: &[u8] = include_bytes!("../../../assets/PAM/OUT.ANI");
/// `PAM/PAL.PAL`: 256 six-bit entries (`ANIM.C:19-21`).
pub const PAL_PAL: &[u8] = include_bytes!("../../../assets/PAM/PAL.PAL");

/// The screen: 320 × 200 (`PAM/TWEAK.ASM:20`).
pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 200;
/// One page's pixels (`ANIM.C:44`).
pub const PIXELS: usize = WIDTH * HEIGHT;
/// The container's record chain: 42 frames (one more than the FLI header's 41).
pub const CONTAINER_FRAMES: usize = 42;
/// `OUTTAA.C:49` `if(f<=40)`: the frames the loop draws, 0–39.
pub const DRAWN_FRAMES: usize = 40;

/// Frames 0–39 of `load_frames(OUT_ANI, Format::Ani)`, each 320 × 200
/// indices. An error unless the container holds 42 frames of 320 × 200.
pub fn frames() -> anyhow::Result<Vec<[u8; PIXELS]>> {
    let all = load_frames(OUT_ANI, Format::Ani).context("decoding PAM/OUT.ANI")?;
    ensure!(
        all.len() == CONTAINER_FRAMES,
        "PAM/OUT.ANI holds {} frames; the container's record chain is {CONTAINER_FRAMES}",
        all.len()
    );
    all.iter()
        .enumerate()
        .take(DRAWN_FRAMES)
        .map(|(index, frame)| {
            ensure!(
                (usize::from(frame.width()), usize::from(frame.height())) == (WIDTH, HEIGHT),
                "PAM/OUT.ANI frame {index} is {}x{}, not {WIDTH}x{HEIGHT}",
                frame.width(),
                frame.height()
            );
            frame
                .pixels()
                .try_into()
                .with_context(|| format!("PAM/OUT.ANI frame {index}'s pixels"))
        })
        .collect()
}

/// [`frames`], decoded once and kept for the process.
pub fn drawn() -> &'static [[u8; PIXELS]] {
    static FRAMES: OnceLock<Vec<[u8; PIXELS]>> = OnceLock::new();
    // The embedded file is pinned by its SHA-256 (a test): it always decodes.
    FRAMES.get_or_init(|| frames().expect("PAM/OUT.ANI decodes (pinned by its SHA-256)"))
}

/// `PAL.PAL`, six-bit.
pub fn palette() -> [[u8; 3]; 256] {
    // The embedded file is pinned by its SHA-256 (a test): it always decodes.
    let base = pal::decode(PAL_PAL).expect("PAM/PAL.PAL is 768 six-bit bytes");
    std::array::from_fn(|i| base.entry(i as u8))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    pub(crate) fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Spec Appendix A: frame k's index plane is the port's block-1 `.idx` at
    /// boot 7708 + 4k (measured 2026-11-02, re-measured for this crate).
    pub(crate) const FRAME_SHA256: [&str; DRAWN_FRAMES] = [
        "e0f6aabe873ee016e5a99a0b08166d2f09458c8f4fbf4ce0fb2fdf36b1d1be3b",
        "243341f06473dd56218a1403ef1c9832b2d7cc3baa1ab0a09aa917e90b2c7ad4",
        "7a50b2babee3de113a97b36d1dba092d50c5bdc558844153bd41244cab1a8a0a",
        "6c51fef197067ea4da26dbf0393cd5a16eafb2fa2ec1c02c9b84a97f080b4bf0",
        "0646e8431383eda928391d2962ffb0913f1dd777888794ca4899d40845576a1d",
        "9e89ed1098cb93ffb08e9d790e902379595aae431b09670aa0d6eb893140266a",
        "456d032b46d56d46d6f277e0a1b2ae65e7db3fd3996e0ac5d61177c0a739bd55",
        "81601c85efd9d0bcaca4738f490a4ce2bbc6f0b950c0284514f9e0f39f36ec00",
        "c67e34a08704d3a2460c18ef96b48ea3133bf135e06fbf0132e53c92414584e0",
        "747a2d439cbf9d8dbebae4dc4b48a297854e3cf6ffc2a16940c25775e71719c4",
        "0c0f4b75603def34cdb11091ee447cbcd887bc208d6c52c0e8526c17d7795052",
        "3851a4e981756e57739dc4df34a10f03ef93d1194364dd030b4add131132c6f6",
        "adc2e59d526f16639d1452d85b6afe6c9511134d8ccfb3857c2fd9d5c70b1747",
        "2cf0875c313dba1dceeaa0f4f61386e96668a374ccf675be98d9ec8fbfabfe3b",
        "86dd3949420ec9fed6f130d4b0068a6578cbefb32279337fa7207a7adce3a2f0",
        "551d68c0562a5b5caa7a48d9294cd09b6b1bc4b2becc5bc71de704affd7b1674",
        "23b8a5a10f24b34a8a8fcdc2a819bbc5b5f26c2b0d7a85af857bf3f8a6c4e855",
        "67b0d90aed55846f096bb4f36942d3c5eb4fac0f1a77f36388ff12eb5eb479d4",
        "9ff83bd297da76f25360b13230e9e72884beb6b7ac84b7afa234c121ee401910",
        "2194c776de04fe09a281adfde66032ee2d6a627ec01b8dd9e670093ae5ffdb1c",
        "4e8df8ecd228c163f2754290e9f9a1d68d8041d0dc8c54e5d6b947ba62576a8a",
        "655a6ea6cdf90233e4373798ddce5578fee8164cb7fc1cb33f7ee62b82c42ea9",
        "70c782fbbea0a393c60bd7362bfb5a1d7e96b4223c516ef5dd97b7b911d1a2b9",
        "95ff1e98c9595757e53710e878b8aed1a503df0da92aba413413341e6614ce79",
        "2a476a3a032753f2c3328b0a33d9e50323459b230125b9de97b60e3e4b6fd578",
        "570958086fbd1e2fb6c872e2e31e5dab0e682f151c5c2259d067bf3271033d85",
        "18aeb4df7c479708f998d826f1ab70886f6ad85e0d9865777bc5bea7f5166117",
        "714b5e3893ca22b62ac0e489ac66835694dc4982e7783be74c4a337f755c44b1",
        "68d0bebefd2741d522ca373db255fa52a15b19611768aea9ce8cea12ac8c9fa8",
        "50c7eb28e1c2af450afaec881a37630716707038668244f07e96f3d6ec726bc4",
        "60b24882fc723a7d59c9945f1508957ea08da66811471f1504c2a4744b4756f0",
        "d4517d89317358e8daab8dfb4bbbb5c3232950c52ab2edd3a92309efcbcda85e",
        "f986a255780642fb36399e7515f0baddc2f01a16216cdc92a2c47f50550d9736",
        "5947721e42f4af70d86604612ea51ca31b7eec939d4e486a24956f7db9ebc33d",
        "d4b97505165fcce06857b1fe49f8545fdd663d65560a3d6724bc8a14b13cbf3e",
        "693ebde6793d76d207e866716358d4e588c23d16b6c46ffb32601e57057501eb",
        "d9797cfd990fd43d7f52a69dbaeedb195c756259e30d112b6063a9df376decd1",
        "a4d1d3356e173074ed9437347843f4449c3fec1ab8e658e1e756db2226038150",
        "f5480708df91e4eb59ad2cd9b9490f5bb1753f074d2b007d4fb19f6382068496",
        "95dd56f93896f89fe2bd44d9d98d9102d17b092a03f511112b669bd4148b1fe9",
    ];

    /// Spec §2: the embedded assets are the port's, byte for byte.
    #[test]
    fn the_assets_are_the_ports() {
        assert_eq!(OUT_ANI.len(), 324_625);
        assert_eq!(
            sha(OUT_ANI),
            "321d1142c5410bb0523787470a52651e282f92e76c89795c0b33d59c57c9c458"
        );
        assert_eq!(PAL_PAL.len(), 768);
        assert_eq!(
            sha(PAL_PAL),
            "cb8c0d48b62cd9fb9a96b63a30967d2243e8b035deec39efaffcdd68dc75de00"
        );
    }

    /// The port's `prepare`: 42 frames of 320 × 200 decoded; the loop keeps 40.
    #[test]
    fn forty_two_frames_decode_and_forty_are_kept() {
        let all = load_frames(OUT_ANI, Format::Ani).unwrap();
        assert_eq!(all.len(), CONTAINER_FRAMES);
        for frame in &all {
            assert_eq!((frame.width(), frame.height()), (320, 200));
        }
        let kept = frames().unwrap();
        assert_eq!(kept.len(), DRAWN_FRAMES);
        for (k, frame) in kept.iter().enumerate() {
            assert_eq!(&frame[..], all[k].pixels(), "frame {k}");
        }
    }

    /// Spec Appendix A: every drawn frame is the port's index plane.
    #[test]
    fn the_frames_are_the_ports_index_planes() {
        let kept = frames().unwrap();
        let got: Vec<String> = kept.iter().map(|f| sha(f)).collect();
        for (k, (got, want)) in got.iter().zip(FRAME_SHA256).enumerate() {
            assert_eq!(got, want, "frame {k}");
        }
    }

    #[test]
    fn the_palette_is_pal_pal_six_bit() {
        let p = palette();
        for (i, rgb) in p.iter().enumerate() {
            assert_eq!(&rgb[..], &PAL_PAL[3 * i..3 * i + 3], "entry {i}");
            assert!(rgb.iter().all(|&v| v <= 63));
        }
    }
}
