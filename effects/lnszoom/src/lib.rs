//! LNS&ZOOM remastered: the bald demon face, the glass ball and the
//! rotozoomer. The port's data and tables ([`data`]), the palettes and the
//! smooth colour functions ([`palette`]), the times ([`timeline`], spec §3),
//! the wipe ([`wipe`], §4.2), the lens blitters and simulation ([`lens`],
//! §4.3) and the CPU classic frame, the port oracle ([`classic`]). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-lnszoom-design.md`.

pub mod classic;
pub mod data;
pub mod lens;
pub mod palette;
pub mod rotozoom;
pub mod timeline;
pub mod wipe;
