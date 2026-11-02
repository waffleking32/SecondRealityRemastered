//! The original data the player needs, embedded from the repo-root `assets/`.

/// The music module PLZPART and GLENZ play to.
pub static MUSIC1: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC1.S3M");

/// The music module DDSTARS and U2E play to (`SECOND U`'s song).
pub static MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");

/// The original PLZPART executable. The effect embeds its own copy for the camera spline; this
/// one is kept for export (Task 10) and for checking the two agree.
#[cfg_attr(not(test), allow(dead_code))]
pub static PLZPART_EXE: &[u8] = include_bytes!("../../../assets/MAIN/DATA/PLZPART.EXE");

/// The embedded module for a song name from a music [`srr_music::Start`].
pub fn module(song: &str) -> Option<&'static [u8]> {
    match song {
        "MUSIC0" => Some(MUSIC0),
        "MUSIC1" => Some(MUSIC1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_assets_are_the_originals() {
        assert_eq!(MUSIC1.len(), 600_860);
        assert_eq!(PLZPART_EXE, plzpart::spline::PLZPART_EXE);
        assert!(module("MUSIC1").is_some() && module("MUSIC9").is_none());
    }

    #[test]
    fn music0_is_served_for_ddstars_and_u2e() {
        assert_eq!(MUSIC0.len(), 391_312);
        assert_eq!(module("MUSIC0"), Some(MUSIC0));
    }
}
