//! U2A remastered: the ships over ALKU's still landscape (the original's
//! `VISU/C/U2A.C`). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-u2a-design.md`.
//!
//! The VISU engine is the shared `visu` crate's and the landscape is
//! `landscape`'s (spec §4.2, §4.8). U2A's own: the embedded scene, the merged
//! palette and the landscape page ([`scene`]), the stream's poses with the
//! two lead-ins ([`poses`], §4.3) and the tick-to-state [`timeline`] (§3,
//! §4.4), smooth's flattened [`decals`], the GPU side, the landscape pass
//! under visu's object pass and smooth's end overlay ([`pass`], §4.9), and
//! the whole part as an `Effect` ([`U2a`]).

pub mod decals;
pub mod effect;
pub mod pass;
pub mod poses;
pub mod scene;
pub mod timeline;

pub use effect::U2a;
