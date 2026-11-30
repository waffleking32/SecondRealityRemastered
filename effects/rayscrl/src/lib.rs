//! RAYSCRL remastered: the raytraced pool with two chrome spheres, a flame
//! and then a jewelled sword scrolling past and reflected in both. The
//! original is `WATER/DEMO.PAS` and `WATER/ROUTINES.ASM`, which blit the
//! strip `MIEKKA.SCI` over the picture `BKG.CLX` through three position
//! lists, `WAT1-3.DAT`; the port's `bins/secondreality/src/parts/rayscrl.rs`
//! is the reference classic matches. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-rayscrl-design.md`; the
//! design decisions taken on it, `docs/superpowers/rulings/2026-11-02-rayscrl.md`.
//!
//! The port's assets, decoded and checked ([`data`], spec §2), and classic's
//! closed-form index frame and integer palette, the port oracle
//! ([`classic`], §4.2–4.3). The 1993 scene's model ([`scene`], §4.4) and the
//! strip's fitted texel coordinates ([`strip`], §4.5); classic's grid
//! outside the frame ([`grid`], §4.6); smooth's strip coordinates, fades and
//! ripples ([`smooth`], §4.7); what a tick shows ([`timeline`]); and the
//! GPU passes ([`pass`], §4.8), put together as the [`Rayscrl`] effect.

pub mod classic;
pub mod data;
mod effect;
pub mod grid;
pub mod pass;
pub mod scene;
pub mod smooth;
pub mod strip;
#[cfg(test)]
mod testing;
pub mod timeline;

pub use effect::{DURATION_TICKS, Rayscrl};
