//! TECHNO remastered. The shared sine table ([`sin1024`]); the interference
//! rings ([`rings`], spec §4.2); the wipes ([`wipe`], §4.5); the bars
//! ([`bars`], §4.4); the troll ([`troll`], §4.6); and the [`timeline`] that
//! picks a tick's scene (§3); the full-screen [`pass`] (§4.7); and the whole
//! [`Techno`] effect. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-techno-design.md`.

pub mod bars;
mod effect;
pub mod knots;
pub mod pass;
pub mod rings;
pub mod sin1024;
pub mod timeline;
pub mod troll;
pub mod wipe;

pub use effect::{DURATION_TICKS, Techno};
