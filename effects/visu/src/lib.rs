//! The VISU engine of Second Reality's two 3-D flights, shared by the `u2e`
//! (the city) and `u2a` (the ships over the landscape) crates: the
//! original's `VISU/` code (`VISU.C`, the `ACALC`, `ADRAW`, `ADRAWCLP` and
//! `AVID*` assembly, the scene loaders of `U2A.C` and `U2E.C`), adapted
//! from the port's
//! `bins/secondreality/src/parts/visu`. Its design is U2E spec §4
//! (`docs/superpowers/specs/2026-11-02-remastered-u2e-design.md`); U2A spec
//! §4.8 describes how U2A reuses it.
//!
//! The data side: a packed scene from a part's file table ([`scene`]), the
//! one-time replay of its animation stream with the field of vision per
//! state ([`replay`]), the rotation helpers ([`rotation`]) and the float
//! poses behind a [`poses::PoseSource`] ([`poses`]). The integer pipeline
//! ([`fixed`]) and the CPU reference renderer ([`mod@reference`]), exact against
//! the port. The GPU side: the frame's [`mesh`], smooth's [`coplanar`]
//! layers and the generic object pass, classic and smooth ([`objects`]).
//! Each part keeps its own file table, palette, timeline and first pass.

pub mod coplanar;
pub mod fixed;
pub mod mesh;
pub mod objects;
pub mod poses;
pub mod reference;
pub mod replay;
pub mod rotation;
pub mod scene;
