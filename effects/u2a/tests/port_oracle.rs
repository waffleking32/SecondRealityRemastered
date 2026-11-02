//! The exact port oracle (spec §5): the CPU reference's pages against the
//! SHA-256 of the port's block 1 dumps
//! (`secondreality --block 1 --headless --no-audio --dump-frames <5956 + t>`,
//! state s first shown at t = s + 1046). Adapted from
//! `effects/u2e/tests/port_oracle.rs`.

use sha2::{Digest, Sha256};
use u2a::scene::{background, load, palette};
use visu::fixed::{DrawConfig, OrderHacks};
use visu::poses::Stream;
use visu::reference::{self, Clear};
use visu::replay::Replay;

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Every state drawn as spec §5 says: the stream set, the replay's fov at
/// that state (`0x22`, frame 0's for state 0) and `U2ABG.UH` under it.
fn pages(states: &[u32]) -> Vec<Vec<u8>> {
    let scene = load().unwrap();
    let replay = Replay::new(&scene);
    let picture = background();
    states
        .iter()
        .map(|&s| {
            let cfg = DrawConfig::at(&replay, s, OrderHacks::None);
            reference::frame(&scene, &Stream(&replay), s, &cfg, Clear::Picture(&picture))
        })
        .collect()
}

/// Spec §5's table: (state, the `.idx` SHA-256 at the boot that first shows it).
const STATES: [(u32, &str); 12] = [
    (
        0,
        "c51ba997410ec820a3695e18bfe0622a856e65c0163b60dc83b9addff5753f1c",
    ),
    (
        23,
        "4608c0cbade6cb19d570999296fccf69f48190e89bd995e60f98921f036a046c",
    ),
    (
        44,
        "98172a23cca34011f116c87c71837cf0a8a9800842b37b1ef119623e1dbc07b2",
    ),
    (
        99,
        "bd78af5cbf049af248b4edf5cc8da130b660c4d6d9f4d32df28cf49a8508b6e6",
    ),
    (
        152,
        "c873c9316263aa6eda45d41f2611e4675602c39e573bc235d9b38b4acac35daf",
    ),
    (
        204,
        "44bb8482d53e9af3e2965f1ab733e12b24962d2190db6a09e287514fd2d1c357",
    ),
    (
        262,
        "e55a851ffcf8184646459ba6276d0fcc9030ed7e3659f85957af9753df4aef82",
    ),
    (
        297,
        "d6e0ce514a281e23297c50ca33912a604e54276edb236e4c5013eaec5fd8cd1f",
    ),
    (
        350,
        "8d78ec2bb63a438f50e0ba5c6c14083f0d775873c87573132462a63b47bcb6fa",
    ),
    (
        402,
        "8a0a082e94594337e61e2a9ff8be086f127835ed80f47fadc0debc1f3763d14b",
    ),
    (
        451,
        "56214d90527aa7a693a69299d1bdda2e9309382a2b5d36b60c5d6d5216e72c05",
    ),
    (
        504,
        "15536ae39c2eed772f5a16a9c2c3b2a84a82bf638f3c6562e3d7807910bb1ae3",
    ),
];

#[test]
fn the_reference_matches_the_ports_frames() {
    let states: Vec<u32> = STATES.iter().map(|&(s, _)| s).collect();
    let mut failed = Vec::new();
    for ((s, expected), page) in STATES.iter().zip(pages(&states)) {
        assert_eq!(page.len(), 64_000);
        let got = sha(&page);
        if got != *expected {
            failed.push((*s, got));
        }
    }
    assert!(
        failed.is_empty(),
        "states that differ from the port: {failed:?}"
    );
}

/// The hold's `.rgb` (spec §5, `docs/fidelity/u2a.md` §4): the port's and
/// the original's.
#[test]
fn the_hold_matches_the_ports_rgb() {
    let page = &pages(&[0])[0];
    let rgb = reference::rgb(page, &palette());
    assert_eq!(rgb.len(), 192_000);
    assert_eq!(
        sha(&rgb),
        "0a68ffb92f0e208a3eb34ace29fa1ea91a51bebfea3ec2733ca30cd5d8b5bbd6"
    );
}

/// Spec §2: the embedded scene files are the port's, byte for byte.
#[test]
fn the_scene_files_are_the_ports() {
    let expected = [
        (
            "U2A.00M",
            796,
            "02a05d721a63ebca33aa1613f0c60630c85300ac6258fa08874c9e43a9ae090e",
        ),
        (
            "U2A.0AA",
            8,
            "b15348c8f462384c01e83b6d499c6faf3f96808f5aa07c6bab4b65b36b4445d4",
        ),
        (
            "U2A.0AB",
            16_081,
            "16cb21d60d680993f62db1e81e2db0e71b064e83aec1521c7ddd7a5cfc86c2f3",
        ),
        (
            "U2A.001",
            8_928,
            "b2a0cfa9a7716c212c2fe1291632e5b7ddec26f2182611da5826cf94dd17732b",
        ),
        (
            "U2A.002",
            7_684,
            "bb81e69bc0b2764e09e623f2d78ef451f63941db1630cadc55f7d77bc352633d",
        ),
        (
            "U2A.003",
            2_032,
            "4bd72dc7e4ff2c8b00bae2c12a767944352d8c29ae5735a9336f425734899387",
        ),
    ];
    assert_eq!(u2a::scene::FILES.len(), expected.len());
    for ((name, bytes), (want_name, len, hash)) in u2a::scene::FILES.iter().zip(expected) {
        assert_eq!(*name, want_name);
        assert_eq!(bytes.len(), len, "{name}'s size");
        assert_eq!(sha(bytes), hash, "{name}'s SHA-256");
    }
}
