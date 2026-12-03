//! BEGLOGO, JPLOGO and ENDLOGO remastered: the three picture parts of the original, the title
//! picture out of white (`BEG/SRTITLE.UP`), the painting that falls and wobbles as a jelly
//! (`JPLOGO/ICEKNGDM.UP`, `JPLOGO/JP.C` and `DOL.C`) and the Future Crew logo in from white and
//! out to black (`END/PIC.UH`), adapted from the port's `beglogo.rs`, `jplogo.rs`, `endlogo.rs`
//! and `logo.rs`. Spec `docs/superpowers/specs/2026-11-02-remastered-logos-design.md`.
//!
//! - [`picture`]: the decoded pictures and JPLOGO's strip (spec §2–§3);
//! - [`fade`]: BEGLOGO's and ENDLOGO's fades (§4.3–§4.4);
//! - [`jelly`] and [`sin1024`]: JPLOGO's jelly (§3.3, §4.5); [`backdrop`]: its smooth ambient
//!   backdrop;
//! - [`timeline`]: a tick to each part's state;
//! - [`pass`] and `logos.wgsl`: the full-screen pass that draws every state (§4.1, §4.2, §4.6)
//!   but smooth ENDLOGO's;
//! - [`nuts`], [`nuts_pass`] and `nuts.wgsl`: smooth ENDLOGO, the logo's two nuts as
//!   ray-marched geometry fitted to the painting (§4.4.1);
//! - `effect`: the three effects, [`Logo`], which pick the pass for the part and style;
//! - [`title`]: BEGLOGO's finished title picture as its last frame draws it, for GLENZ to hold
//!   and wipe ([`TitlePicture`]);
//! - [`jelly_picture`]: JPLOGO's settled picture as its last frame draws it, for U2E to whiten
//!   ([`JellyPicture`]).

pub mod backdrop;
mod effect;
pub mod fade;
pub mod jelly;
pub mod jelly_picture;
pub mod nuts;
pub mod nuts_pass;
pub mod pass;
pub mod picture;
pub mod sin1024;
pub mod timeline;
pub mod title;

pub use effect::Logo;
pub use jelly_picture::JellyPicture;
pub use title::TitlePicture;
