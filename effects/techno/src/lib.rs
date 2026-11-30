//! TECHNO remastered: the interference rings, the four wipes, the bars and
//! the troll. The source is `KOE.C` with `KOEA.ASM` and `KOEB.ASM`, through
//! the port's `parts/techno/`.
//!
//! The rings ([`rings`], spec §4.2), the wipes ([`wipe`], §4.5), the bars
//! ([`bars`], §4.4) and the troll ([`troll`], §4.6); the piecewise curves of
//! the flashes ([`knots`]); the [`timeline`] that picks a tick's scene (§3);
//! the full-screen [`pass`] (§4.7); and the whole [`Techno`] effect. PANICEND
//! builds on the troll, the knots and the pass's smooth troll and shader
//! constants. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-techno-design.md`.

pub mod bars;
mod effect;
pub mod knots;
pub mod pass;
pub mod rings;
pub mod timeline;
pub mod troll;
pub mod wipe;

pub use effect::{DURATION_TICKS, Techno};

use srr_core::SIN1024;

/// `SIN1024` at any index, wrapping as the original's `sin1024[i & 1023]`.
pub(crate) fn sin(i: i64) -> i64 {
    i64::from(SIN1024[i.rem_euclid(1024) as usize])
}

/// [`sin`] in the `int` arithmetic of the bars and the troll.
pub(crate) fn sin32(i: i32) -> i32 {
    sin(i64::from(i)) as i32
}

/// The analytic sine on the table's scale, `256·sin(2π·i/1024)`: smooth's
/// [`sin`].
pub(crate) fn sin_f(i: f64) -> f64 {
    256.0 * (std::f64::consts::TAU * i / 1024.0).sin()
}
