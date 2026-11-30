//! PLZPART remastered: the plasma, then the rippling textured cube, from the original's `PLZPART/`
//! (`PLZ.C`, `COPPER.ASM`, `PLZFILL.C`, `PLZA.ASM`) by way of the faithful CPU port ("the port",
//! SecondRealityRust, linked in README.md: `bins/secondreality/src/parts/plzpart/`). Spec
//! `docs/superpowers/specs/2026-11-01-remastered-plzpart-design.md` (§4 "The plasma" and "The
//! cube").
//!
//! The plasma's CPU side is its tables ([`tables`]), palettes and fades ([`palette`]) and the
//! timeline the shader consumes ([`timeline`]); [`plasma`] is its shader pass. The cube's is the
//! release camera spline ([`spline`]) and the cube model it moves ([`cube_model`]); [`cube`] is
//! its pass. [`Plzpart`] plays the two in turn.

pub mod cube;
pub mod cube_model;
mod effect;
pub mod palette;
pub mod plasma;
pub mod spline;
pub mod tables;
pub mod timeline;

pub use effect::{DURATION_TICKS, Plzpart};
