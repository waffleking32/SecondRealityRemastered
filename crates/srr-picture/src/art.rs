//! Replacement art embedded from `assets/art/` at build time (picture-enhancer spec §5, unchanged
//! by sharp-pixels spec §5). Art, when present, is drawn filtered. Review round 4 added MNTSCRL's
//! two layers, the first art shipped; MNTSCRL filters them at the view's level in the art's own
//! texels (`picture_art_scale`). Review round 5 took the RAYSCRL sword's slot out again: the
//! sword is the strip's own pixels, drawn sharp. Ruling R7-E1 took ENDLOGO's slot out: smooth
//! ENDLOGO draws its nuts as geometry, and classic draws the picture's own pixels. The learned-art
//! round added `hoi-pam`: the landscape band in PAM's grade, which PAM's graded landscape reads
//! (the grade recolours by palette index, so one RGB band cannot serve both).

include!(concat!(env!("OUT_DIR"), "/art_table.rs"));

/// Every name the art folder may contain.
pub const NAMES: [&str; 29] = [
    "beglogo",
    "jplogo",
    "troll",
    "lens",
    "hoi",
    "hoi-pam",
    "hillback-leaves",
    "hillback-sky",
    "cred-00",
    "cred-01",
    "cred-02",
    "cred-03",
    "cred-04",
    "cred-05",
    "cred-06",
    "cred-07",
    "cred-08",
    "cred-09",
    "cred-10",
    "cred-11",
    "cred-12",
    "cred-13",
    "cred-14",
    "cred-15",
    "cred-16",
    "cred-17",
    "cred-18",
    "cred-19",
    "cred-20",
];

/// The embedded PNG file named `name`, if one was in the folder at build time.
pub fn lookup(name: &str) -> Option<&'static [u8]> {
    TABLE.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// The names present, sorted.
pub fn names() -> &'static [&'static str] {
    static NAMES_PRESENT: std::sync::LazyLock<Vec<&'static str>> =
        std::sync::LazyLock::new(|| TABLE.iter().map(|(n, _)| *n).collect());
    &NAMES_PRESENT
}

/// The size of the picture `name` replaces (a file is a 2..=8x multiple of it).
pub fn expected_size(name: &str) -> Option<(u32, u32)> {
    match name {
        "beglogo" | "jplogo" | "troll" => Some((320, 400)),
        "lens" => Some((320, 200)),
        "hoi" | "hoi-pam" => Some((640, 150)),
        "hillback-leaves" | "hillback-sky" => Some((320, 200)),
        n if NAMES.contains(&n) && n.starts_with("cred-") => Some((160, 100)),
        _ => None,
    }
}

/// The scales `name`'s replacement may have. The landscape canvas reads the `hoi` band's 2x mip
/// level, which exists only for 2x, 4x and 8x art; `hoi-pam`, the same band in PAM's grade
/// (`pam::grade`), is read the same way.
pub fn allowed_scales(name: &str) -> &'static [u32] {
    if name == "hoi" || name == "hoi-pam" {
        &[2, 4, 8]
    } else {
        &[2, 3, 4, 5, 6, 7, 8]
    }
}

/// Whether `name`'s alpha is read (a cut-out): the credits and MNTSCRL's leaves (alpha = leaf
/// coverage). Elsewhere it is ignored.
pub fn has_alpha(name: &str) -> bool {
    name == "hillback-leaves" || (NAMES.contains(&name) && name.starts_with("cred-"))
}

/// The 8-bit RGBA PNG of the `w`×`h` picture `rgba` (straight alpha, row-major) enlarged `k`
/// times by nearest neighbour: replacement art that is the picture itself, for tests that
/// compare an effect's art path with its index path.
pub fn nearest_png(w: u32, h: u32, rgba: &[[u8; 4]], k: u32) -> Vec<u8> {
    assert_eq!(rgba.len(), (w * h) as usize, "{w}x{h}");
    let mut data = Vec::with_capacity(rgba.len() * (k * k) as usize * 4);
    for y in 0..h * k {
        for x in 0..w * k {
            data.extend_from_slice(&rgba[((y / k) * w + x / k) as usize]);
        }
    }
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, w * k, h * k);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .and_then(|mut w| w.write_image_data(&data))
        .expect("encoding a PNG in memory");
    out
}
