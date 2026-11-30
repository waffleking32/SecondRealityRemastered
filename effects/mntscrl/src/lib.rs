//! MNTSCRL remastered: the view up through a tree. Oak leaves, a cloudy night sky, and a band of
//! lilac lettering scrolling across the sky on a wavy surface behind the leaves. From the
//! original's `FOREST/` (`READ2.PAS` and its data) by way of the faithful CPU port ("the port",
//! SecondRealityRust, linked in README.md: `bins/secondreality/src/parts/mntscrl.rs`). Spec
//! `docs/superpowers/specs/2026-11-02-remastered-mntscrl-design.md`.
//!
//! The port's assets, decoded and checked ([`data`], spec §2), feed both styles. Classic is a
//! closed-form index frame and integer palette, the port oracle ([`classic`], §4.3). Smooth fits
//! a surface to the position lists ([`surface`], §4.4) and has its own continuous palette, strip
//! coordinate and sky level ([`smooth`], §4.5–4.7); the replacement art's two layers come from
//! [`art`]. [`timeline`] (§3) gives each tick's per-style state, the passes ([`pass`], §4.8) draw
//! it, and [`Mntscrl`] is the effect.

pub mod art;
pub mod classic;
pub mod data;
mod effect;
pub mod pass;
pub mod smooth;
pub mod surface;
pub mod timeline;

pub use effect::{DURATION_TICKS, Mntscrl};
pub use timeline::{MntscrlState, Timeline};
