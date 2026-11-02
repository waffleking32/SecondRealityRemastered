//! TUNNELI remastered: the CPU side of the dot tunnel. The generated tables
//! ([`tables`]), the record chain and the camera ([`chain`]) and the rings at
//! continuous time ([`rings`]). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-tunneli-design.md`.

pub mod chain;
pub mod rings;
pub mod tables;
