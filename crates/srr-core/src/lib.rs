//! GPU-free time, framing and effect abstractions for Second Reality Remastered.

mod effect;
mod framing;
mod style;
mod time;

pub use effect::{Effect, GpuContext};
pub use framing::{Framing, StripLayout};
pub use style::{ParseStyleError, Style};
pub use time::{TICK_HZ, Time, cue_seconds};
