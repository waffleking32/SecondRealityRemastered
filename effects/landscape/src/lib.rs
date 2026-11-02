//! The ALKU landscape, shared with U2A. Spec
//! `docs/superpowers/specs/2026-11-02-remastered-alku-design.md` §4.2 and §4.9.
//!
//! [`panorama`]: `HOI.U`'s 640 × 150 painted band and its palette (D24), and
//! U2A's 320 × 200 page cut from it. [`canvas`]: smooth's linear-light canvas,
//! the band with a star-field sky above and a blurred ground below.

pub mod canvas;
pub mod panorama;

pub use canvas::Canvas;
pub use panorama::Panorama;
