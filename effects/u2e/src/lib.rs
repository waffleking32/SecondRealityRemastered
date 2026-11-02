//! U2E remastered: the city flight. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-u2e-design.md`.
//!
//! The VISU engine lives in the shared `visu` crate (U2A spec §4.8); U2E's
//! modules of the same names are its views of it with U2E's constants and
//! the old signatures: the embedded scene and palette ([`scene`]), the
//! replay and its constant field of vision ([`replay`]), [`rotation`], the
//! integer pipeline over a [`extended::Set`] ([`fixed`]), the CPU reference
//! ([`mod@reference`]), the frame's [`mesh`] and [`coplanar`] layers. U2E's
//! own: the extended scene beyond the exporter's frame ([`extended`], spec
//! §4.4) and the tick-to-state [`timeline`] (§3, §4.2, §4.3, §4.7). The GPU
//! side: the intro, void and world passes around visu's object pass
//! ([`pass`], §4.8). The whole part, as an `Effect`: [`U2e`].

pub mod coplanar;
pub mod effect;
pub mod extended;
pub mod fixed;
pub mod mesh;
pub mod pass;
pub mod reference;
pub mod replay;
pub mod scene;
pub mod timeline;

pub use effect::U2e;
pub use visu::rotation;
