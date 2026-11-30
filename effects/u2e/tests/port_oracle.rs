//! The exact port oracle (spec §5): the CPU reference's pages and classic's
//! fade against the SHA-256 of the port's `--part u2e` dumps
//! (`secondreality --part u2e --headless --no-audio --dump-frames <698+2s>`).

use sha2::{Digest, Sha256};
use u2e::reference;
use u2e::scene::load;
use u2e::timeline::fade_dac;
use visu::replay::Replay;
use visu::scene::Scene;

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn build() -> (Scene, Replay) {
    let scene = load().unwrap();
    let replay = Replay::new(&scene);
    (scene, replay)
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
    let (scene, replay) = build();
    let mut failed = Vec::new();
    for (s, expected) in STATES {
        let page = reference::frame(&scene, &replay, s);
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
    let (scene, replay) = build();
    assert_eq!(
        sha(&reference::frame(&scene, &replay, 1_030)),
        "5dcd0b55773d22e51bf33741992774e585ccfe881d8841fc0df01db27be05626"
    );
}

#[test]
fn the_fade_matches_the_ports_rgb() {
    let (scene, replay) = build();
    let page = reference::frame(&scene, &replay, 1_801);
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
        let rgb = visu::reference::rgb(&page, &fade_dac(n));
        assert_eq!(rgb.len(), 192_000);
        assert_eq!(sha(&rgb), expected, "fade step {n}");
    }
}

