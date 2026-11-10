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
            name.starts_with("cred-"),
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
    let stems: Vec<String> = pngs().iter().map(|p| stem(p)).collect();
    assert_eq!(
        art::names(),
        stems.iter().map(String::as_str).collect::<Vec<_>>()
    );
    for s in &stems {
        assert!(art::lookup(s).is_some());
    }
    assert!(art::lookup("no-such-art").is_none());
    assert_eq!(art::NAMES.len(), 27);
    assert_eq!(art::expected_size("troll"), Some((320, 400)));
    assert_eq!(art::expected_size("lens"), Some((320, 200)));
    assert_eq!(art::expected_size("hoi"), Some((640, 150)));
    assert_eq!(art::expected_size("cred-20"), Some((160, 100)));
    assert_eq!(art::expected_size("nope"), None);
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
    let e = Enhanced::from_art(&gpu, &check_2x(), (4, 2), true).unwrap();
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
    let e = Enhanced::from_art(&gpu, &check_2x(), (4, 2), false).unwrap();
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
    let err = Enhanced::from_art(&gpu, &out, (4, 2), true).err().unwrap();
    assert!(err.to_string().contains("8-bit"), "{err}");
}

#[test]
fn a_wrong_multiple_is_rejected() {
    let Some(gpu) = require_adapter() else { return };
    let err = Enhanced::from_art(&gpu, &check_2x(), (3, 2), true)
        .err()
        .unwrap();
    assert!(err.to_string().contains("multiple"), "{err}");
}
