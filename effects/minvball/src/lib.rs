//! MINVBALL remastered: the mini vector balls bouncing over a floor, from the
//! original's `DOTS/` (`MAIN.C`, `ASM.ASM`) by way of the faithful CPU port ("the port",
//! SecondRealityRust, linked in README.md: `bins/secondreality/src/parts/minvball.rs`). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-minvball-design.md`.
//!
//! The port's simulation is replayed once ([`replay`], spec §4.1) with its sine lookups
//! ([`tables`]) and Microsoft C's `rand()` ([`msrand`]). Both styles read that replay: classic
//! draws its index raster ([`raster`], §4.3), smooth interpolates spheres and soft shadows from
//! it ([`smooth`], §4.4). The palette and its fades ([`palette`], §4.5) and the times
//! ([`timeline`], §3) are shared; the GPU passes ([`pass`], §4.6) draw both, and [`Minvball`] is
//! the effect.

mod effect;
pub mod msrand;
pub mod palette;
pub mod pass;
pub mod raster;
pub mod replay;
pub mod smooth;
pub mod tables;
pub mod timeline;

pub use effect::Minvball;
pub use timeline::DURATION_TICKS;
