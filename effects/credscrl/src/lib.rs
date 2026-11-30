//! CRED and ENDSCRL remastered: the demo's last two parts, the 21 credit screens and the end
//! scroller, read from the shipped `CRED.EXE`, `ENDSCRL.EXE` and `ENDSCROL.TXT` as the original's
//! `CREDITS/MAIN.C` and `ENDSCRL/MAIN.C` do, adapted from the port's `cred.rs` and `endscrl.rs`
//! (spec `docs/superpowers/specs/2026-11-02-remastered-credscrl-design.md`).
//!
//! - [`image`]: the unpacked `CRED.EXE` and `ENDSCRL.EXE` and the reads at the port's offsets
//!   (spec §2, §4.1), and the shipped `ENDSCROL.TXT`;
//! - [`strip`]: the one glyph-run scan both parts' `init` runs over their font rasters;
//! - [`cred`]: CRED's screens, iris timeline and classic frame;
//! - [`endscrl`]: ENDSCRL's text, row table, scroll and classic frame;
//! - [`glyphs`]: the smooth text's glyph coverage, built into atlases by `srr_text`;
//! - [`backdrop`]: CRED smooth's ambient backdrop;
//! - [`pass`] and `credscrl.wgsl`: the glyph and composite passes;
//! - [`effect`]: the two whole effects, [`Cred`] and [`Endscrl`].

pub mod backdrop;
pub mod cred;
pub mod effect;
pub mod endscrl;
pub mod glyphs;
pub mod image;
pub mod pass;
pub mod strip;

pub use effect::{Cred, Endscrl};

/// The shipped screens and scroller, read once for all the unit tests.
#[cfg(test)]
pub(crate) mod fixtures {
    use std::sync::OnceLock;

    use crate::cred::Credits;
    use crate::endscrl::Scroller;

    pub fn credits() -> &'static Credits {
        static CREDITS: OnceLock<Credits> = OnceLock::new();
        CREDITS.get_or_init(|| Credits::new().unwrap())
    }

    pub fn scroller() -> &'static Scroller {
        static SCROLLER: OnceLock<Scroller> = OnceLock::new();
        SCROLLER.get_or_init(|| Scroller::new().unwrap())
    }
}
