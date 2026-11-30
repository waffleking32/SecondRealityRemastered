//! DDSTARS remastered: the hidden starfield. The original is
//! `DDSTARS/STARS.ASM` with the text picture `TEXTS.16`; the port's
//! `bins/secondreality/src/parts/ddstars.rs` is the reference classic
//! matches.
//!
//! The port's tables ([`tables`]);
//! the star model in closed form with its one-time lives replay ([`stars`],
//! spec §4.1); a frame's pass families and the CPU classic composer, the port
//! oracle ([`frame`], §4.2, §4.4); the text wipe ([`text`], §4.5); the grid
//! and tiles ([`grid`], §4.3); smooth's comets on the CPU, the mirror of the
//! GPU's culling ([`comets`], §4.7); the times ([`timeline`], §3); the GPU
//! passes ([`pass`], §4.8) and the whole effect, [`Ddstars`]. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-ddstars-design.md`; the
//! design decisions taken on it, `docs/superpowers/rulings/2026-11-02-ddstars.md`.

pub mod comets;
mod effect;
pub mod frame;
pub mod grid;
pub mod pass;
pub mod stars;
pub mod tables;
pub mod text;
pub mod timeline;

pub use effect::Ddstars;
