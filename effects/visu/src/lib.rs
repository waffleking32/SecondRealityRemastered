//! The VISU engine, shared by U2E and U2A (U2A spec §4.8): moved out of
//! `effects/u2e` unchanged, with the U2E final review's seams.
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

#[cfg(test)]
mod testdata;
