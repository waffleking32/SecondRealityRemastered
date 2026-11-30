//! GPU-free time, framing and effect abstractions for Second Reality Remastered, and the
//! half-float conversions for `R16Float` / `Rgba16Float` texels.

mod effect;
pub mod f16;
mod framing;
mod style;
mod time;

pub use effect::{Effect, GpuContext};
pub use framing::{Framing, StripLayout};
pub use style::{ParseStyleError, Style};
pub use time::{TICK_HZ, Time, tick_seconds};
