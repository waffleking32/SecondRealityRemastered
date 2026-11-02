//! GLENZ remastered: the CPU side of the glenz-vector part. The wipe and the
//! plate's bounce ([`intro`]), the two solids' model ([`model`]), the 16-bit
//! main-loop replay ([`physics`]) and the solids' transform, projection,
//! facing and shade ([`geometry`]). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-glenz-design.md` §4.

pub mod geometry;
pub mod intro;
pub mod model;
pub mod physics;
