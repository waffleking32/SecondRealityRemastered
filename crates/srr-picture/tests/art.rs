//! The embedded art table, the folder's validation, and `from_art` on the checked-in 2x PNG.

use std::path::{Path, PathBuf};

use srr_gpu::{read_f16, require_adapter, srgb};
use srr_picture::{Enhanced, art};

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

#[test]
fn the_folder_is_valid() {
    for p in pngs() {
        let name = stem(&p);
        let (ew, eh) = art::expected_size(&name)
            .unwrap_or_else(|| panic!("{p:?}: {name} is not one of the art names"));
        let reader = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(&p).unwrap()))
            .read_info()
            .unwrap();
        let info = reader.info();
        assert_eq!(info.bit_depth, png::BitDepth::Eight, "{p:?} must be 8-bit");
        assert!(
            (2..=8).any(|k| (info.width, info.height) == (k * ew, k * eh)),
            "{p:?} is {}x{}, not a 2..8x multiple of {ew}x{eh}",
            info.width,
            info.height
        );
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
