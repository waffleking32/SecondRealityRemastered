//! LNS&ZOOM remastered: the bald demon face, the glass ball and the
//! rotozoomer. The port's data and tables ([`data`]), the palettes and the
//! smooth colour functions ([`palette`]), the times ([`timeline`], spec §3),
//! the wipe ([`wipe`], §4.2), the lens blitters and simulation ([`lens`],
//! §4.3) and the CPU classic frame, the port oracle ([`classic`]); smooth's
//! glass ball ([`sphere`]) and textures ([`textures`]), and the full-screen
//! [`pass`] (§4.8); the whole [`Lnszoom`] effect ([`effect`]); smooth's tilted rotozoomer
//! plane ([`tilt`]: review round 4's experiment, the default since round 5). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-lnszoom-design.md`.

pub mod classic;
pub mod data;
pub mod effect;
pub mod lens;
pub mod palette;
pub mod pass;
pub mod rotozoom;
pub mod sphere;
pub mod textures;
pub mod tilt;
pub mod timeline;
pub mod wipe;

pub use effect::Lnszoom;
