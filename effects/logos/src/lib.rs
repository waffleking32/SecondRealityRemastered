//! BEGLOGO, JPLOGO and ENDLOGO remastered: the three picture parts. The
//! decoded pictures and JPLOGO's strip ([`picture`], spec §2–§3); the white
//! fades of BEGLOGO and ENDLOGO ([`fade`], §4.3–§4.4). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-logos-design.md`.

pub mod fade;
pub mod picture;
