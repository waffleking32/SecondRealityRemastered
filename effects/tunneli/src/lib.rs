//! TUNNELI remastered: the dot tunnel. The generated tables ([`tables`]), the
//! record chain and the camera ([`chain`]), the rings at continuous time
//! ([`rings`]), their dots ([`dots`]), the instanced dot pass ([`pass`]) and the
//! whole effect ([`Tunneli`]). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-tunneli-design.md`.

pub mod chain;
pub mod dots;
mod effect;
pub mod pass;
pub mod rings;
pub mod tables;

pub use effect::Tunneli;
