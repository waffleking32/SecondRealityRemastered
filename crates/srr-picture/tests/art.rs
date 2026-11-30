//! The embedded art table, the folder's validation, and `from_art` on the checked-in 2x PNG.

use std::path::{Path, PathBuf};

use srr_gpu::{read_f16, require_adapter, srgb};
use srr_picture::{Enhanced, art, validate_art};

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/art")
}

fn pngs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(folder())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "png"))
        .collect();
    v.sort();
    v
}

fn stem(p: &Path) -> String {
    p.file_stem().unwrap().to_str().unwrap().to_owned()
}

/// The name of a `<name>.png` file (lowercase extension), else `None`.
fn art_stem(file: &str) -> Option<&str> {
    file.strip_suffix(".png")
}

#[test]
fn the_folder_is_valid() {
    for e in std::fs::read_dir(folder()).unwrap() {
        let p = e.unwrap().path();
        let file = p.file_name().unwrap().to_str().unwrap().to_owned();
        if file == "README.md" {
            continue;
        }
        let name = art_stem(&file).unwrap_or_else(|| {
            panic!("{p:?}: only README.md and <name>.png (lowercase) belong here")
        });
        let size = art::expected_size(name)
            .unwrap_or_else(|| panic!("{p:?}: {name} is not one of the art names"));
        validate_art(
            &std::fs::read(&p).unwrap(),
            size,
            art::has_alpha(name),
            art::allowed_scales(name),
        )
        .unwrap_or_else(|e| panic!("{p:?}: {e:#}"));
    }
}

fn encode(w: u32, h: u32, color: png::ColorType, bytes_per_px: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w, h);
    enc.set_color(color);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .unwrap()
        .write_image_data(&vec![7u8; (w * h) as usize * bytes_per_px])
        .unwrap();
    out
}

#[test]
fn a_greyscale_png_is_rejected() {
    let png = encode(8, 4, png::ColorType::Grayscale, 1);
    let err = validate_art(&png, (4, 2), false, art::allowed_scales("troll"))
        .err()
        .unwrap();
    assert!(err.to_string().contains("RGB"), "{err}");
}

#[test]
fn hoi_at_six_times_is_rejected_and_four_times_passes() {
    let six = encode(3840, 900, png::ColorType::Rgb, 3);
    let err = validate_art(&six, (640, 150), false, art::allowed_scales("hoi"))
        .err()
        .unwrap();
    assert!(err.to_string().contains("multiple"), "{err}");
    let four = encode(2560, 600, png::ColorType::Rgb, 3);
    let ok = validate_art(&four, (640, 150), false, art::allowed_scales("hoi")).unwrap();
    assert_eq!(ok.scale, 4);
    assert_eq!(art::allowed_scales("troll"), &[2, 3, 4, 5, 6, 7, 8]);
}

/// The folder test's name rule, as a function so it can be shown to reject bad names.
fn name_ok(file: &str) -> bool {
    file == "README.md" || art_stem(file).is_some_and(|s| art::expected_size(s).is_some())
}

#[test]
fn only_lowercase_png_names_pass_the_name_rule() {
    assert!(name_ok("troll.png") && name_ok("cred-07.png") && name_ok("README.md"));
    for bad in [
        "TROLL.PNG",
        "troll.PNG",
        "troll.jpg",
        "troll.png.bak",
        "nope.png",
    ] {
        assert!(!name_ok(bad), "{bad}");
    }
}

#[test]
fn lookup_matches_the_folder() {
    // Sorted by name, as the table is (`hoi` before `hoi-pam`; their file names sort the
    // other way round, '-' before '.').
    let mut stems: Vec<String> = pngs().iter().map(|p| stem(p)).collect();
    stems.sort();
    assert_eq!(
        art::names(),
        stems.iter().map(String::as_str).collect::<Vec<_>>()
    );
    for s in &stems {
        assert!(art::lookup(s).is_some());
    }
    assert!(art::lookup("no-such-art").is_none());
    assert_eq!(art::NAMES.len(), 29);
    assert_eq!(art::expected_size("troll"), Some((320, 400)));
    assert_eq!(art::expected_size("lens"), Some((320, 200)));
    assert_eq!(art::expected_size("hoi"), Some((640, 150)));
    assert_eq!(art::expected_size("hoi-pam"), Some((640, 150)));
    assert_eq!(art::expected_size("cred-20"), Some((160, 100)));
    assert_eq!(art::expected_size("nope"), None);
}

