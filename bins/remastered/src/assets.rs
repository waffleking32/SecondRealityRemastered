//! The original data the player needs, embedded from the repo-root `assets/`.

/// MUSIC1: the demo's middle stretch, GLENZ to JPLOGO.
pub static MUSIC1: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC1.S3M");

/// MUSIC0: the first stretch (ALKU to BEGLOGO), the last (U2E to ENDSCRL) and DDSTARS.
pub static MUSIC0: &[u8] = include_bytes!("../../../assets/MAIN/MUSIC0.S3M");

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

    /// The embedded modules are the originals: `assets/PROVENANCE.md`'s hashes.
    #[test]
    fn the_embedded_modules_are_the_originals() {
        use sha2::{Digest, Sha256};
        let hex = |bytes: &[u8]| -> String {
            Sha256::digest(bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        };
        assert_eq!(
            hex(MUSIC0),
            "aacdb968ae9ebf07bfa02af129fb43f1b15101ab3a94c95b7f5fe69840d28fe1"
        );
        assert_eq!(
            hex(MUSIC1),
            "3393f848a4840b53aa247c4158e414bad848879e7f6059e214631c310e8dde54"
        );
        assert_eq!(module("MUSIC0"), Some(MUSIC0));
        assert_eq!(module("MUSIC1"), Some(MUSIC1));
        assert_eq!(module("MUSIC9"), None);
    }
}
