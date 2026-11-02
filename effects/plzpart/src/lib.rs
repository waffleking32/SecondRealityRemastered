//! PLZPART remastered: the plasma's CPU side (tables, palettes, fades and the
//! timeline the shader consumes) and the cube's (the release camera spline and
//! the cube model), the plasma and cube shader passes, and the whole
//! [`Plzpart`] effect. Spec §4 "The plasma" and "The cube".

pub mod cube;
pub mod cube_model;
mod effect;
pub mod palette;
pub mod plasma;
pub mod spline;
pub mod tables;
pub mod timeline;

pub use effect::{DURATION_TICKS, Plzpart};
