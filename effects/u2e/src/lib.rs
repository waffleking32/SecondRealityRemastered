//! U2E remastered: the city flight. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-u2e-design.md`.
//!
//! The VISU engine's data side, kept apart from U2E's own timing so that U2A
//! can share it: the embedded scene ([`scene`]), the one-time replay of its
//! animation stream ([`replay`]), and the rotation helpers ([`rotation`]).
//! U2E's own modules: the extended scene beyond the exporter's frame
//! ([`extended`], spec §4.4) and the tick-to-state [`timeline`] (§3, §4.2,
//! §4.3, §4.7). The VISU integer pipeline ([`fixed`], §4.5) and the CPU
//! reference renderer ([`reference`]), exact against the port. The GPU
//! side: the frame's [`mesh`] and the intro and object passes ([`pass`],
//! §4.8). The whole part, as an `Effect`: [`U2e`].

pub mod coplanar;
pub mod effect;
pub mod extended;
pub mod fixed;
pub mod mesh;
pub mod pass;
pub mod reference;
pub mod replay;
pub mod rotation;
pub mod scene;
pub mod timeline;

pub use effect::U2e;
