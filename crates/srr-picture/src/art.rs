//! Replacement art embedded from `assets/art/` at build time (picture-enhancer spec §5, unchanged
//! by sharp-pixels spec §5). The folder is empty; art, when present, is drawn filtered.

include!(concat!(env!("OUT_DIR"), "/art_table.rs"));

/// Every name the art folder may contain.
pub const NAMES: [&str; 27] = [
    "beglogo", "endlogo", "jplogo", "troll", "lens", "hoi", "cred-00", "cred-01", "cred-02",
    "cred-03", "cred-04", "cred-05", "cred-06", "cred-07", "cred-08", "cred-09", "cred-10",
    "cred-11", "cred-12", "cred-13", "cred-14", "cred-15", "cred-16", "cred-17", "cred-18",
    "cred-19", "cred-20",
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
        "beglogo" | "endlogo" | "jplogo" | "troll" => Some((320, 400)),
        "lens" => Some((320, 200)),
        "hoi" => Some((640, 150)),
        n if NAMES.contains(&n) && n.starts_with("cred-") => Some((160, 100)),
        _ => None,
    }
}

/// The scales `name`'s replacement may have. The landscape canvas reads the `hoi` band's 2x mip
/// level, which exists only for 2x, 4x and 8x art.
pub fn allowed_scales(name: &str) -> &'static [u32] {
    if name == "hoi" {
        &[2, 4, 8]
    } else {
        &[2, 3, 4, 5, 6, 7, 8]
    }
}
