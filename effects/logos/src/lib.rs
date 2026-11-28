//! BEGLOGO, JPLOGO and ENDLOGO remastered: the three picture parts. The
//! decoded pictures and JPLOGO's strip ([`picture`], spec §2–§3); the white
//! fades of BEGLOGO and ENDLOGO ([`fade`], §4.3–§4.4); JPLOGO's jelly
//! ([`jelly`], §3.3, §4.5) and its smooth ambient backdrop ([`backdrop`]); a tick to each part's state ([`timeline`]); the
//! full-screen pass ([`pass`], §4.1, §4.2, §4.6); smooth ENDLOGO's two nuts as
//! ray-marched geometry ([`nuts`], [`nuts_pass`], §4.4.1); the three effects
//! ([`Logo`]). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-logos-design.md`.

pub mod backdrop;
pub mod effect;
pub mod fade;
pub mod jelly;
pub mod nuts;
pub mod nuts_pass;
pub mod pass;
pub mod picture;
pub mod sin1024;
pub mod timeline;

pub use effect::Logo;
