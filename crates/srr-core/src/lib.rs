//! GPU-free time, framing and effect abstractions for Second Reality Remastered, the sine
//! table several parts share, and the half-float conversions for `R16Float` / `Rgba16Float`
//! texels.

mod effect;
pub mod f16;
mod framing;
mod sin1024;
mod style;
mod time;

pub use effect::{Effect, GpuContext};
pub use framing::{Framing, StripLayout, slide_centre};
pub use sin1024::SIN1024;
pub use style::{ParseStyleError, Style};
pub use time::{TICK_HZ, Time, tick_seconds};
