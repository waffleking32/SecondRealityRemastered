//! 3DSINFLD remastered: the 3D sinus field. The original is `COMAN/MAIN.C`,
//! `DOLOOP.C` and `THELOOP.INC` over the wave tables `W1DTA.BIN` and
//! `W2DTA.BIN`; the port's `bins/secondreality/src/parts/coman.rs` is the
//! reference classic matches.
//!
//! The tables ([`tables`]); the port's camera loop, replayed once
//! ([`replay`], spec §4.1); the palette ([`palette`], §4.7); the port's
//! column march ([`march`], §4.3) and classic's index raster ([`raster`],
//! §4.3); smooth's continuous world ([`world`], §4.5) and the effect as a
//! function of time ([`timeline`], §3, §4.6), drawn by [`pass`] and played as
//! [`Sinfld`]. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-3dsinfld-design.md`; the
//! design decisions taken on it, `docs/superpowers/rulings/2026-11-02-3dsinfld.md`.

mod effect;
pub mod march;
pub mod palette;
pub mod pass;
pub mod raster;
pub mod replay;
pub mod tables;
pub mod timeline;
pub mod world;

pub use effect::Sinfld;
