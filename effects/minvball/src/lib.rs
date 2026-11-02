//! MINVBALL remastered: the mini vector balls. The sine table ([`tables`]);
//! Microsoft C's `rand()` ([`msrand`]); the port's simulation, replayed once
//! ([`replay`], spec §4.1); the palette and its fades ([`palette`], §4.5);
//! classic's index raster ([`raster`], §4.3); smooth's spheres and shadows
//! ([`smooth`], §4.4); the times ([`timeline`], §3) and the GPU passes
//! ([`pass`], §4.6), and the whole effect ([`Minvball`]). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-minvball-design.md`.

pub mod effect;
pub mod msrand;
pub mod palette;
pub mod pass;
pub mod raster;
pub mod replay;
pub mod smooth;
pub mod tables;
pub mod timeline;

pub use effect::Minvball;
