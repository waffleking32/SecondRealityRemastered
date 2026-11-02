//! RAYSCRL remastered: the raytraced pool with two chrome spheres, a flame
//! and then a jewelled sword scrolling past and reflected in both. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-rayscrl-design.md`.
//!
//! The port's assets, decoded and checked ([`data`], spec §2), and classic's
//! closed-form index frame and integer palette, the port oracle
//! ([`classic`], §4.2–4.3).

pub mod classic;
pub mod data;
