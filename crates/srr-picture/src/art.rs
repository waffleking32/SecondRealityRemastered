//! Replacement art for the smooth style, embedded from `assets/art/` at build time ([`TABLE`],
//! sorted by name). [`SLOTS`] gives each slot's name, picture size, allowed multiples and alpha
//! rule; art is always drawn filtered. MNTSCRL filters its two layers at the view's level in the art's own texels
//! (`picture_art_scale`). `hoi-pam` is the landscape band in PAM's grade, which PAM's graded
//! landscape reads: the grade recolours by palette index, so one RGB band cannot serve both.

include!(concat!(env!("OUT_DIR"), "/art_table.rs"));

/// One art slot: the file `<name>.png` may replace the `picture`-sized picture.
#[derive(Debug, PartialEq, Eq)]
pub struct Slot {
    pub name: &'static str,
    /// The size of the picture it replaces.
    pub picture: (u32, u32),
    /// The whole multiples of `picture` the file may be.
    pub scales: &'static [u32],
    /// Whether its alpha is read (a cut-out); elsewhere alpha is ignored.
    pub alpha: bool,
}

/// Any multiple from 2 to 8.
const ANY: &[u32] = &[2, 3, 4, 5, 6, 7, 8];
/// The landscape canvas reads the `hoi` band's 2x mip level, which exists only for 2x, 4x and
/// 8x art; `hoi-pam`, the same band in PAM's grade (`pam::grade`), is read the same way.
const BAND: &[u32] = &[2, 4, 8];

const fn entry(
    name: &'static str,
    picture: (u32, u32),
    scales: &'static [u32],
    alpha: bool,
) -> Slot {
    Slot {
        name,
        picture,
        scales,
        alpha,
    }
}

/// A credits picture: 160x100, cut out by its alpha.
const fn cred(name: &'static str) -> Slot {
    entry(name, (160, 100), ANY, true)
}

/// Every slot the art folder may fill. MNTSCRL's leaves are a cut-out (alpha = leaf coverage).
pub const SLOTS: [Slot; 29] = [
    entry("beglogo", (320, 400), ANY, false),
    entry("jplogo", (320, 400), ANY, false),
    entry("troll", (320, 400), ANY, false),
    entry("lens", (320, 200), ANY, false),
    entry("hoi", (640, 150), BAND, false),
    entry("hoi-pam", (640, 150), BAND, false),
    entry("hillback-leaves", (320, 200), ANY, true),
    entry("hillback-sky", (320, 200), ANY, false),
    cred("cred-00"),
    cred("cred-01"),
    cred("cred-02"),
    cred("cred-03"),
    cred("cred-04"),
    cred("cred-05"),
    cred("cred-06"),
    cred("cred-07"),
    cred("cred-08"),
    cred("cred-09"),
    cred("cred-10"),
    cred("cred-11"),
    cred("cred-12"),
    cred("cred-13"),
    cred("cred-14"),
    cred("cred-15"),
    cred("cred-16"),
    cred("cred-17"),
    cred("cred-18"),
    cred("cred-19"),
    cred("cred-20"),
];

/// The slot named `name`, if there is one.
pub fn slot(name: &str) -> Option<&'static Slot> {
    SLOTS.iter().find(|s| s.name == name)
}

/// The environment variable that, set to `off`, hides every embedded file from [`lookup`]: the
/// player then draws each picture as smooth does without art (sharp pixels). For comparing the
/// art with the pixels (the wiki's `art=off` stills); nothing sets it otherwise.
pub const ART_SWITCH: &str = "SRR_ART";

/// The embedded PNG file named `name`, if one was in the folder at build time and
/// [`ART_SWITCH`] is not `off`.
pub fn lookup(name: &str) -> Option<&'static [u8]> {
    if std::env::var_os(ART_SWITCH).is_some_and(|v| v == "off") {
        return None;
    }
    TABLE.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// The multiples `name`'s file may be; none for an unknown name.
pub fn allowed_scales(name: &str) -> &'static [u32] {
    slot(name).map_or(&[], |s| s.scales)
}

/// Whether `name`'s alpha is read (a cut-out).
pub fn has_alpha(name: &str) -> bool {
    slot(name).is_some_and(|s| s.alpha)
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
    srr_gpu::image::encode_png(w * k, h * k, &data)
}
