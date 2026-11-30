//! GLENZ remastered: the glass solids bouncing on the checkered plate. The
//! source is `GLENZ/` (`MAIN.C`, `ZOOMER.C`, `NEW.ASM`, `VID.ASM`), through
//! the port's `parts/glenz/`.
//!
//! The CPU side: the wipe and the plate's bounce ([`intro`]), the two solids'
//! model ([`model`]), the 16-bit main-loop replay ([`physics`]), the solids'
//! transform, projection, facing and shade ([`geometry`]), classic's integer
//! facing and shade ([`fixed`] over [`tables`]), smooth's fall-in in tall
//! frames ([`entry`]), the plate picture ([`plate`]), the palettes
//! ([`palette`]), classic's slot replay ([`slots`]) and the part as a
//! function of time ([`timeline`]). The GPU side: the coverage and composite
//! passes ([`pass`]) and the whole effect ([`Glenz`]). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-glenz-design.md`.

/// The reference frame every phase fits inside (spec §4.1), in square
/// units; a 200-line row is 1.2 of them.
pub(crate) const REF_W: f64 = 320.0;
pub(crate) const REF_H: f64 = 240.0;
pub(crate) const ROW: f64 = 1.2;

mod effect;
pub mod entry;
pub mod fixed;
pub mod geometry;
pub mod intro;
pub mod model;
pub mod palette;
pub mod pass;
pub mod physics;
pub mod plate;
pub mod slots;
pub mod tables;
pub mod timeline;

pub use effect::Glenz;
pub use timeline::DURATION_TICKS;
