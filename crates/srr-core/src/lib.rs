//! The GPU-free core every crate of Second Reality Remastered builds on: [`Time`] (seconds, and
//! the original's 70.086 Hz tick derived from them), [`Framing`] (the output size and how a part
//! fits its picture to it, with the original screen's reference units [`SCREEN_W`],
//! [`SCREEN_H`], [`ROW_200`] and [`ROW_400`]), [`Style`] (smooth or classic), and the [`Effect`] trait each part
//! implements, generic over a [`GpuContext`] so that this crate needs no GPU. It also holds the
//! data several parts share: the original's `SIN1024.INC` sine table ([`SIN1024`], adapted from
//! the port) and the half-float conversions of `R16Float` / `Rgba16Float` texels ([`mod@f16`]).

mod effect;
pub mod f16;
mod framing;
mod sin1024;
mod style;
mod time;

pub use effect::{Effect, GpuContext};
pub use framing::{
    Framing, ROW_200, ROW_400, SCREEN_H, SCREEN_W, StripLayout, middle_cells, slide_centre,
};
pub use sin1024::SIN1024;
pub use style::{ParseStyleError, Style};
pub use time::{TICK_HZ, Time, tick_seconds};
