//! 3DSINFLD remastered: the 3D sinus field. The tables ([`tables`]); the
//! port's camera loop, replayed once ([`replay`], spec §4.1); the palette
//! ([`palette`], §4.7); the port's column march ([`march`], §4.3) and
//! classic's index raster ([`raster`], §4.3). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-3dsinfld-design.md`.

pub mod march;
pub mod palette;
pub mod raster;
pub mod replay;
pub mod tables;
