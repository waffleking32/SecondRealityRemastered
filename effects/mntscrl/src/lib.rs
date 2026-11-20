//! MNTSCRL remastered: the view up through a tree. Oak leaves, a cloudy
//! night sky, and a band of lilac lettering scrolling across the sky on a
//! wavy surface behind the leaves. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-mntscrl-design.md`.
//!
//! The port's assets, decoded and checked ([`data`], spec §2), and classic's
//! closed-form index frame and integer palette, the port oracle
//! ([`classic`], §4.3). Smooth's fitted surface ([`surface`], §4.4), its
//! continuous palette, strip coordinate and sky level ([`smooth`], §4.5–4.7),
//! and the per-style state of a tick ([`timeline`], §3). The passes
//! ([`pass`], §4.8) and the whole effect ([`Mntscrl`]). The replacement
//! art's two layers' sources ([`art`], review round 4).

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
