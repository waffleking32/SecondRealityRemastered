//! The embedded art table, the folder's validation, and `validate_art`'s rules.

use std::path::{Path, PathBuf};

use srr_gpu::srgb;
use srr_picture::{art, validate_art};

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
fn a_sixteen_bit_png_is_rejected() {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, 8, 4);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Sixteen);
    enc.write_header()
        .unwrap()
        .write_image_data(&[0u8; 8 * 4 * 8])
        .unwrap();
    let err = validate_art(&out, (4, 2), true, art::allowed_scales("troll"))
        .err()
        .unwrap();
    assert!(err.to_string().contains("8-bit"), "{err}");
}

#[test]
fn a_wrong_size_or_an_empty_picture_is_rejected() {
    let png = encode(8, 4, png::ColorType::Rgba, 4);
    let allowed = art::allowed_scales("troll");
    let err = validate_art(&png, (3, 2), true, allowed).err().unwrap();
    assert!(err.to_string().contains("multiple"), "{err}");
    let err = validate_art(&png, (0, 2), true, allowed).err().unwrap();
    assert!(err.to_string().contains("empty"), "{err}");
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
}

/// MNTSCRL's two layers are shipped at 4x, as `scripts/art/make.sh` writes them.
#[test]
fn the_mntscrl_layers_ship_at_four_times() {
    for n in ["hillback-leaves", "hillback-sky"] {
        let png = art::lookup(n).unwrap_or_else(|| panic!("{n}.png is not embedded"));
        let size = art::expected_size(n).unwrap();
        let img = validate_art(png, size, art::has_alpha(n), art::allowed_scales(n)).unwrap();
        assert_eq!(img.scale, 4, "{n}");
    }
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
