//! PANICEND remastered: the fake ending. TECHNO's troll collapses into a
//! brightening band, then a line, then a pulsing dot, and the screen holds
//! until the music's cue. The source is `PANIC/SHUTDOWN.C` and
//! `PANIC/ASMYT.ASM`, through the port's `parts/panicend.rs`. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-panicend-design.md`.
//!
//! The picture, its palette and its placement are TECHNO's
//! (`techno::troll`, `techno::pass::troll_transform`). PANICEND's own:
//! classic's [`replay`] of the port's 121 ticks (§4.2), smooth's
//! closed-form curves ([`timeline`], §4.3), its per-column prefix sums
//! ([`sums`], §4.3), and the full-screen [`pass`] (§4.4).

mod effect;
pub mod pass;
pub mod replay;
pub mod sums;
pub mod timeline;

pub use effect::{DURATION_TICKS, Panicend};