/// Review round 4: MNTSCRL's two layers. The leaves are a cut-out (alpha read), the sky is not;
/// both allow 2x to 8x.
#[test]
fn the_round_four_slots_have_their_sizes_and_alpha() {
    for n in ["hillback-leaves", "hillback-sky"] {
        assert!(art::NAMES.contains(&n), "{n}");
        assert_eq!(art::allowed_scales(n), &[2, 3, 4, 5, 6, 7, 8], "{n}");
    }
    assert_eq!(art::expected_size("hillback-leaves"), Some((320, 200)));
    assert_eq!(art::expected_size("hillback-sky"), Some((320, 200)));
    assert!(art::has_alpha("hillback-leaves"));
    assert!(art::has_alpha("cred-00") && art::has_alpha("cred-20"));
    for n in ["hillback-sky", "troll", "lens", "hoi", "beglogo", "nope"] {
        assert!(!art::has_alpha(n), "{n}");
    }
}

/// The learned-art round: PAM's graded landscape has its own band, `hoi-pam`, read at the 2x
/// level like `hoi`, so 2x, 4x and 8x only; no alpha.
#[test]
fn the_landscape_bands_have_their_sizes_and_scales() {
    for n in ["hoi", "hoi-pam"] {
        assert!(art::NAMES.contains(&n), "{n}");
        assert_eq!(art::expected_size(n), Some((640, 150)), "{n}");
        assert_eq!(art::allowed_scales(n), &[2, 4, 8], "{n}");
        assert!(!art::has_alpha(n), "{n}");
    }
}

/// Review round 5 ("We should keep sharp square pixels on this on."): the RAYSCRL sword has no
/// art slot. It is the strip's own pixels, drawn sharp, so no `sword.png` is shipped or accepted.
#[test]
fn the_sword_has_no_art_slot() {
    assert!(!art::NAMES.contains(&"sword"));
    assert_eq!(art::expected_size("sword"), None);
    assert!(!art::has_alpha("sword"));
    assert!(art::lookup("sword").is_none());
}

/// Ruling R7-E1 ("Let's use the new 3d nut scene."): smooth ENDLOGO draws its nuts as geometry
/// and classic draws the picture's own pixels, so ENDLOGO has no art slot: no `endlogo.png` is
/// shipped or accepted.
#[test]
fn endlogo_has_no_art_slot() {
    assert!(!art::NAMES.contains(&"endlogo"));
    assert_eq!(art::expected_size("endlogo"), None);
    assert!(!art::has_alpha("endlogo"));
    assert!(art::lookup("endlogo").is_none());
}

/// The two files are shipped (review round 4) at 4x, as `scripts/art/make.sh` writes them.
#[test]
fn the_round_four_art_is_shipped_at_four_times() {
    for n in ["hillback-leaves", "hillback-sky"] {
        let png = art::lookup(n).unwrap_or_else(|| panic!("{n}.png is not embedded"));
        let size = art::expected_size(n).unwrap();
        let img = validate_art(png, size, art::has_alpha(n), art::allowed_scales(n)).unwrap();
        assert_eq!(img.scale, 4, "{n}");
    }
}

