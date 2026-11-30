//! U2E remastered: the city flight. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-u2e-design.md`.
//!
//! The VISU engine is the shared `visu` crate's. U2E's own: the embedded
//! scene and palette ([`scene`]), its constant field of vision ([`replay`]),
//! the extended scene beyond the exporter's frame ([`extended`], spec §4.4),
//! the CPU reference page ([`mod@reference`]), the frame's [`mesh`] and the
//! tick-to-state [`timeline`] (§3, §4.2, §4.3, §4.7). The GPU side: the
//! intro, void and world passes around visu's object pass ([`pass`], §4.8).
//! The whole part, as an `Effect`: [`U2e`].

#[cfg(test)]
mod coplanar;
pub mod effect;
pub mod extended;
pub mod mesh;
pub mod pass;
pub mod reference;
pub mod replay;
pub mod scene;
pub mod timeline;

pub use effect::U2e;
