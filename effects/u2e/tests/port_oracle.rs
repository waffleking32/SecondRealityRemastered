//! The exact port oracle (spec §5): the CPU reference's pages and classic's
//! fade against the SHA-256 of the port's `--part u2e` dumps
//! (`secondreality --part u2e --headless --no-audio --dump-frames <698+2s>`).

use sha2::{Digest, Sha256};
use u2e::extended::Extended;
use u2e::reference;
use u2e::replay::Replay;
use u2e::scene::{Scene, load};
use u2e::timeline::fade_dac;

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn build() -> (Scene, Extended) {
    let scene = load().unwrap();
    let extended = Extended::new(&Replay::new(&scene));
    (scene, extended)
}

/// Spec §5's state table: state s shows at boot 698 + 2s.
const STATES: [(u32, &str); 9] = [
    (
        1,
        "09697f9f4f41b86a90725dc02c5f656a0297b5b717de53aa9621d0ccb73ea6f7",
    ),
    (
        151,
        "0fc25e4a4c5f5cb4225f31940e74f50cf5923ac1be38bc91f6e6c895fb96274a",
    ),
    (
        451,
        "02d8e813e8099bc64c008573eaddaff109291852473241d79c8c78908b19ae7a",
    ),
    (
        951,
        "8b5d7ab9f8c22c5944140020f6df5b74fa3f526d158160a2b955b8fd6ffac055",
    ),
    (
        1_000,
        "cdb03f87a61b4f68c8263e899f035abfe0a91937ed0f45c49d90bcd79da4b9c8",
    ),
    (
        1_151,
        "3d0aa80607bcc98f5a7b5e3eab36d431c9b4e21b9f57da99f01b9f2e5bad104c",
    ),
    (
        1_451,
        "d287ac4f72ef46f298d356248fd822fa67f9204c5ce1ba599616d1ec2112037d",
    ),
    (
        1_700,
        "5102f5be7e43ef3d3b00ef36b7ee16d95a8b9d5866b1f4b554bb42b649413322",
    ),
    (
        1_801,
        "5f6d0c6a49fe48b88d18e57f554bd4bb548813859a0ca1d6dc956c37c61fa354",
    ),
];

#[test]
fn the_reference_matches_the_ports_frames() {
    let (scene, ext) = build();
    let mut failed = Vec::new();
    for (s, expected) in STATES {
        let page = reference::frame(&scene, &ext, s);
        assert_eq!(page.len(), 64_000);
        let got = sha(&page);
        if got != expected {
            failed.push((s, got));
        }
    }
    assert!(
        failed.is_empty(),
        "states that differ from the port: {failed:?}"
    );
}

/// Not in spec §5's table: at state 1030 (boot 2758) the `s01` name hack
/// changes the picture (state 1000's draws `s01` last either way). Without
/// the hack the page's SHA-256 is `ddfe62c8…`; the port's dump, made with
/// `--dump-frames 2758`, is this one.
#[test]
fn the_name_hack_shows_in_the_ports_frame() {
    let (scene, ext) = build();
    assert_eq!(
        sha(&reference::frame(&scene, &ext, 1_030)),
        "5dcd0b55773d22e51bf33741992774e585ccfe881d8841fc0df01db27be05626"
    );
}

#[test]
fn the_fade_matches_the_ports_rgb() {
    let (scene, ext) = build();
    let page = reference::frame(&scene, &ext, 1_801);
    for (n, expected) in [
        (
            0,
            "f2fc45d7bdd87afaac8a47b842b02e0f995ce7f02df900268fe818391bcd0423",
        ),
        (
            8,
            "5dfdcb08a967683aebe75cacbe33f1e1e96b85154c9eab60c2d90fbac3be66a4",
        ),
        (
            16,
            "20f3d62fced3ac8938933a1f3aca1dbe92b058808f88bdea2937ce5d788f9df8",
        ),
    ] {
        let rgb = reference::rgb(&page, &fade_dac(n));
        assert_eq!(rgb.len(), 192_000);
        assert_eq!(sha(&rgb), expected, "fade step {n}");
    }
}