/// 8x4 RGBA: 4 columns x 2 rows of 2x2 blocks, grey 0/85/170/255 across the columns, alpha 255 in
/// the top row and 128 in the bottom row. Written once if the file is missing.
fn check_2x() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/check-2x.png");
    if !path.exists() {
        let mut data = Vec::new();
        for y in 0..4 {
            for x in 0..8 {
                let v = (x / 2) as u8 * 85;
                data.extend_from_slice(&[v, v, v, if y < 2 { 255 } else { 128 }]);
            }
        }
        let mut enc = png::Encoder::new(std::fs::File::create(&path).unwrap(), 8, 4);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header().unwrap().write_image_data(&data).unwrap();
    }
    std::fs::read(path).unwrap()
}

#[test]
fn a_two_x_png_round_trips() {
    let Some(gpu) = require_adapter() else { return };
    let e = Enhanced::from_art(
        &gpu,
        &check_2x(),
        (4, 2),
        true,
        art::allowed_scales("troll"),
    )
    .unwrap();
    assert_eq!(e.mip_levels(), 4);
    let (w, h, px) = read_f16(&gpu, e.texture(), 0);
    assert_eq!((w, h), (8, 4));
    for i in 0..32 {
        let a = if i / 8 < 2 { 1.0 } else { 128.0 / 255.0 };
        let v = srgb::decode(((i % 8) / 2) as f32 * 85.0 / 255.0) * a;
        for c in 0..3 {
            assert!((px[i * 4 + c] - v).abs() < 1.0 / 1024.0, "texel {i} ch {c}");
        }
        assert!((px[i * 4 + 3] - a).abs() < 1.0 / 1024.0, "texel {i} alpha");
    }
}

#[test]
fn a_non_cred_pngs_alpha_is_ignored() {
    let Some(gpu) = require_adapter() else { return };
    let e = Enhanced::from_art(
        &gpu,
        &check_2x(),
        (4, 2),
        false,
        art::allowed_scales("troll"),
    )
    .unwrap();
    let (_, _, px) = read_f16(&gpu, e.texture(), 0);
    for i in 0..32 {
        let v = srgb::decode(((i % 8) / 2) as f32 * 85.0 / 255.0);
        for c in 0..3 {
            assert!((px[i * 4 + c] - v).abs() < 1.0 / 1024.0, "texel {i} ch {c}");
        }
        assert!(
            (px[i * 4 + 3] - 1.0).abs() < 1.0 / 1024.0,
            "texel {i} alpha"
        );
    }
}

#[test]
fn a_sixteen_bit_png_is_rejected() {
    let Some(gpu) = require_adapter() else { return };
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 8, 4);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Sixteen);
    enc.write_header()
        .unwrap()
        .write_image_data(&[0u8; 8 * 4 * 8])
        .unwrap();
    let err = Enhanced::from_art(&gpu, &out, (4, 2), true, art::allowed_scales("troll"))
        .err()
        .unwrap();
    assert!(err.to_string().contains("8-bit"), "{err}");
}

#[test]
fn a_wrong_multiple_is_rejected() {
    let Some(gpu) = require_adapter() else { return };
    let err = Enhanced::from_art(
        &gpu,
        &check_2x(),
        (3, 2),
        true,
        art::allowed_scales("troll"),
    )
    .err()
    .unwrap();
    assert!(err.to_string().contains("multiple"), "{err}");
}

#[test]
fn a_nearest_png_is_the_picture_enlarged() {
    let px = [
        [10, 20, 30, 255],
        [40, 50, 60, 0],
        [70, 80, 90, 128],
        [1, 2, 3, 4],
    ];
    let png = art::nearest_png(2, 2, &px, 3);
    let img = validate_art(&png, (2, 2), true, &[3]).unwrap();
    assert_eq!((img.width, img.height, img.scale), (6, 6, 3));
    for y in 0..6 {
        for x in 0..6 {
            let p = px[(y / 3) * 2 + x / 3];
            let a = f32::from(p[3]) / 255.0;
            let t = img.texels[y * 6 + x];
            assert!((t[3] - a).abs() < 1e-6, "({x}, {y})");
            assert!((t[0] - srgb::decode(f32::from(p[0]) / 255.0) * a).abs() < 1e-6);
        }
    }
}