/// Spec §2: the embedded scene files are the port's, byte for byte, as
/// `assets/PROVENANCE.md` records them: (name, size, SHA-256) per line.
const SCENE_FILES: &str = "\
U2E.00M   900 9c44d67dbba895c7c039513a6dd56c919a55a796af3330fbfd7d04f6c95f5712
U2E.0AA     8 b15348c8f462384c01e83b6d499c6faf3f96808f5aa07c6bab4b65b36b4445d4
U2E.0AB 77069 b62428bee7c0b18322f1d8441fdb043716194bffe63f684bf3559559bd24a313
U2E.001   832 fc6e768e8522b5f757c54eda01b8328a319785ebfa82b6ec1216ff899581ec5b
U2E.002  1756 5fd170863972d667c8dc3f5b972e8912c80ac8269396cc7d36185ef5601fefec
U2E.003   836 b8de8cd3d1d5220f7a61245736f8b7f3b80ade5edbf801545bb5570fe3654765
U2E.004   800 404057e6a850f780e4d4ad1b543594e56e8e8f516d9f5456819c56fc5749d65e
U2E.005   916 64af3816196a30a9f8bd32ee5d6eafc8abe3fe84c7e7635212e6ddfe39474f4f
U2E.006  1292 712bc8532d4b06f46f60a7328d4882737b880a3b5e9b1451c4a4bd3a954d955e
U2E.007  1024 7c26e3ec943f78f21b34315261bd7b3f9a9b234434e2c2ee18ce5e765d2ea876
U2E.008  1260 91ff5ba4cdec4c0b09fd4cf445c75759076799d097fb10e91e62614de9233e56
U2E.009  4044 d4eeb3981db05d5123b6386272b31a04bc9b79d395a7cfe671a5df29395b4cd8
U2E.010   448 f7795b35eeba51c5361ebd95a59d3158056df7b9de5babe102d0c5c510ed76d7
U2E.011   532 a22b39be36efdd824e233ffbb7f22eabcf47decec4247087127aa7a7cb6ad024
U2E.012  1404 a570e3e75ca263ddec897e88f4af7d8ff27351c8ec04befc84d9588357ce5a60
U2E.013   796 61478c7e3fcb4e0008adf8c6a13eed50f88f1e4c7f37a4078e4ca66d8d0bfa33
U2E.014   564 5414b2bd8014a560453edadd6247bba017aea411a31698d970c58d4665623932
U2E.015   800 7239f53950d428649f251c6ceccb5985735eadf6c5ed652efb147ed82f8a0150
U2E.016   448 19df5d30564dd831a489bb5473ade7002182353e35432d5f835cecd8e635611d
U2E.017  1600 77895aefb234152c95da9b80bb3397df59880f5d8f3da4d40476b26297af5a1d
U2E.018  1432 5dd718d94404ae159804615116070a3af0ee692b58af096265f90d62f5f84661
U2E.019   796 eb0bc36db266bb631c390f88ed312cc2ad03842a8cddb099c3c60dee3c4ab121
U2E.020   756 b9ae0e37f8cf641aac4e1c38f6c3ea178b6f22d6afcf5ff0e945f8d762afa480
U2E.021  1760 9ee9c805beb583331b280d695fd5b7784241ed44f54ca7c19e82f4085f6b6819
U2E.022   448 a1075ea66b0defd533c6fbb1391a99b88bd625cefbbc9fc51f4c209c354a0630
U2E.023 12672 ce8228f1ba81cf8e61185f0f9395e46e27958ab5e70568acd586853620e1c958
U2E.024  3704 cb9e6abcdf71acef37eaba79f99b1dfc2f6e3e2e69250e38c0f6f5841f43fa63
U2E.025   796 8a1df3f1e75f36e34717f35e772705be6732102a223e4409114ce9ec6dc12678
U2E.026  1252 f8df6e06938a601974cc277042de8b799aad9897269d77a5e2bdd4480f2813c1
U2E.027  2212 f5e5afcf438703f3b5bd0404bef990eea9c555eff45fa317c8d5d8ef19e8a060
U2E.028  8968 9eb6c9d695e2f55e8f7f4fb48e3b5681caa3ad766c614b9c18c658963ff79c66
U2E.029   796 ea7651d21f1f7d57feca832eb1836ac33050e04972cdaccad995758250a966ef
U2E.030  1756 6955b29b590b29fe60eb761d299002b3dccaeba4ee359fe44b0d28cd82f98578
U2E.031   448 eda681b2638113024335b1c3e8a3364a6fb12d84645a674cbb5fa422eacf2e0f
U2E.032  1572 8e3eba5bf4427b29f704fe3ac2693352c74224ed1285f5462d538f262d3f88e9
U2E.033   796 112a80ec37a23057d130fffa9d68fa3c4999736c9784a62fec0c97d0c656684b
U2E.034  4092 4e2e0d0ff008177bd35220e24f60459dd78bfb38286dd8f701b88a1253273983
U2E.035  1048 0bb3a6592e59a8ebfe7c1ceb63963d2fa28ff346b9572b25807288a7a9d68229
U2E.036  3696 d5177365ac263321987302c86465e0a97aa0368cf74443dd31d2b9931819fd09
U2E.037  2716 d810d69d2b4916a39cce76194be3510e63c089a1306de36d8ff099e376ea04bd
U2E.038  3356 a030ab53e64274f46841746d1e88efdfcabb4b63a15de92fc4dae17b8ba3e7c6
U2E.039  1900 e1e284133d30d0e84c9d34cbfee98a146b967a1325c304c969bd8b3beeb7b5a7
U2E.040  1116 65f62bba7bf694de2666c78f568668f5124949ab4df8e2a8c1b250d4909faa08
U2E.041   796 57775d45ae878d9a27ed14412600935c11c946cbe1265ec22c598702eb0b00e4
U2E.042   796 a13e726dedc4ea067b6535a4c794a9b27414c5879a58b11d8bc528aa1aa85f0c
";

#[test]
fn the_scene_files_are_the_ports() {
    let expected: Vec<Vec<&str>> = SCENE_FILES
        .lines()
        .map(|line| line.split_whitespace().collect())
        .collect();
    assert_eq!(u2e::scene::FILES.len(), expected.len());
    for ((name, bytes), want) in u2e::scene::FILES.iter().zip(&expected) {
        assert_eq!(*name, want[0]);
        assert_eq!(bytes.len().to_string(), want[1], "{name}'s size");
        assert_eq!(sha(bytes), want[2], "{name}'s SHA-256");
    }
}
