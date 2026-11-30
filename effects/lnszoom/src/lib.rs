//! LNS&ZOOM remastered: the bald demon face, the glass ball and the rotozoomer, from the
//! original's `LENS/` (`MAIN.C`, `CALC.C`, `ASM.ASM`) by way of the faithful CPU port
//! ("the port", SecondRealityRust, linked in README.md: `bins/secondreality/src/parts/lnszoom.rs`).
//! Spec `docs/superpowers/specs/2026-11-02-remastered-lnszoom-design.md`.
//!
//! The shared CPU side: the part's data ([`data`]), its times ([`timeline`], spec §3), palettes
//! and smooth's colour functions ([`palette`]), the wipe ([`wipe`], §4.2), the lens blitters and
//! the ball's simulation ([`lens`], §4.3) and the rotozoomer's walk and camera ([`rotozoom`],
//! §4.5). Classic's CPU frame, the port oracle, and the grid it draws ([`classic`]). Smooth's
//! glass ball ([`sphere`]), its textures ([`textures`]) and its tilted rotozoomer floor
//! ([`tilt`]). One full-screen [`pass`] draws both styles (§4.8); [`Lnszoom`] is the effect.

pub mod classic;
pub mod data;
mod effect;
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
pub use timeline::DURATION_TICKS;
